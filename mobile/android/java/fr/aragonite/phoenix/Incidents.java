package fr.aragonite.phoenix;

import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.util.List;

/**
 * Rapports de plantage : exceptions Java (gestionnaire global) et, au lancement suivant, la raison de
 * fin du processus précédent fournie par Android (ApplicationExitInfo : plantage natif avec pile,
 * manque de mémoire, ANR), complétée par les derniers journaux de l'appli. Tout reste sur l'appareil,
 * dans files/incidents.txt, relu et affiché par le code natif.
 */
final class Incidents {
    static File file(Context c) { return new File(c.getFilesDir(), "incidents.txt"); }

    static void append(Context c, String title, String body) {
        try (FileOutputStream f = new FileOutputStream(file(c), true)) {
            f.write(("== " + title + "\n" + body + "\n\n").getBytes("UTF-8"));
        } catch (Exception e) { }
    }

    static void installHandler(final Context c) {
        final Thread.UncaughtExceptionHandler prev = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            StringWriter sw = new StringWriter();
            e.printStackTrace(new PrintWriter(sw));
            append(c, "exception Java (thread " + t.getName() + ")", sw.toString());
            if (prev != null) prev.uncaughtException(t, e);
        });
    }

    static void collect(Context c) {
        if (Build.VERSION.SDK_INT < 30) return;
        try {
            SharedPreferences p = c.getSharedPreferences("incidents", Context.MODE_PRIVATE);
            long seen = p.getLong("seen", 0);
            ActivityManager am = (ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE);
            List<ApplicationExitInfo> l = am.getHistoricalProcessExitReasons(null, 0, 3);
            if (l.isEmpty()) return;
            p.edit().putLong("seen", l.get(0).getTimestamp()).apply();
            boolean incident = false;
            for (ApplicationExitInfo x : l) {
                if (x.getTimestamp() <= seen) break;
                int r = x.getReason();
                if (r != ApplicationExitInfo.REASON_CRASH && r != ApplicationExitInfo.REASON_CRASH_NATIVE
                        && r != ApplicationExitInfo.REASON_ANR && r != ApplicationExitInfo.REASON_LOW_MEMORY
                        && r != ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE && r != ApplicationExitInfo.REASON_INITIALIZATION_FAILURE) continue;
                // appli en arrière-plan fermée par Android pour libérer de la mémoire : normal, pas un incident
                if ((r == ApplicationExitInfo.REASON_LOW_MEMORY || r == ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE)
                        && x.getImportance() > ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE) continue;
                StringBuilder b = new StringBuilder();
                b.append("raison ").append(reason(r)).append(" (").append(r).append("), statut ").append(x.getStatus())
                 .append(", PSS ").append(x.getPss() / 1024).append(" Mo, RSS ").append(x.getRss() / 1024).append(" Mo\n");
                b.append("Android ").append(Build.VERSION.SDK_INT).append(", ").append(Build.MANUFACTURER).append(" ").append(Build.MODEL).append("\n");
                if (x.getDescription() != null) b.append(x.getDescription()).append("\n");
                try (InputStream in = x.getTraceInputStream()) {
                    if (in != null) b.append(strings(in, r == ApplicationExitInfo.REASON_CRASH_NATIVE));
                } catch (Exception e) { }
                append(c, "fin du processus précédent", b.toString());
                b.setLength(0);
                incident = true;
            }
            // journaux joints seulement s'il y a eu un vrai incident (sinon rapport vide affiché à chaque lancement)
            if (incident) append(c, "journaux de l'appli", logcat());
        } catch (Exception e) {
            append(c, "lecture des incidents", String.valueOf(e));
        }
    }

    static String reason(int r) {
        switch (r) {
            case ApplicationExitInfo.REASON_CRASH: return "exception Java";
            case ApplicationExitInfo.REASON_CRASH_NATIVE: return "plantage natif";
            case ApplicationExitInfo.REASON_ANR: return "appli figée (ANR)";
            case ApplicationExitInfo.REASON_LOW_MEMORY: return "mémoire insuffisante";
            case ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE: return "ressources excessives";
            default: return "autre";
        }
    }

    /** Pile native (tombstone protobuf) : on n'en garde que le texte lisible (noms de fonctions, message d'abandon). */
    static String strings(InputStream in, boolean binary) throws Exception {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] buf = new byte[8192]; int n;
        while ((n = in.read(buf)) > 0 && o.size() < 512 * 1024) o.write(buf, 0, n);
        byte[] d = o.toByteArray();
        if (!binary) return new String(d, 0, Math.min(d.length, 8000), "UTF-8");
        StringBuilder out = new StringBuilder(), cur = new StringBuilder();
        for (byte x : d) {
            int ch = x & 0xff;
            if (ch >= 32 && ch < 127) cur.append((char) ch);
            else {
                if (cur.length() >= 6 && !cur.toString().startsWith("/system/") && !cur.toString().startsWith("/apex/")) out.append(cur).append('\n');
                cur.setLength(0);
                if (out.length() > 9000) break;
            }
        }
        return out.toString();
    }

    /** Derniers journaux visibles par l'appli (les siens) : avertissements et erreurs. */
    static String logcat() {
        try {
            Process pr = new ProcessBuilder("logcat", "-d", "-v", "time", "-t", "250", "*:W").redirectErrorStream(true).start();
            StringBuilder b = new StringBuilder();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(pr.getInputStream()))) {
                String line;
                while ((line = r.readLine()) != null) {
                    if (line.contains("phoenix") || line.contains("libc") || line.contains("DEBUG") || line.contains("AndroidRuntime")
                            || line.contains("Fatal") || line.contains("JNI") || line.contains("OpenGL") || line.contains("Adreno") || line.contains("Mali"))
                        b.append(line).append('\n');
                }
            }
            return b.length() > 7000 ? b.substring(b.length() - 7000) : b.toString();
        } catch (Exception e) { return String.valueOf(e); }
    }
}
