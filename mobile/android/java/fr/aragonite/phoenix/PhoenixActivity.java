package fr.aragonite.phoenix;

import android.app.NativeActivity;
import android.content.Context;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * NativeActivity + vrai lien avec le clavier (InputConnection). Le texte du champ actif est tenu ici
 * dans un Editable ; chaque modification du clavier (saisie, correction, glisser, emoji, suppression)
 * est renvoyée au code natif sous forme d'état complet : texte, curseur, zone en composition.
 */
public class PhoenixActivity extends NativeActivity {
    static native void onImeState(String text, int cursor, int composeStart, int composeEnd);
    static native void onImeAction();
    /** Fichiers choisis (copiés dans le cache de l'appli) : chemins, noms affichés, types MIME. Tableaux vides : annulé. */
    static native void onFilesPicked(String[] paths, String[] names, String[] mimes);
    /** État de lecture d'un média (0 lecture, 1 pause, 2 fin, 3 erreur), positions en ms (Media.java). */
    static native void onMediaState(String key, int state, int posMs, int durMs);
    /** Image de GIF vidéo en RGBA (w, h > 0), erreur (w == 0) ou arrêt côté Java (w < 0) : voir Gifv.java. */
    static native void onGifvFrame(String key, byte[] rgba, int w, int h);

    /** Galerie (Galerie.java) : état de la permission, page d'éléments, miniature JPEG (octets vides : indisponible). */
    static native void onGalerieEtat(int etat);
    static native void onGalerieItems(int offset, long[] ids, String[] uris, int[] types, long[] durees, boolean fin);
    static native void onGalerieMiniature(long id, byte[] jpeg);

    /** Lien de l'instance reçu (intent VIEW) : URL complète. */
    static native void onMaj(int type, String texte);
    public void miseAJour(String url, String empreinte) { MiseAJour.lancer(this, url, empreinte); }

    static native void onLink(String url);
    /** Partage reçu (ACTION_SEND / SEND_MULTIPLE) : texte, puis fichiers copiés dans cacheDir/share (chemins, noms, types MIME). */
    static native void onShared(String text, String[] paths, String[] names, String[] mimes);

    /** Sélecteurs, alignés sur le code natif (PickKind). */
    static final int PICK_MEDIA = 0, PICK_FILES = 1, PICK_IMAGE = 2;
    private static final int REQ_PICK = 4242;
    /** Au-delà, le fichier n'est pas copié (l'instance refuse plus de 25 Mo) : chemin vide, taille dans le nom. */
    private static final long MAX_COPY = 25L * 1024 * 1024;

    /** Types de champ, alignés sur le code natif. */
    static final int KIND_TEXT = 0, KIND_EMAIL = 1, KIND_PASSWORD = 2, KIND_NUMBER = 3;

    private Galerie galerie;
    private Galerie galerie() { if (galerie == null) galerie = new Galerie(this); return galerie; }
    private boolean galerieOuverte;
    private static final int REQ_PHOTO = 4244;
    private android.net.Uri photoUri;

    // galerie du panneau « + » (appelés par le code natif, crates/phx-android/src/galerie.rs)
    public void galerieOuvrir() { runOnUiThread(() -> { galerieOuverte = true; galerie().ouvrir(); }); }
    public void galerieDemander() { runOnUiThread(() -> galerie().demander()); }
    public void galerieParametres() { runOnUiThread(() -> galerie().parametres()); }
    public void galerieCharger(int offset, int n) { galerie().charger(offset, n); }
    public void galerieMiniature(long id, String uri, boolean video) { galerie().miniature(id, uri, video); }
    /** Lit les contenus choisis dans la grille (ContentResolver) ; le résultat revient par onFilesPicked. */
    public void galerieJoindre(String[] uris) {
        final java.util.ArrayList<android.net.Uri> l = new java.util.ArrayList<>();
        for (String u : uris) l.add(android.net.Uri.parse(u));
        new Thread(() -> deliver(l), "phx-pick").start();
    }

    /** Capture photo par l'appareil photo système (ACTION_IMAGE_CAPTURE, image écrite dans MediaStore) ; sans appli photo : sélecteur. */
    public void galeriePhoto() {
        runOnUiThread(() -> {
            try {
                android.content.ContentValues v = new android.content.ContentValues();
                v.put(android.provider.MediaStore.Images.Media.DISPLAY_NAME, "PHX_" + System.currentTimeMillis() + ".jpg");
                v.put(android.provider.MediaStore.Images.Media.MIME_TYPE, "image/jpeg");
                if (android.os.Build.VERSION.SDK_INT >= 29) v.put(android.provider.MediaStore.Images.Media.RELATIVE_PATH, "DCIM/Camera");
                photoUri = getContentResolver().insert(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
                if (photoUri == null) throw new IllegalStateException("MediaStore");
                android.content.Intent i = new android.content.Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE);
                i.putExtra(android.provider.MediaStore.EXTRA_OUTPUT, photoUri);
                i.addFlags(android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION | android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivityForResult(i, REQ_PHOTO);
            } catch (Exception e) {
                if (photoUri != null) { try { getContentResolver().delete(photoUri, null, null); } catch (Exception ignored) { } photoUri = null; }
                pickFiles(PICK_MEDIA);
            }
        });
    }

    // notifications push (Push.java), appelés par le code natif (crates/phx-android/src/push.rs)
    public void pushActiver(String instance, String jeton) {
        Push.activer(this, instance, jeton);
        // permission demandée une fois d'office, et seulement si un distributeur peut servir
        android.content.SharedPreferences p = getSharedPreferences("phx", MODE_PRIVATE);
        if (!Push.permission(this) && !p.getBoolean("notif_demandee", false) && !Push.distributeurs(this).isEmpty()) {
            p.edit().putBoolean("notif_demandee", true).apply();
            runOnUiThread(() -> requestPermissions(new String[] { "android.permission.POST_NOTIFICATIONS" }, Push.REQ_PERMISSION));
        }
    }
    public void pushDesactiver() { Push.desactiver(this); }
    public String pushEtat() { return Push.etat(this); }
    /** Bouton « Autoriser » : nouvelle demande si Android l'accepte encore, sinon réglages de notification de l'appli. */
    public void pushPermission() {
        runOnUiThread(() -> {
            if (android.os.Build.VERSION.SDK_INT >= 33 && (shouldShowRequestPermissionRationale("android.permission.POST_NOTIFICATIONS")
                    || !getSharedPreferences("phx", MODE_PRIVATE).getBoolean("notif_demandee", false))) {
                getSharedPreferences("phx", MODE_PRIVATE).edit().putBoolean("notif_demandee", true).apply();
                requestPermissions(new String[] { "android.permission.POST_NOTIFICATIONS" }, Push.REQ_PERMISSION);
            } else {
                android.content.Intent i = new android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, getPackageName());
                try { startActivity(i); } catch (Exception ignored) { }
            }
        });
    }

    @Override public void onRequestPermissionsResult(int req, String[] perms, int[] res) {
        super.onRequestPermissionsResult(req, perms, res);
        if (req == Galerie.REQ) galerie().resultat();
    }

    @Override protected void onResume() {
        super.onResume();
        // appli au premier plan : les notifications de messages n'ont plus lieu d'être
        android.app.NotificationManager nm = getSystemService(android.app.NotificationManager.class);
        if (nm != null) nm.cancelAll();
        if (galerieOuverte && nativeReady) galerie().pousser();
    }

    private ImeView view;
    private int kind = KIND_TEXT;

    @Override protected void onCreate(Bundle b) {
        // avant le démarrage du code natif : le rapport du plantage précédent doit déjà être écrit
        Incidents.collect(this);
        Incidents.installHandler(this);
        super.onCreate(b);
        view = new ImeView(this);
        addContentView(view, new ViewGroup.LayoutParams(1, 1));
        // l'intent de lancement n'est livré qu'une fois les rappels natifs enregistrés (nativeReady)
        android.content.Intent first = getIntent();
        if (first != null && (first.getFlags() & android.content.Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) pendingIntent = first;
    }

    private boolean nativeReady;
    private android.content.Intent pendingIntent;

    @Override protected void onNewIntent(android.content.Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        if (nativeReady) handleIntent(i); else pendingIntent = i;
    }

    /** Appelé par le code natif quand `onLink` et `onShared` sont enregistrés. */
    public void nativeReady() {
        runOnUiThread(() -> {
            nativeReady = true;
            android.content.Intent i = pendingIntent;
            pendingIntent = null;
            if (i != null) handleIntent(i);
        });
    }

    /** Lien de l'instance (VIEW) ou partage (SEND, SEND_MULTIPLE) : transmis au code natif, une seule fois par intent. */
    private void handleIntent(android.content.Intent i) {
        if (i == null || i.getBooleanExtra("phx_done", false)) return;
        String a = i.getAction();
        if (android.content.Intent.ACTION_VIEW.equals(a) && i.getData() != null) {
            i.putExtra("phx_done", true);
            String s = i.getData().getScheme();
            if (s != null && (s.equalsIgnoreCase("https") || s.equalsIgnoreCase("http"))) onLink(i.getData().toString());
        } else if (android.content.Intent.ACTION_SEND.equals(a) || android.content.Intent.ACTION_SEND_MULTIPLE.equals(a)) {
            i.putExtra("phx_done", true);
            final java.util.ArrayList<android.net.Uri> uris = new java.util.ArrayList<>();
            if (android.content.Intent.ACTION_SEND.equals(a)) {
                android.net.Uri u = i.getParcelableExtra(android.content.Intent.EXTRA_STREAM);
                if (u != null) uris.add(u);
            } else {
                java.util.ArrayList<android.net.Uri> l = i.getParcelableArrayListExtra(android.content.Intent.EXTRA_STREAM);
                if (l != null) uris.addAll(l);
            }
            CharSequence t = i.getCharSequenceExtra(android.content.Intent.EXTRA_TEXT);
            final String text = t == null ? "" : t.toString();
            // lecture hors du thread UI (fichiers de plusieurs Mo, éventuellement distants)
            new Thread(() -> deliverShare(text, uris), "phx-share").start();
        }
    }

    /** Copie les fichiers partagés dans cacheDir/share (10 Mo au plus chacun) puis les passe au natif. */
    private void deliverShare(String text, java.util.List<android.net.Uri> uris) {
        java.io.File dir = new java.io.File(getCacheDir(), "share");
        dir.mkdirs();
        // purge des restes d'un partage précédent interrompu
        java.io.File[] old = dir.listFiles();
        if (old != null) for (java.io.File f : old) if (System.currentTimeMillis() - f.lastModified() > 3600_000L) f.delete();
        java.util.ArrayList<String> paths = new java.util.ArrayList<>(), names = new java.util.ArrayList<>(), mimes = new java.util.ArrayList<>();
        copyUris(uris, dir, paths, names, mimes);
        onShared(text, paths.toArray(new String[0]), names.toArray(new String[0]), mimes.toArray(new String[0]));
    }

    /** Appelé par le code natif : affiche le clavier pour un champ, avec son texte actuel. */
    public void showIme(final int k, final String text) {
        runOnUiThread(() -> {
            kind = k;
            view.setText(text);
            view.setFocusable(true);
            view.setFocusableInTouchMode(true);
            view.requestFocus();
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            imm.restartInput(view);
            imm.showSoftInput(view, 0);
        });
    }

    /** Le code natif a changé le texte du champ (envoi, effacement) : on resynchronise le clavier. */
    public void setImeText(final String text) {
        runOnUiThread(() -> {
            view.setText(text);
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            imm.restartInput(view);
        });
    }

    /** Copie un texte dans le presse-papiers (rapport d'incident). */
    public void copy(final String text) {
        runOnUiThread(() -> {
            android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
            cm.setPrimaryClip(android.content.ClipData.newPlainText("Rapport Fenix", text));
        });
    }

    /** Feuille de partage système pour un texte (lien d'invitation). */
    public void shareText(final String text) {
        runOnUiThread(() -> {
            try {
                android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_SEND);
                i.setType("text/plain");
                i.putExtra(android.content.Intent.EXTRA_TEXT, text);
                startActivity(android.content.Intent.createChooser(i, null));
            } catch (Exception e) { /* aucune appli de partage */ }
        });
    }

    /** Ouvre une URL (bouton lien d'un bot) dans le navigateur ; seuls http et https sont acceptés. */
    public void openUrl(final String url) {
        runOnUiThread(() -> {
            try {
                android.net.Uri u = android.net.Uri.parse(url);
                String s = u.getScheme();
                if (s == null || !(s.equalsIgnoreCase("http") || s.equalsIgnoreCase("https"))) return;
                android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW, u);
                i.addCategory(android.content.Intent.CATEGORY_BROWSABLE);
                startActivity(i);
            } catch (Exception e) {
                android.util.Log.w("phoenix", "ouverture de lien impossible : " + e);
            }
        });
    }

    /** Appelé par le code natif : ouvre le sélecteur système (galerie photos/vidéos ou fichiers), multi-sélection. */
    public void pickFiles(final int which) {
        runOnUiThread(() -> {
            android.content.Intent i;
            if (which == PICK_IMAGE) {
                i = new android.content.Intent(pickImagesAvailable() ? android.provider.MediaStore.ACTION_PICK_IMAGES : android.content.Intent.ACTION_GET_CONTENT);
                i.setType("image/*");
            } else if (which == PICK_MEDIA && pickImagesAvailable()) {
                // sélecteur de photos du système (Android 13+, ou rétroporté par Google Play)
                i = new android.content.Intent(android.provider.MediaStore.ACTION_PICK_IMAGES);
                i.putExtra(android.provider.MediaStore.EXTRA_PICK_IMAGES_MAX, 10);
            } else if (which == PICK_MEDIA) {
                i = new android.content.Intent(android.content.Intent.ACTION_GET_CONTENT);
                i.addCategory(android.content.Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(android.content.Intent.EXTRA_MIME_TYPES, new String[] { "image/*", "video/*" });
                i.putExtra(android.content.Intent.EXTRA_ALLOW_MULTIPLE, true);
            } else {
                i = new android.content.Intent(android.content.Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(android.content.Intent.CATEGORY_OPENABLE);
                i.setType("*/*");
                i.putExtra(android.content.Intent.EXTRA_ALLOW_MULTIPLE, true);
            }
            try { startActivityForResult(i, REQ_PICK); }
            catch (Exception e) { onFilesPicked(new String[0], new String[0], new String[0]); }
        });
    }

    private boolean pickImagesAvailable() {
        if (android.os.Build.VERSION.SDK_INT >= 33) return true;
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            try { return android.os.ext.SdkExtensions.getExtensionVersion(30) >= 2; } catch (Throwable t) { return false; }
        }
        return false;
    }

    @Override protected void onActivityResult(int req, int res, final android.content.Intent data) {
        super.onActivityResult(req, res, data);
        if (req == MiseAJour.SOURCES) {
            onMaj(3, getPackageManager().canRequestPackageInstalls() ? "accord" : "Autorisation requise");
            return;
        }
        if (req == REQ_PHOTO) {
            final android.net.Uri u = photoUri;
            photoUri = null;
            if (u == null) return;
            if (res == RESULT_OK) {
                final java.util.ArrayList<android.net.Uri> l = new java.util.ArrayList<>();
                l.add(u);
                new Thread(() -> deliver(l), "phx-pick").start();
            } else { try { getContentResolver().delete(u, null, null); } catch (Exception ignored) { } }
            return;
        }
        if (req != REQ_PICK) return;
        final java.util.ArrayList<android.net.Uri> uris = new java.util.ArrayList<>();
        if (res == RESULT_OK && data != null) {
            if (data.getClipData() != null) {
                android.content.ClipData cd = data.getClipData();
                for (int k = 0; k < cd.getItemCount(); k++) uris.add(cd.getItemAt(k).getUri());
            } else if (data.getData() != null) uris.add(data.getData());
        }
        // lecture hors du thread UI (fichiers de plusieurs Mo, éventuellement distants)
        new Thread(() -> deliver(uris), "phx-pick").start();
    }

    private void deliver(java.util.List<android.net.Uri> uris) {
        java.util.ArrayList<String> paths = new java.util.ArrayList<>(), names = new java.util.ArrayList<>(), mimes = new java.util.ArrayList<>();
        java.io.File dir = new java.io.File(getCacheDir(), "envois");
        dir.mkdirs();
        copyUris(uris, dir, paths, names, mimes);
        onFilesPicked(paths.toArray(new String[0]), names.toArray(new String[0]), mimes.toArray(new String[0]));
    }

    /** Copie des contenus (ContentResolver) dans `dir` ; au-delà de 10 Mo : chemin « trop-gros:taille », rien n'est copié. */
    private void copyUris(java.util.List<android.net.Uri> uris, java.io.File dir, java.util.List<String> paths, java.util.List<String> names, java.util.List<String> mimes) {
        android.content.ContentResolver cr = getContentResolver();
        int n = 0;
        for (android.net.Uri u : uris) {
            if (u == null) continue;
            String name = null; long size = -1;
            try (android.database.Cursor c = cr.query(u, new String[] { android.provider.OpenableColumns.DISPLAY_NAME, android.provider.OpenableColumns.SIZE }, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    int ni = c.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME), si = c.getColumnIndex(android.provider.OpenableColumns.SIZE);
                    if (ni >= 0) name = c.getString(ni);
                    if (si >= 0 && !c.isNull(si)) size = c.getLong(si);
                }
            } catch (Exception ignored) { }
            if (name == null || name.isEmpty()) name = u.getLastPathSegment() != null ? u.getLastPathSegment() : "fichier";
            String mime = cr.getType(u);
            if (mime == null) mime = "";
            if (size > MAX_COPY) {
                // trop gros : on ne copie pas, le code natif affiche l'erreur (taille passée dans le chemin)
                paths.add("trop-gros:" + size); names.add(name); mimes.add(mime); continue;
            }
            java.io.File out = new java.io.File(dir, System.currentTimeMillis() + "-" + (n++));
            try (java.io.InputStream in = cr.openInputStream(u); java.io.OutputStream os = new java.io.FileOutputStream(out)) {
                if (in == null) continue;
                byte[] buf = new byte[64 * 1024]; long total = 0; int r;
                while ((r = in.read(buf)) > 0) {
                    total += r;
                    if (total > MAX_COPY) break;
                    os.write(buf, 0, r);
                }
                if (total > MAX_COPY) { out.delete(); paths.add("trop-gros:" + total); names.add(name); mimes.add(mime); continue; }
            } catch (Exception e) { out.delete(); continue; }
            paths.add(out.getAbsolutePath()); names.add(name); mimes.add(mime);
        }
    }

    // médias (appelés par le code natif, crates/phx-android/src/media.rs) : voir Media.java
    private Media media;
    private Media media() { if (media == null) media = new Media(this); return media; }
    public void mediaPlay(String key, String path) { media().play(key, path); }
    public void mediaPause() { media().pause(); }
    public void mediaResume() { media().resume(); }
    public void mediaSeek(int ms) { media().seek(ms); }
    public void mediaStop() { media().stop(); }
    public void mediaSave(String path, String name, String mime) { media().save(path, name, mime); }
    public void mediaShare(String path, String name, String mime) { media().share(path, name, mime); }
    public void mediaOpenVideo(String path, String mime) { media().openVideo(path, mime); }
    public void mediaToast(String text) { media().toast(text); }
    public void mediaPlayVideo(String url, String ua) { media().playVideo(url, ua); }
    public void gifvStart(String key, String path) { media().gifvStart(key, path); }
    public void gifvStop(String key) { media().gifvStop(key); }

    @Override protected void onStop() {
        if (media != null) { media.onStop(); media.gifvStopAll(); }
        super.onStop();
    }

    public void hideIme() {
        runOnUiThread(() -> {
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            imm.hideSoftInputFromWindow(view.getWindowToken(), 0);
            view.clearFocus();
        });
    }

    final class ImeView extends View {
        final Editable editable = Editable.Factory.getInstance().newEditable("");
        ImeView(Context c) { super(c); }

        void setText(String t) {
            editable.clear();
            editable.append(t == null ? "" : t);
            Selection.setSelection(editable, editable.length());
            BaseInputConnection.removeComposingSpans(editable);
        }

        @Override public boolean onCheckIsTextEditor() { return true; }

        @Override public InputConnection onCreateInputConnection(EditorInfo out) {
            switch (kind) {
                case KIND_EMAIL: out.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS; break;
                case KIND_PASSWORD: out.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD; break;
                case KIND_NUMBER: out.inputType = InputType.TYPE_CLASS_NUMBER; break;
                default: out.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                        | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT | InputType.TYPE_TEXT_FLAG_MULTI_LINE;
            }
            out.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                    | (kind == KIND_TEXT ? EditorInfo.IME_FLAG_NO_ENTER_ACTION : EditorInfo.IME_ACTION_DONE);
            out.initialSelStart = Selection.getSelectionStart(editable);
            out.initialSelEnd = Selection.getSelectionEnd(editable);
            return new Conn(this);
        }

        void sync() {
            String t = editable.toString();
            int cur = Selection.getSelectionEnd(editable);
            int cs = BaseInputConnection.getComposingSpanStart(editable);
            int ce = BaseInputConnection.getComposingSpanEnd(editable);
            onImeState(t, Math.max(0, cur), cs, ce);
        }
    }

    final class Conn extends BaseInputConnection {
        private final ImeView v;
        Conn(ImeView v) { super(v, true); this.v = v; }
        @Override public Editable getEditable() { return v.editable; }

        @Override public boolean commitText(CharSequence text, int pos) {
            boolean r = super.commitText(text, pos); v.sync(); return r;
        }
        @Override public boolean setComposingText(CharSequence text, int pos) { boolean r = super.setComposingText(text, pos); v.sync(); return r; }
        @Override public boolean setComposingRegion(int s, int e) { boolean r = super.setComposingRegion(s, e); v.sync(); return r; }
        @Override public boolean finishComposingText() { boolean r = super.finishComposingText(); v.sync(); return r; }
        @Override public boolean deleteSurroundingText(int b, int a) { boolean r = super.deleteSurroundingText(b, a); v.sync(); return r; }
        @Override public boolean deleteSurroundingTextInCodePoints(int b, int a) { boolean r = super.deleteSurroundingTextInCodePoints(b, a); v.sync(); return r; }
        @Override public boolean setSelection(int s, int e) { boolean r = super.setSelection(s, e); v.sync(); return r; }
        @Override public boolean performEditorAction(int a) { onImeAction(); return true; }

        @Override public boolean sendKeyEvent(KeyEvent e) {
            if (e.getAction() != KeyEvent.ACTION_DOWN) return true;
            switch (e.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL: {
                    Editable ed = v.editable;
                    int s = Selection.getSelectionStart(ed), en = Selection.getSelectionEnd(ed);
                    if (s != en) ed.delete(Math.min(s, en), Math.max(s, en));
                    else if (s > 0) {
                        // supprime un caractère entier (emoji compris)
                        int p = Character.offsetByCodePoints(ed, s, -1);
                        ed.delete(p, s);
                    }
                    v.sync(); return true;
                }
                case KeyEvent.KEYCODE_ENTER:
                    // compositeur : retour à la ligne (l'envoi passe par le bouton, comme l'appli officielle)
                    if (kind == KIND_TEXT) { commitText("\n", 1); } else { onImeAction(); }
                    return true;
                default: {
                    int ch = e.getUnicodeChar(e.getMetaState());
                    if (ch != 0) { commitText(new String(Character.toChars(ch)), 1); return true; }
                    return super.sendKeyEvent(e);
                }
            }
        }
    }
}
