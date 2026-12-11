package fr.aragonite.phoenix;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.io.*;
import java.security.MessageDigest;
import java.net.HttpURLConnection;
import java.net.URL;

public final class MiseAJour extends BroadcastReceiver {
    static final int SOURCES = 5218;
    // Sérialise les écritures du cache même si Android recrée l'activité pendant un transfert.
    private static final java.util.concurrent.ExecutorService TRAVAIL =
        java.util.concurrent.Executors.newSingleThreadExecutor(r -> new Thread(r, "phoenix-maj"));
    // Aucun cookie ni jeton. HttpURLConnection ne suit pas une redirection qui quitte HTTPS.
    private static HttpURLConnection ouvrir(String adresse) throws IOException {
        URL url = new URL(adresse);
        if (!"https".equals(url.getProtocol())) throw new IOException("Adresse de mise à jour refusée");
        HttpURLConnection c = (HttpURLConnection) url.openConnection();
        c.setInstanceFollowRedirects(true);
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        int code = c.getResponseCode();
        if (code >= 200 && code < 300 && "https".equals(c.getURL().getProtocol())) return c;
        c.disconnect();
        throw new IOException("Réponse HTTP invalide");
    }

    private static String lire(InputStream entree, int max) throws IOException {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        byte[] bloc = new byte[8192];
        for (int n; (n = entree.read(bloc)) != -1;) {
            b.write(bloc, 0, n);
            if (b.size() > max) throw new IOException("Réponse trop longue");
        }
        return b.toString("UTF-8");
    }

    static void lancer(PhoenixActivity a, String url, String empreinte) {
        if (!empreinte.isEmpty() && !a.getPackageManager().canRequestPackageInstalls()) {
            a.runOnUiThread(() -> {
                try {
                    a.startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + a.getPackageName())), SOURCES);
                } catch (RuntimeException e) { erreur("Autorisation indisponible"); }
            });
            return;
        }
        TRAVAIL.execute(() -> {
            HttpURLConnection r = null;
            try {
                r = ouvrir(url);
                if (empreinte.isEmpty()) {
                    try (InputStream entree = r.getInputStream()) { PhoenixActivity.onMaj(0, lire(entree, 65536)); }
                } else {
                    File apk = new File(a.getCacheDir(), "update.apk");
                    try {
                        try (InputStream entree = r.getInputStream(); OutputStream sortie = new FileOutputStream(apk)) {
                            copier(entree, sortie, null, r.getContentLengthLong());
                        }
                        installer(a, apk, empreinte);
                    } finally { apk.delete(); }
                }
            } catch (SecurityException e) { erreur("Empreinte ou autorisation invalide"); }
              catch (Exception e) { erreur("Échec de la mise à jour"); }
              finally { if (r != null) r.disconnect(); }
        });
    }

    private static void copier(InputStream entree, OutputStream sortie, MessageDigest digest, long taille) throws IOException {
        byte[] bloc = new byte[65536];
        long total = 0, dernier = -1;
        for (int n; (n = entree.read(bloc)) != -1;) {
            sortie.write(bloc, 0, n);
            if (digest != null) { digest.update(bloc, 0, n); continue; }
            total += n;
            long progression = taille > 0 ? total * 100 / taille : total / 1048576;
            if (progression != dernier) {
                PhoenixActivity.onMaj(1, "Téléchargement · " + progression + (taille > 0 ? " %" : " Mo"));
                dernier = progression;
            }
        }
    }

    private static void installer(Context c, File apk, String empreinte) throws Exception {
        PackageInstaller pi = c.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(c.getPackageName());
        if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
        int id = pi.createSession(p);
        try (PackageInstaller.Session session = pi.openSession(id)) {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            try (InputStream entree = new FileInputStream(apk); OutputStream sortie = session.openWrite("base.apk", 0, apk.length())) {
                copier(entree, sortie, digest, 0);
                session.fsync(sortie);
            }
            StringBuilder hex = new StringBuilder();
            for (byte b : digest.digest()) hex.append(String.format("%02x", b & 255));
            if (!empreinte.equalsIgnoreCase(hex.toString())) throw new SecurityException();
            Intent resultat = new Intent(c, MiseAJour.class);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 31) flags |= PendingIntent.FLAG_MUTABLE;
            PhoenixActivity.onMaj(1, "Confirmation Android…");
            session.commit(PendingIntent.getBroadcast(c, id, resultat, flags).getIntentSender());
        } catch (Exception e) { pi.abandonSession(id); throw e; }
    }

    private static void erreur(String message) {
        // Android peut relancer uniquement le récepteur après avoir arrêté le processus.
        try { PhoenixActivity.onMaj(2, message); }
        catch (UnsatisfiedLinkError e) { android.util.Log.w("Phoenix", message); }
    }

    @Override public void onReceive(Context c, Intent i) {
        int statut = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (statut == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent confirmation = i.getParcelableExtra(Intent.EXTRA_INTENT);
            try { c.startActivity(confirmation.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
            catch (RuntimeException e) { erreur("Confirmation indisponible"); }
        } else if (statut != PackageInstaller.STATUS_SUCCESS) {
            erreur("Installation annulée ou refusée");
        }
    }
}
