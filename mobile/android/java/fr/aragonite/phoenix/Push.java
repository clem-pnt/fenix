package fr.aragonite.phoenix;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.net.Uri;
import android.os.Build;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.UUID;

/**
 * Notifications push sans Google : connecteur UnifiedPush (spécification Android AND_3, sans
 * bibliothèque) et Web Push chiffré (RFC 8291) envoyé par l'instance.
 *
 * Le code natif appelle {@link #activer} après la connexion (instance, jeton) : on cherche un
 * distributeur (ntfy…), on lui envoie REGISTER avec la clé VAPID de l'instance ; il répond par
 * NEW_ENDPOINT (PushRecepteur), endpoint qu'on transmet à l'instance avec nos clés. Les messages
 * arrivent en MESSAGE, appli fermée comprise : déchiffrés et affichés ici, sans service permanent.
 * Tout l'état est dans les préférences privées « push ».
 */
final class Push {
    private Push() { }

    static final String REGISTER = "org.unifiedpush.android.distributor.REGISTER";
    static final String UNREGISTER = "org.unifiedpush.android.distributor.UNREGISTER";
    static final String MESSAGE_ACK = "org.unifiedpush.android.distributor.MESSAGE_ACK";
    static final String CANAL = "messages";
    /** Demande de permission POST_NOTIFICATIONS (onRequestPermissionsResult). */
    static final int REQ_PERMISSION = 4250;

    static SharedPreferences prefs(Context c) { return c.getSharedPreferences("push", Context.MODE_PRIVATE); }

    /** Distributeurs installés (paquets qui reçoivent REGISTER), sans nous-mêmes. */
    static List<ResolveInfo> distributeurs(Context c) {
        List<ResolveInfo> l = c.getPackageManager().queryBroadcastReceivers(new Intent(REGISTER), PackageManager.GET_RESOLVED_FILTER);
        for (int i = l.size() - 1; i >= 0; i--) {
            if (l.get(i).activityInfo == null || c.getPackageName().equals(l.get(i).activityInfo.packageName)) l.remove(i);
        }
        return l;
    }

    /** Distributeur retenu : celui déjà utilisé s'il est encore là, sinon le premier trouvé (ntfy de préférence). */
    static String distributeur(Context c) {
        List<ResolveInfo> l = distributeurs(c);
        String actuel = prefs(c).getString("distributeur", "");
        String premier = "";
        for (ResolveInfo r : l) {
            String p = r.activityInfo.packageName;
            if (p.equals(actuel)) return p;
            if (premier.isEmpty() || p.equals("io.heckel.ntfy")) premier = p;
        }
        return premier;
    }

    static String nomAppli(Context c, String paquet) {
        try {
            PackageManager pm = c.getPackageManager();
            return pm.getApplicationLabel(pm.getApplicationInfo(paquet, 0)).toString();
        } catch (Exception e) { return paquet; }
    }

    static boolean permission(Context c) {
        if (Build.VERSION.SDK_INT < 33) return true;
        return c.checkSelfPermission("android.permission.POST_NOTIFICATIONS") == PackageManager.PERMISSION_GRANTED;
    }

    static void canal(Context c) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        if (nm == null || nm.getNotificationChannel(CANAL) != null) return;
        NotificationChannel ch = new NotificationChannel(CANAL, "Messages", NotificationManager.IMPORTANCE_HIGH);
        ch.setDescription("Nouveaux messages privés et mentions");
        nm.createNotificationChannel(ch);
    }

    /** État pour l'écran de réglage, en JSON. */
    static String etat(Context c) {
        try {
            SharedPreferences p = prefs(c);
            String d = distributeur(c);
            JSONObject o = new JSONObject();
            o.put("distributeur", d.isEmpty() ? "" : nomAppli(c, d));
            o.put("enregistre", !d.isEmpty() && d.equals(p.getString("distributeur", "")) && !p.getString("envoye", "").isEmpty());
            o.put("permission", permission(c));
            o.put("erreur", p.getString("erreur", ""));
            return o.toString();
        } catch (Exception e) { return "{}"; }
    }

    /** Après connexion ou changement de compte : enregistre l'appareil (thread à part : réseau). */
    static void activer(final Context c, String instance, String jeton) {
        final Context app = c.getApplicationContext();
        SharedPreferences p = prefs(app);
        if (!jeton.equals(p.getString("jeton", "")) || !instance.equals(p.getString("instance", ""))) {
            p.edit().putString("instance", instance).putString("jeton", jeton).remove("envoye").remove("vapid").apply();
        }
        new Thread(() -> enregistrer(app), "phx-push").start();
    }

    /** Déconnexion : désinscription auprès du distributeur et de l'instance, état effacé. */
    static void desactiver(Context c) {
        final Context app = c.getApplicationContext();
        SharedPreferences p = prefs(app);
        final String instance = p.getString("instance", ""), jeton = p.getString("jeton", ""), endpoint = p.getString("endpoint", "");
        String d = p.getString("distributeur", ""), token = p.getString("token", "");
        if (!d.isEmpty() && !token.isEmpty()) envoyer(app, d, new Intent(UNREGISTER).putExtra("token", token));
        p.edit().clear().apply();
        if (!jeton.isEmpty() && !endpoint.isEmpty()) {
            new Thread(() -> {
                try { http("DELETE", instance + "/api/v9/users/@me/push", jeton, new JSONObject().put("endpoint", endpoint).toString()); } catch (Exception ignored) { }
            }, "phx-push").start();
        }
        NotificationManager nm = app.getSystemService(NotificationManager.class);
        if (nm != null) nm.cancelAll();
    }

    private static synchronized void enregistrer(Context c) {
        SharedPreferences p = prefs(c);
        try {
            String d = distributeur(c);
            android.util.Log.i("phoenix", "push : distributeur " + (d.isEmpty() ? "absent" : d));
            if (d.isEmpty()) { p.edit().remove("distributeur").remove("envoye").apply(); return; }
            canal(c);
            if (!p.contains("pub")) {
                String[] k = PushChiffre.nouvellesCles();
                p.edit().putString("priv", k[0]).putString("pubx509", k[1]).putString("pub", k[2]).putString("auth", k[3]).apply();
            }
            String ancien = p.getString("distributeur", "");
            if (!ancien.isEmpty() && !ancien.equals(d)) {
                // distributeur changé (désinstallé) : nouvelle inscription
                p.edit().remove("token").remove("endpoint").remove("envoye").apply();
            }
            String vapid = p.getString("vapid", "");
            if (vapid.isEmpty()) {
                JSONObject info = new JSONObject(http("GET", p.getString("instance", "") + "/api/v9/users/@me/push", p.getString("jeton", ""), null));
                vapid = info.optString("vapid_public_key", "");
                p.edit().putString("vapid", vapid).apply();
            }
            String token = p.getString("token", "");
            if (token.isEmpty()) { token = UUID.randomUUID().toString(); }
            p.edit().putString("token", token).putString("distributeur", d).remove("erreur").apply();
            Intent i = new Intent(REGISTER).putExtra("token", token).putExtra("message", "Fenix");
            if (!vapid.isEmpty()) i.putExtra("vapid", vapid);
            envoyer(c, d, i);
            // endpoint déjà connu (même distributeur) : l'instance l'a peut-être sous un autre jeton
            transmettre(c);
        } catch (Exception e) {
            android.util.Log.w("phoenix", "push : inscription impossible", e);
            p.edit().putString("erreur", "Instance injoignable").apply();
        }
    }

    /** Broadcast au distributeur `paquet`, avec notre identité (FLAG_SHARE_IDENTITY ≥ 34, PendingIntent « pi » avant). */
    static void envoyer(Context c, String paquet, Intent i) {
        i.setPackage(paquet);
        Intent factice = new Intent().setPackage("org.unifiedpush.dummy_app");
        i.putExtra("pi", PendingIntent.getBroadcast(c, 0, factice, PendingIntent.FLAG_IMMUTABLE));
        if (Build.VERSION.SDK_INT >= 34) {
            android.app.BroadcastOptions o = android.app.BroadcastOptions.makeBasic();
            o.setShareIdentityEnabled(true);
            c.sendBroadcast(i, null, o.toBundle());
        } else {
            c.sendBroadcast(i);
        }
    }

    /** Envoie l'endpoint et nos clés à l'instance s'ils ne l'ont pas encore été pour ce jeton. */
    static synchronized void transmettre(Context c) {
        SharedPreferences p = prefs(c);
        String endpoint = p.getString("endpoint", ""), jeton = p.getString("jeton", ""), instance = p.getString("instance", "");
        if (endpoint.isEmpty() || jeton.isEmpty() || instance.isEmpty()) {
            android.util.Log.i("phoenix", "push : pas d'envoi (endpoint " + !endpoint.isEmpty() + ", jeton " + !jeton.isEmpty() + ", instance " + !instance.isEmpty() + ")");
            return;
        }
        String marque = endpoint + "\n" + jeton;
        if (marque.equals(p.getString("envoye", ""))) return;
        try {
            JSONObject o = new JSONObject().put("endpoint", endpoint).put("p256dh", p.getString("pub", "")).put("auth", p.getString("auth", ""));
            http("POST", instance + "/api/v9/users/@me/push", jeton, o.toString());
            p.edit().putString("envoye", marque).remove("erreur").apply();
            android.util.Log.i("phoenix", "push : endpoint transmis à l'instance");
        } catch (Exception e) {
            android.util.Log.w("phoenix", "push : envoi de l'endpoint impossible", e);
            p.edit().putString("erreur", "L'instance a refusé l'inscription").apply();
        }
    }

    static String http(String methode, String url, String jeton, String corps) throws Exception {
        HttpURLConnection h = (HttpURLConnection) new URL(url).openConnection();
        h.setConnectTimeout(15000);
        h.setReadTimeout(15000);
        h.setRequestMethod(methode);
        h.setRequestProperty("Authorization", jeton);
        if (corps != null) {
            h.setDoOutput(true);
            h.setRequestProperty("Content-Type", "application/json");
            try (OutputStream o = h.getOutputStream()) { o.write(corps.getBytes(StandardCharsets.UTF_8)); }
        }
        int code = h.getResponseCode();
        if (code >= 300) { h.disconnect(); throw new java.io.IOException("HTTP " + code); }
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        try (InputStream in = h.getInputStream()) {
            byte[] buf = new byte[4096];
            int n;
            while ((n = in.read(buf)) > 0) b.write(buf, 0, n);
        } catch (java.io.IOException vide) { /* 204 */ }
        h.disconnect();
        return b.toString("UTF-8");
    }

    static void ack(Context c, String token, String id) {
        String d = prefs(c).getString("distributeur", "");
        if (d.isEmpty() || id == null || id.isEmpty()) return;
        envoyer(c, d, new Intent(MESSAGE_ACK).putExtra("token", token).putExtra("id", id));
    }

    /** Message reçu : déchiffré puis affiché (une notification par salon, la plus récente). */
    static void message(Context c, byte[] corps) {
        SharedPreferences p = prefs(c);
        JSONObject m;
        try {
            byte[] clair = PushChiffre.dechiffrer(p.getString("priv", ""), p.getString("pubx509", ""), p.getString("auth", ""), corps);
            m = new JSONObject(new String(clair, StandardCharsets.UTF_8));
        } catch (Exception e) {
            android.util.Log.w("phoenix", "push : message illisible", e);
            return;
        }
        if (!"message".equals(m.optString("type")) || !permission(c)) return;
        canal(c);
        String auteur = m.optString("author", "Fenix");
        String salon = m.optString("channel", "");
        String serveur = m.isNull("guild") ? "" : m.optString("guild", "");
        String texte = m.optString("body", "");
        if (texte.isEmpty()) {
            int n = m.optInt("attachments", 0);
            texte = n > 1 ? n + " pièces jointes" : n == 1 ? "Pièce jointe" : "Nouveau message";
        }
        String sous = serveur.isEmpty() ? (salon.isEmpty() ? "" : salon) : (salon.isEmpty() ? serveur : "#" + salon + " · " + serveur);
        String canalId = m.optString("channel_id", "0");
        Intent ouvrir = new Intent(c, PhoenixActivity.class)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        String url = m.optString("url", "");
        if (!url.isEmpty()) { ouvrir.setAction(Intent.ACTION_VIEW); ouvrir.setData(Uri.parse(url)); }
        PendingIntent pi = PendingIntent.getActivity(c, canalId.hashCode(), ouvrir, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification.Builder b = new Notification.Builder(c, CANAL)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(auteur)
            .setContentText(texte)
            .setStyle(new Notification.BigTextStyle().bigText(texte))
            .setCategory(Notification.CATEGORY_MESSAGE)
            .setAutoCancel(true)
            .setWhen(System.currentTimeMillis())
            .setShowWhen(true)
            .setContentIntent(pi);
        if (!sous.isEmpty()) b.setSubText(sous);
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        if (nm != null) nm.notify(canalId, 1, b.build());
    }
}
