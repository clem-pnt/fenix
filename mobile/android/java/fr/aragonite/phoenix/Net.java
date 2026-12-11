package fr.aragonite.phoenix;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;

import okhttp3.Call;
import okhttp3.Callback;
import okhttp3.Cookie;
import okhttp3.CookieJar;
import okhttp3.Headers;
import okhttp3.HttpUrl;
import okhttp3.MediaType;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.RequestBody;
import okhttp3.Response;
import okhttp3.WebSocket;
import okhttp3.WebSocketListener;
import okio.ByteString;

/**
 * Pont réseau : toutes les requêtes du mode Discord passent par OkHttp, la pile HTTP/TLS de l'appli
 * officielle (React Native). Empreinte TLS, HTTP/2, compression et cookies sont donc ceux d'OkHttp
 * sur le TLS du système. Les réponses remontent au code natif par onResponse / onWs.
 */
public final class Net {
    static native void onResponse(long id, int status, String[] headers, byte[] body, String error);
    /** kind : 0 ouvert, 1 texte, 2 binaire, 3 fermé (code), 4 échec */
    static native void onWs(long id, int kind, String text, byte[] bin, int code);

    private static OkHttpClient client;
    private static final Map<Long, WebSocket> sockets = new ConcurrentHashMap<>();

    /** Cookies en mémoire par domaine (__dcfduid, __sdcfduid, __cfruid…), comme le CookieJar de l'appli. */
    private static final class Jar implements CookieJar {
        private final Map<String, List<Cookie>> store = new ConcurrentHashMap<>();
        @Override public synchronized void saveFromResponse(HttpUrl url, List<Cookie> cookies) {
            List<Cookie> l = store.get(url.host());
            if (l == null) { l = new ArrayList<>(); store.put(url.host(), l); }
            for (Cookie c : cookies) {
                for (int i = l.size() - 1; i >= 0; i--) if (l.get(i).name().equals(c.name())) l.remove(i);
                l.add(c);
            }
        }
        @Override public synchronized List<Cookie> loadForRequest(HttpUrl url) {
            List<Cookie> out = new ArrayList<>();
            List<Cookie> l = store.get(url.host());
            if (l != null) {
                long now = System.currentTimeMillis();
                for (Cookie c : l) if (c.expiresAt() > now && c.matches(url)) out.add(c);
            }
            return out;
        }
    }

    private static synchronized OkHttpClient c() {
        if (client == null) {
            client = new OkHttpClient.Builder()
                .cookieJar(new Jar())
                .connectTimeout(15, TimeUnit.SECONDS)
                .readTimeout(30, TimeUnit.SECONDS)
                .writeTimeout(30, TimeUnit.SECONDS)
                .build();
        }
        return client;
    }

    private static Headers headers(String[] kv) {
        Headers.Builder h = new Headers.Builder();
        for (int i = 0; i + 1 < kv.length; i += 2) h.add(kv[i], kv[i + 1]);
        return h.build();
    }

    public static void request(final long id, String method, String url, String[] kv, byte[] body) {
        try {
            Headers h = headers(kv);
            RequestBody rb = null;
            if (body != null) {
                String ct = h.get("content-type");
                rb = RequestBody.create(body, ct == null ? null : MediaType.parse(ct));
            } else if (method.equals("POST") || method.equals("PUT") || method.equals("PATCH")) {
                rb = RequestBody.create(new byte[0], null);
            }
            Request req = new Request.Builder().url(url).headers(h).method(method, rb).build();
            c().newCall(req).enqueue(new Callback() {
                @Override public void onFailure(Call call, IOException e) { Net.onResponse(id, 0, new String[0], null, String.valueOf(e)); }
                @Override public void onResponse(Call call, Response r) {
                    try {
                        Headers rh = r.headers();
                        String[] out = new String[rh.size() * 2];
                        for (int i = 0; i < rh.size(); i++) { out[2 * i] = rh.name(i); out[2 * i + 1] = rh.value(i); }
                        byte[] b = r.body() != null ? r.body().bytes() : new byte[0];
                        Net.onResponse(id, r.code(), out, b, null);
                    } catch (Exception e) {
                        Net.onResponse(id, 0, new String[0], null, String.valueOf(e));
                    } finally { r.close(); }
                }
            });
        } catch (Exception e) {
            onResponse(id, 0, new String[0], null, String.valueOf(e));
        }
    }

    public static void wsOpen(final long id, String url, String[] kv) {
        try {
            Request req = new Request.Builder().url(url).headers(headers(kv)).build();
            WebSocket w = c().newWebSocket(req, new WebSocketListener() {
                @Override public void onOpen(WebSocket s, Response r) { onWs(id, 0, null, null, 0); }
                @Override public void onMessage(WebSocket s, String t) { onWs(id, 1, t, null, 0); }
                @Override public void onMessage(WebSocket s, ByteString b) { onWs(id, 2, null, b.toByteArray(), 0); }
                @Override public void onClosing(WebSocket s, int code, String reason) { s.close(1000, null); onWs(id, 3, reason, null, code); sockets.remove(id); }
                @Override public void onFailure(WebSocket s, Throwable t, Response r) { onWs(id, 4, String.valueOf(t), null, 1006); sockets.remove(id); }
            });
            sockets.put(id, w);
        } catch (Exception e) {
            onWs(id, 4, String.valueOf(e), null, 1006);
        }
    }

    public static boolean wsSend(long id, String text) {
        WebSocket w = sockets.get(id);
        return w != null && w.send(text);
    }

    public static void wsClose(long id) {
        WebSocket w = sockets.remove(id);
        if (w != null) w.close(1000, null);
    }
}
