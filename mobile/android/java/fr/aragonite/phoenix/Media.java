package fr.aragonite.phoenix;

import android.app.Activity;
import android.content.ContentValues;
import android.content.Intent;
import android.media.MediaPlayer;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Médias pour le code natif (appelé via PhoenixActivity) : lecture audio (MediaPlayer, un seul à la
 * fois), enregistrement d'image dans Pictures/Discord (MediaStore), partage (ACTION_SEND via
 * MediaProvider) et vidéo dans le lecteur système (ACTION_VIEW). La progression est renvoyée au natif
 * toutes les 200 ms par PhoenixActivity.onMediaState (0 lecture, 1 pause, 2 fin, 3 erreur).
 */
final class Media {
    private final Activity act;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private MediaPlayer player;
    private String key;

    Media(Activity a) { act = a; }

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (player == null) return;
            report(player.isPlaying() ? 0 : 1);
            if (player.isPlaying()) ui.postDelayed(this, 200);
        }
    };

    private void report(int state) {
        int pos = 0, dur = 0;
        try { if (player != null) { pos = player.getCurrentPosition(); dur = player.getDuration(); } } catch (Exception ignored) { }
        if (key != null) PhoenixActivity.onMediaState(key, state, pos, dur);
    }

    void play(final String k, final String path) {
        ui.post(() -> {
            release();
            key = k;
            try {
                MediaPlayer p = new MediaPlayer();
                player = p;
                p.setDataSource(path);
                p.setOnPreparedListener(mp -> { if (mp != player) return; mp.start(); report(0); ui.removeCallbacks(tick); ui.postDelayed(tick, 200); });
                p.setOnCompletionListener(mp -> { if (mp != player) return; ui.removeCallbacks(tick); PhoenixActivity.onMediaState(key, 2, 0, mp.getDuration()); });
                p.setOnErrorListener((mp, what, extra) -> { if (mp == player) { ui.removeCallbacks(tick); PhoenixActivity.onMediaState(key, 3, 0, 0); } return true; });
                p.prepareAsync();
            } catch (Exception e) {
                PhoenixActivity.onMediaState(k, 3, 0, 0);
                release();
            }
        });
    }

    void pause() { ui.post(() -> { if (player != null && player.isPlaying()) { player.pause(); ui.removeCallbacks(tick); report(1); } }); }
    void resume() { ui.post(() -> { if (player != null) { player.start(); report(0); ui.removeCallbacks(tick); ui.postDelayed(tick, 200); } }); }
    void seek(final int ms) { ui.post(() -> { if (player != null) { try { player.seekTo(ms); report(player.isPlaying() ? 0 : 1); } catch (Exception ignored) { } } }); }
    void stop() { ui.post(this::release); }

    private void release() {
        ui.removeCallbacks(tick);
        if (player != null) { try { player.release(); } catch (Exception ignored) { } player = null; }
        key = null;
    }

    /** Copie une image dans la galerie (Pictures/Discord), hors du thread UI. */
    void save(final String path, final String name, final String mime) {
        final boolean video = mime != null && mime.startsWith("video/");
        new Thread(() -> {
            boolean ok = false;
            try {
                ContentValues v = new ContentValues();
                v.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
                v.put(MediaStore.MediaColumns.MIME_TYPE, mime);
                Uri coll;
                if (android.os.Build.VERSION.SDK_INT >= 29) {
                    v.put(MediaStore.MediaColumns.RELATIVE_PATH, video ? "Movies/Discord" : "Pictures/Discord");
                    v.put(MediaStore.MediaColumns.IS_PENDING, 1);
                    coll = video ? MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) : MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY);
                } else {
                    // Android 8-9 : écriture directe (permission WRITE_EXTERNAL_STORAGE déclarée pour ces versions)
                    File dir = new File(android.os.Environment.getExternalStoragePublicDirectory(video ? android.os.Environment.DIRECTORY_MOVIES : android.os.Environment.DIRECTORY_PICTURES), "Discord");
                    dir.mkdirs();
                    v.put(MediaStore.MediaColumns.DATA, new File(dir, name).getAbsolutePath());
                    coll = video ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI : MediaStore.Images.Media.EXTERNAL_CONTENT_URI;
                }
                Uri u = act.getContentResolver().insert(coll, v);
                if (u != null) {
                    try (InputStream in = new FileInputStream(path); OutputStream os = act.getContentResolver().openOutputStream(u)) {
                        byte[] buf = new byte[64 * 1024]; int r;
                        while ((r = in.read(buf)) > 0) os.write(buf, 0, r);
                    }
                    if (android.os.Build.VERSION.SDK_INT >= 29) {
                        ContentValues done = new ContentValues();
                        done.put(MediaStore.MediaColumns.IS_PENDING, 0);
                        act.getContentResolver().update(u, done, null, null);
                    }
                    ok = true;
                }
            } catch (Exception e) { ok = false; }
            toast(ok ? (video ? "Vidéo enregistrée" : "Image enregistrée") : "Enregistrement impossible");
        }, "phx-save").start();
    }

    /** Feuille de partage système ; le fichier est servi par MediaProvider (content://). */
    void share(final String path, final String name, final String mime) {
        ui.post(() -> {
            try {
                Intent i = new Intent(Intent.ACTION_SEND);
                i.setType(mime);
                i.putExtra(Intent.EXTRA_STREAM, MediaProvider.uriFor(path, name));
                i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                act.startActivity(Intent.createChooser(i, null));
            } catch (Exception e) { toast("Partage impossible"); }
        });
    }

    /** Vidéo : lecteur système (ACTION_VIEW sur le fichier en cache). */
    void openVideo(final String path, final String mime) {
        ui.post(() -> {
            try {
                Intent i = new Intent(Intent.ACTION_VIEW);
                i.setDataAndType(MediaProvider.uriFor(path, new File(path).getName()), mime == null || mime.isEmpty() ? "video/*" : mime);
                i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                act.startActivity(i);
            } catch (Exception e) { toast("Aucun lecteur vidéo disponible"); }
        });
    }

    // ------------------------------------------------------------------ vidéo plein écran

    private android.app.Dialog lecteur;
    private android.widget.VideoView video;

    /**
     * Lecteur plein écran : Dialog noir avec VideoView + MediaController (lecture, pause, avance, durée),
     * lu en streaming (URL du CDN signée telle quelle, User-Agent du client). Retour : ferme le lecteur
     * et revient à l'appli telle qu'elle était.
     */
    void playVideo(final String url, final String ua) {
        ui.post(() -> {
            fermerVideo();
            release(); // coupe l'audio en cours
            try {
                final android.app.Dialog d = new android.app.Dialog(act, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
                final android.widget.FrameLayout root = new android.widget.FrameLayout(act);
                root.setBackgroundColor(0xff000000);
                final android.widget.VideoView vv = new android.widget.VideoView(act);
                root.addView(vv, new android.widget.FrameLayout.LayoutParams(-1, -1, android.view.Gravity.CENTER));
                final android.widget.ProgressBar pb = new android.widget.ProgressBar(act);
                root.addView(pb, new android.widget.FrameLayout.LayoutParams(-2, -2, android.view.Gravity.CENTER));
                final android.widget.MediaController mc = new android.widget.MediaController(act);
                vv.setMediaController(mc);
                final boolean[] local = { false };
                // Repli : le lecteur système ne sait pas toujours lire une URL https signée en streaming
                // (redirection, moov en fin de fichier, Range refusé, ou simple blocage sans erreur) ;
                // on télécharge le fichier puis on le lit en local.
                final Runnable repli = () -> {
                    if (local[0] || lecteur != d) return;
                    local[0] = true;
                    pb.setVisibility(android.view.View.VISIBLE);
                    telecharger(url, ua, f -> {
                        if (lecteur != d) return;
                        if (f == null) { toast("Lecture impossible"); d.dismiss(); return; }
                        vv.setVideoPath(f.getAbsolutePath());
                    });
                };
                vv.setOnPreparedListener(mp -> { pb.setVisibility(android.view.View.GONE); ui.removeCallbacks(repli); vv.start(); mc.show(3000); });
                vv.setOnErrorListener((mp, what, extra) -> {
                    android.util.Log.w("phx-video", "lecture refusée (what=" + what + ", extra=" + extra + ")" + (local[0] ? " après téléchargement" : ""));
                    ui.removeCallbacks(repli);
                    if (local[0]) { toast("Lecture impossible"); d.dismiss(); } else repli.run();
                    return true;
                });
                ui.postDelayed(repli, 8000);
                d.setContentView(root);
                d.setCancelable(true);
                d.setOnDismissListener(x -> {
                    try { mc.hide(); vv.stopPlayback(); } catch (Exception ignored) { }
                    if (lecteur == d) { lecteur = null; video = null; }
                });
                lecteur = d; video = vv;
                java.util.HashMap<String, String> h = new java.util.HashMap<>();
                if (ua != null && !ua.isEmpty()) h.put("User-Agent", ua);
                vv.setVideoURI(Uri.parse(url), h);
                d.show();
                android.view.Window w = d.getWindow();
                if (w != null) {
                    w.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                    w.getDecorView().setSystemUiVisibility(android.view.View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | android.view.View.SYSTEM_UI_FLAG_FULLSCREEN
                        | android.view.View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | android.view.View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | android.view.View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | android.view.View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
                }
            } catch (Exception e) { toast("Lecture impossible"); fermerVideo(); }
        });
    }

    /** Télécharge une vidéo dans le cache (thread dédié) puis rappelle sur le thread UI (null : échec). */
    private void telecharger(final String url, final String ua, final java.util.function.Consumer<File> fin) {
        new Thread(() -> {
            File f = null;
            java.net.HttpURLConnection c = null;
            try {
                File dir = new File(act.getCacheDir(), "media"); dir.mkdirs();
                File tmp = new File(dir, "lecture.mp4");
                c = (java.net.HttpURLConnection) new java.net.URL(url).openConnection();
                if (ua != null && !ua.isEmpty()) c.setRequestProperty("User-Agent", ua);
                c.setConnectTimeout(15000); c.setReadTimeout(30000);
                if (c.getResponseCode() / 100 == 2) {
                    try (InputStream in = c.getInputStream(); OutputStream os = new java.io.FileOutputStream(tmp)) {
                        byte[] buf = new byte[64 * 1024]; int r;
                        while ((r = in.read(buf)) > 0) os.write(buf, 0, r);
                    }
                    f = tmp;
                } else android.util.Log.w("phx-video", "téléchargement : HTTP " + c.getResponseCode());
            } catch (Exception e) { android.util.Log.w("phx-video", "téléchargement impossible : " + e); }
            finally { if (c != null) c.disconnect(); }
            final File res = f;
            ui.post(() -> fin.accept(res));
        }, "phx-video").start();
    }

    private void fermerVideo() {
        if (lecteur != null) { try { lecteur.dismiss(); } catch (Exception ignored) { } lecteur = null; video = null; }
    }

    /** Appli en arrière-plan : met la vidéo en pause (le lecteur reste ouvert à la même position). */
    void onStop() {
        if (video != null) { try { video.pause(); } catch (Exception ignored) { } }
    }

    // ------------------------------------------------------------------ GIF vidéo

    private final Gifv gifv = new Gifv();
    void gifvStart(String key, String path) { gifv.start(key, path); }
    void gifvStop(String key) { gifv.stop(key); }
    void gifvStopAll() { gifv.stopAll(); }

    void toast(final String s) { ui.post(() -> Toast.makeText(act, s, Toast.LENGTH_SHORT).show()); }
}
