package fr.aragonite.phoenix;

import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.media.Image;
import android.media.ImageReader;
import android.media.MediaCodec;
import android.media.MediaExtractor;
import android.media.MediaFormat;

import java.nio.ByteBuffer;
import java.util.HashMap;

/**
 * GIF vidéo (embeds gifv : mp4 muet en boucle). Un décodeur (MediaExtractor + MediaCodec) par source,
 * dans son propre thread, cadencé sur les horodatages de la vidéo ; chaque image est renvoyée au
 * code natif en RGBA (PhoenixActivity.onGifvFrame). Sortie du décodeur sur la Surface d'un ImageReader
 * RGBA_8888 ; si l'appareil ne la fournit pas, repli sur la sortie YUV convertie ici. Aucun son
 * (la piste audio n'est jamais sélectionnée). Le natif décide quoi lancer et arrêter (éléments visibles).
 */
final class Gifv {
    private final HashMap<String, Decodeur> actifs = new HashMap<>();

    synchronized void start(String key, String path) {
        if (actifs.containsKey(key)) return;
        android.util.Log.i("phx-gifv", "démarrage " + path);
        Decodeur d = new Decodeur(key, path);
        actifs.put(key, d);
        d.start();
    }

    synchronized void stop(String key) {
        Decodeur d = actifs.remove(key);
        if (d != null) d.arreter();
    }

    /** Appli en arrière-plan : tout arrêter et prévenir le natif (reprise au prochain affichage). */
    synchronized void stopAll() {
        for (Decodeur d : actifs.values()) { d.arreter(); PhoenixActivity.onGifvFrame(d.key, null, -1, 0); }
        actifs.clear();
    }

    private synchronized void termine(Decodeur d) { if (actifs.get(d.key) == d) actifs.remove(d.key); }

    private final class Decodeur extends Thread {
        final String key, path;
        volatile boolean stop;

        Decodeur(String k, String p) { super("phx-gifv"); key = k; path = p; setDaemon(true); }

        void arreter() { stop = true; interrupt(); }

        @Override public void run() {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND);
            int r;
            try {
                try { r = boucle(true); }
                catch (Throwable t) {
                    // ex. UnsupportedOperationException : le décodeur produit du YUV (0x23) que l'ImageReader RGBA refuse
                    android.util.Log.w("phx-gifv", "sortie Surface RGBA refusée, repli YUV : " + t);
                    r = 2;
                }
                if (r == 2 && !stop) r = boucle(false);
            } catch (Throwable t) { r = 1; android.util.Log.w("phx-gifv", "décodage impossible : " + t); }
            termine(this);
            if (r == 1 && !stop) PhoenixActivity.onGifvFrame(key, null, 0, 0);
        }

        /** 0 : arrêté, 1 : erreur, 2 : sortie Surface inutilisable (réessayer en YUV). */
        private int boucle(boolean surface) throws Exception {
            MediaExtractor ex = new MediaExtractor();
            MediaCodec codec = null;
            ImageReader reader = null;
            try {
                ex.setDataSource(path);
                int piste = -1;
                MediaFormat f = null;
                for (int i = 0; i < ex.getTrackCount() && piste < 0; i++) {
                    MediaFormat tf = ex.getTrackFormat(i);
                    String m = tf.getString(MediaFormat.KEY_MIME);
                    if (m != null && m.startsWith("video/")) { piste = i; f = tf; }
                }
                if (piste < 0) return 1;
                ex.selectTrack(piste);
                int w = f.getInteger(MediaFormat.KEY_WIDTH), h = f.getInteger(MediaFormat.KEY_HEIGHT);
                codec = MediaCodec.createDecoderByType(f.getString(MediaFormat.KEY_MIME));
                if (surface) {
                    reader = ImageReader.newInstance(w, h, PixelFormat.RGBA_8888, 3);
                    codec.configure(f, reader.getSurface(), null, 0);
                } else {
                    f.setInteger(MediaFormat.KEY_COLOR_FORMAT, android.media.MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
                    codec.configure(f, null, null, 0);
                }
                codec.start();
                MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
                boolean entreeFin = false;
                long pts0 = -1, debutNs = 0;
                int images = 0, manquantes = 0;
                while (!stop) {
                    if (!entreeFin) {
                        int i = codec.dequeueInputBuffer(5000);
                        if (i >= 0) {
                            ByteBuffer b = codec.getInputBuffer(i);
                            int n = ex.readSampleData(b, 0);
                            if (n < 0) { codec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM); entreeFin = true; }
                            else { codec.queueInputBuffer(i, 0, n, ex.getSampleTime(), 0); ex.advance(); }
                        }
                    }
                    int o = codec.dequeueOutputBuffer(info, 5000);
                    if (o < 0) continue;
                    boolean fin = (info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
                    if (info.size > 0) {
                        // cadence : l'image sort à son horodatage (relatif à la première de la boucle)
                        if (pts0 < 0) { pts0 = info.presentationTimeUs; debutNs = System.nanoTime(); }
                        long cible = debutNs + (info.presentationTimeUs - pts0) * 1000L;
                        long attente = (cible - System.nanoTime()) / 1000000L;
                        if (attente > 0) { try { Thread.sleep(Math.min(attente, 1000)); } catch (InterruptedException e) { if (stop) { codec.releaseOutputBuffer(o, false); break; } } }
                        byte[] rgba = null;
                        if (surface) {
                            codec.releaseOutputBuffer(o, true);
                            Image im = null;
                            for (int t = 0; t < 40 && im == null && !stop; t++) {
                                im = reader.acquireLatestImage();
                                if (im == null) { try { Thread.sleep(2); } catch (InterruptedException e) { } }
                            }
                            if (im != null) { try { rgba = depuisRgba(im, w, h); } finally { im.close(); } }
                            else if (++manquantes >= 5 && images == 0) return 2;
                        } else {
                            Image im = codec.getOutputImage(o);
                            if (im != null) { try { rgba = depuisYuv(im); } finally { im.close(); } }
                            codec.releaseOutputBuffer(o, false);
                        }
                        if (rgba != null && !stop) {
                            images++;
                            PhoenixActivity.onGifvFrame(key, rgba, surface ? w : largeurYuv, surface ? h : hauteurYuv);
                        }
                    } else {
                        codec.releaseOutputBuffer(o, false);
                    }
                    if (fin) {
                        if (images == 0) return surface ? 2 : 1;
                        // boucle : retour au début
                        codec.flush();
                        ex.seekTo(0, MediaExtractor.SEEK_TO_CLOSEST_SYNC);
                        entreeFin = false; pts0 = -1; images = Math.max(images, 1);
                    }
                }
                return 0;
            } finally {
                try { if (codec != null) { codec.stop(); codec.release(); } } catch (Exception ignored) { }
                if (reader != null) reader.close();
                ex.release();
            }
        }

        private int largeurYuv, hauteurYuv;

        private byte[] depuisRgba(Image im, int w, int h) {
            Image.Plane p = im.getPlanes()[0];
            ByteBuffer buf = p.getBuffer();
            int ligne = p.getRowStride();
            byte[] out = new byte[w * h * 4];
            if (ligne == w * 4 && buf.remaining() >= out.length) { buf.get(out, 0, out.length); return out; }
            for (int y = 0; y < h; y++) { buf.position(y * ligne); buf.get(out, y * w * 4, w * 4); }
            return out;
        }

        /** YUV 4:2:0 (BT.601, plage limitée) vers RGBA, sur la zone utile de l'image. */
        private byte[] depuisYuv(Image im) {
            Rect c = im.getCropRect();
            int w = c.width() & ~1, h = c.height() & ~1;
            largeurYuv = w; hauteurYuv = h;
            Image.Plane[] pl = im.getPlanes();
            ByteBuffer by = pl[0].getBuffer(), bu = pl[1].getBuffer(), bv = pl[2].getBuffer();
            int sy = pl[0].getRowStride(), su = pl[1].getRowStride(), sv = pl[2].getRowStride();
            int pu = pl[1].getPixelStride(), pv = pl[2].getPixelStride();
            byte[] out = new byte[w * h * 4];
            int k = 0;
            for (int y = 0; y < h; y++) {
                for (int x = 0; x < w; x++) {
                    int Y = (by.get((y + c.top) * sy + x + c.left) & 0xff) - 16;
                    int U = (bu.get(((y + c.top) >> 1) * su + ((x + c.left) >> 1) * pu) & 0xff) - 128;
                    int V = (bv.get(((y + c.top) >> 1) * sv + ((x + c.left) >> 1) * pv) & 0xff) - 128;
                    int y1 = 298 * Y;
                    int r = (y1 + 409 * V + 128) >> 8, g = (y1 - 100 * U - 208 * V + 128) >> 8, b = (y1 + 516 * U + 128) >> 8;
                    out[k++] = (byte) (r < 0 ? 0 : r > 255 ? 255 : r);
                    out[k++] = (byte) (g < 0 ? 0 : g > 255 ? 255 : g);
                    out[k++] = (byte) (b < 0 ? 0 : b > 255 ? 255 : b);
                    out[k++] = (byte) 255;
                }
            }
            return out;
        }
    }
}
