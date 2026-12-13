package fr.aragonite.phoenix;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;

/**
 * Récepteur UnifiedPush (côté appli, « connector ») : NEW_ENDPOINT, MESSAGE, UNREGISTERED,
 * REGISTRATION_FAILED, TEMP_UNAVAILABLE. Exporté (le distributeur est une autre appli) : tout ce
 * qui ne porte pas notre jeton de connexion est ignoré, et les messages ne sont lisibles qu'avec
 * nos clés. Le travail réseau ou de déchiffrement se fait hors du thread principal (goAsync).
 */
public class PushRecepteur extends BroadcastReceiver {
    private static final String P = "org.unifiedpush.android.connector.";

    @Override public void onReceive(Context ctx, Intent i) {
        final Context c = ctx.getApplicationContext();
        String a = i.getAction();
        String token = i.getStringExtra("token");
        SharedPreferences p = Push.prefs(c);
        if (a == null || token == null || !token.equals(p.getString("token", ""))) {
            android.util.Log.i("phoenix", "push : " + a + " ignoré (jeton de connexion inconnu)");
            return;
        }
        android.util.Log.i("phoenix", "push : " + a);
        final String id = i.getStringExtra("id");
        final PendingResult fin = goAsync();
        new Thread(() -> {
            try {
                switch (a) {
                    case P + "NEW_ENDPOINT": {
                        String e = i.getStringExtra("endpoint");
                        Push.ack(c, token, id);
                        if (e != null && !e.isEmpty()) {
                            if (!e.equals(p.getString("endpoint", ""))) p.edit().putString("endpoint", e).remove("envoye").apply();
                            Push.transmettre(c);
                        }
                        break;
                    }
                    case P + "MESSAGE": {
                        Push.ack(c, token, id);
                        byte[] m = i.getByteArrayExtra("bytesMessage");
                        if (m != null && m.length > 0) Push.message(c, m);
                        break;
                    }
                    case P + "REGISTRATION_FAILED": {
                        String r = i.getStringExtra("reason");
                        // nouveau jeton à la prochaine inscription (spécification)
                        p.edit().remove("token").remove("endpoint").remove("envoye")
                            .putString("erreur", "ACTION_REQUIRED".equals(r) ? "Le distributeur demande une action (ouvre-le)" : "Le distributeur a refusé l'inscription").apply();
                        break;
                    }
                    case P + "UNREGISTERED": {
                        String e = p.getString("endpoint", ""), jeton = p.getString("jeton", ""), inst = p.getString("instance", "");
                        p.edit().remove("token").remove("endpoint").remove("envoye").remove("distributeur").apply();
                        if (!e.isEmpty() && !jeton.isEmpty()) {
                            try { Push.http("DELETE", inst + "/api/v9/users/@me/push", jeton, new org.json.JSONObject().put("endpoint", e).toString()); } catch (Exception ignored) { }
                        }
                        break;
                    }
                    case P + "TEMP_UNAVAILABLE":
                        p.edit().putString("erreur", "Distributeur momentanément indisponible").apply();
                        break;
                    default:
                        break;
                }
            } catch (Exception e) {
                android.util.Log.w("phoenix", "push : " + a, e);
            } finally {
                fin.finish();
            }
        }, "phx-push").start();
    }
}
