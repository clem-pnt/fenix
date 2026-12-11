package fr.aragonite.phoenix;

import android.Manifest;
import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.MediaStore;
import android.util.Size;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Galerie du panneau « + » : permission d'accès aux médias, liste MediaStore (images + vidéos, du plus récent au plus
 * ancien, par pages) et miniatures JPEG ~256 px. Tout est renvoyé au code natif (rappels dans PhoenixActivity) ;
 * aucun cache ici, le code natif garde les miniatures visibles.
 */
final class Galerie {
    /** États de la permission, alignés sur le code natif (GalPerm). */
    static final int ACCORDEE = 0, PARTIELLE = 1, REFUSEE = 2, DEFINITIVE = 3;
    static final int REQ = 4343;
    private static final int TAILLE = 256;

    private final Activity act;
    private final ExecutorService fond = Executors.newFixedThreadPool(3);
    private final ExecutorService pages = Executors.newSingleThreadExecutor();

    Galerie(Activity a) { act = a; }

    private SharedPreferences prefs() { return act.getSharedPreferences("galerie", Activity.MODE_PRIVATE); }

    private boolean accorde(String p) { return act.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED; }

    private String[] permissions() {
        if (Build.VERSION.SDK_INT >= 34) return new String[] { Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, "android.permission.READ_MEDIA_VISUAL_USER_SELECTED" };
        if (Build.VERSION.SDK_INT >= 33) return new String[] { Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO };
        return new String[] { Manifest.permission.READ_EXTERNAL_STORAGE };
    }

    int etat() {
        if (Build.VERSION.SDK_INT >= 33) {
            if (accorde(Manifest.permission.READ_MEDIA_IMAGES) || accorde(Manifest.permission.READ_MEDIA_VIDEO)) return ACCORDEE;
            if (Build.VERSION.SDK_INT >= 34 && accorde("android.permission.READ_MEDIA_VISUAL_USER_SELECTED")) return PARTIELLE;
        } else if (accorde(Manifest.permission.READ_EXTERNAL_STORAGE)) return ACCORDEE;
        // refusée : définitive quand le système ne propose plus la boîte de dialogue
        if (prefs().getInt("refus", 0) >= 1) {
            for (String p : permissions()) if (act.shouldShowRequestPermissionRationale(p)) return REFUSEE;
            return DEFINITIVE;
        }
        return REFUSEE;
    }

    /** Ouverture du panneau : première demande si jamais posée, sinon simple état. */
    void ouvrir() {
        int e = etat();
        if (e == REFUSEE && !prefs().getBoolean("demande", false)) demander();
        else pousser();
    }

    void demander() {
        prefs().edit().putBoolean("demande", true).apply();
        act.requestPermissions(permissions(), REQ);
    }

    /** Retour de requestPermissions : compte les refus (pour détecter le refus définitif), puis pousse l'état. */
    void resultat() {
        int e = etat();
        if (e == REFUSEE || e == DEFINITIVE) prefs().edit().putInt("refus", prefs().getInt("refus", 0) + 1).apply();
        pousser();
    }

    void pousser() { PhoenixActivity.onGalerieEtat(etat()); }

    void parametres() {
        try {
            android.content.Intent i = new android.content.Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + act.getPackageName()));
            act.startActivity(i);
        } catch (Exception ignored) { }
    }

    private static Uri uriDe(long id, boolean video) {
        return ContentUris.withAppendedId(video ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI : MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id);
    }

    /** Page de `n` éléments à partir de `offset`, du plus récent au plus ancien. */
    void charger(final int offset, final int n) {
        pages.execute(() -> {
            ArrayList<Long> ids = new ArrayList<>(), durs = new ArrayList<>();
            ArrayList<Integer> types = new ArrayList<>();
            ArrayList<String> uris = new ArrayList<>();
            try {
                boolean duree = Build.VERSION.SDK_INT >= 29;
                String[] col = duree ? new String[] { MediaStore.Files.FileColumns._ID, MediaStore.Files.FileColumns.MEDIA_TYPE, "duration" }
                                     : new String[] { MediaStore.Files.FileColumns._ID, MediaStore.Files.FileColumns.MEDIA_TYPE };
                Bundle q = new Bundle();
                q.putString(ContentResolver.QUERY_ARG_SQL_SELECTION, MediaStore.Files.FileColumns.MEDIA_TYPE + " IN (?, ?)");
                q.putStringArray(ContentResolver.QUERY_ARG_SQL_SELECTION_ARGS, new String[] {
                        String.valueOf(MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE), String.valueOf(MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO) });
                q.putString(ContentResolver.QUERY_ARG_SQL_SORT_ORDER, MediaStore.Files.FileColumns.DATE_ADDED + " DESC, " + MediaStore.Files.FileColumns._ID + " DESC");
                q.putInt(ContentResolver.QUERY_ARG_LIMIT, n);
                q.putInt(ContentResolver.QUERY_ARG_OFFSET, offset);
                try (Cursor c = act.getContentResolver().query(MediaStore.Files.getContentUri("external"), col, q, null)) {
                    while (c != null && c.moveToNext()) {
                        long id = c.getLong(0);
                        boolean video = c.getInt(1) == MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO;
                        ids.add(id); types.add(video ? 1 : 0); uris.add(uriDe(id, video).toString());
                        durs.add(duree && video && !c.isNull(2) ? c.getLong(2) : 0L);
                    }
                }
            } catch (Exception e) {
                android.util.Log.w("phoenix", "galerie : lecture impossible : " + e);
            }
            long[] a = new long[ids.size()], d = new long[ids.size()];
            int[] t = new int[ids.size()];
            for (int k = 0; k < a.length; k++) { a[k] = ids.get(k); d[k] = durs.get(k); t[k] = types.get(k); }
            PhoenixActivity.onGalerieItems(offset, a, uris.toArray(new String[0]), t, d, a.length < n);
        });
    }

    /** Miniature JPEG d'un élément (octets vides : indisponible). */
    void miniature(final long id, final String uri, final boolean video) {
        fond.execute(() -> {
            byte[] out = new byte[0];
            try {
                Bitmap b = bitmap(Uri.parse(uri), video);
                if (b != null) {
                    ByteArrayOutputStream s = new ByteArrayOutputStream();
                    b.compress(Bitmap.CompressFormat.JPEG, 80, s);
                    out = s.toByteArray();
                    b.recycle();
                }
            } catch (Throwable e) {
                android.util.Log.w("phoenix", "galerie : miniature impossible : " + e);
            }
            PhoenixActivity.onGalerieMiniature(id, out);
        });
    }

    private Bitmap bitmap(Uri u, boolean video) throws Exception {
        ContentResolver cr = act.getContentResolver();
        if (Build.VERSION.SDK_INT >= 29) return cr.loadThumbnail(u, new Size(TAILLE, TAILLE), null);
        if (video) {
            android.media.MediaMetadataRetriever m = new android.media.MediaMetadataRetriever();
            try { m.setDataSource(act, u); return m.getFrameAtTime(); } finally { m.release(); }
        }
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        try (InputStream in = cr.openInputStream(u)) { BitmapFactory.decodeStream(in, null, o); }
        int s = 1;
        while (o.outWidth / (s * 2) >= TAILLE && o.outHeight / (s * 2) >= TAILLE) s *= 2;
        o = new BitmapFactory.Options();
        o.inSampleSize = s;
        try (InputStream in = cr.openInputStream(u)) { return BitmapFactory.decodeStream(in, null, o); }
    }
}
