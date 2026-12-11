package fr.aragonite.phoenix;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * Fournisseur minimal (à la place de FileProvider, absent sans androidx) : sert en lecture seule les
 * fichiers du dossier cache/media de l'appli, pour le partage et le lecteur vidéo système.
 * URI : content://fr.aragonite.phoenix.media/<fichier>?name=<nom affiché>
 */
public class MediaProvider extends ContentProvider {
    static final String AUTHORITY = "fr.aragonite.phoenix.media";

    static Uri uriFor(String path, String name) {
        return new Uri.Builder().scheme("content").authority(AUTHORITY).appendPath(new File(path).getName())
                .appendQueryParameter("name", name == null ? new File(path).getName() : name).build();
    }

    private File fileOf(Uri u) throws FileNotFoundException {
        String seg = u.getLastPathSegment();
        if (seg == null || seg.contains("/") || seg.startsWith(".")) throw new FileNotFoundException();
        File f = new File(new File(getContext().getCacheDir(), "media"), seg);
        if (!f.isFile()) throw new FileNotFoundException(seg);
        return f;
    }

    @Override public boolean onCreate() { return true; }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        return ParcelFileDescriptor.open(fileOf(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override public Cursor query(Uri uri, String[] proj, String sel, String[] args, String sort) {
        String name = uri.getQueryParameter("name");
        long size = 0;
        try { size = fileOf(uri).length(); } catch (FileNotFoundException ignored) { }
        MatrixCursor c = new MatrixCursor(new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE });
        c.addRow(new Object[] { name == null ? uri.getLastPathSegment() : name, size });
        return c;
    }

    @Override public String getType(Uri uri) {
        String n = uri.getLastPathSegment() == null ? "" : uri.getLastPathSegment().toLowerCase();
        String ext = n.contains(".") ? n.substring(n.lastIndexOf('.') + 1) : "";
        String t = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
        return t == null ? "application/octet-stream" : t;
    }

    @Override public Uri insert(Uri uri, ContentValues v) { return null; }
    @Override public int delete(Uri uri, String s, String[] a) { return 0; }
    @Override public int update(Uri uri, ContentValues v, String s, String[] a) { return 0; }
}
