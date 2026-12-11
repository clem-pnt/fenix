package fr.aragonite.phoenix;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.webkit.JavascriptInterface;
import android.webkit.WebSettings;
import android.webkit.WebView;
import java.io.FileOutputStream;

/**
 * Captcha hCaptcha demandé par Discord (connexion, envoi). Lancé par le code natif via une Intent ;
 * le jeton obtenu est écrit dans le fichier "out" (vide si annulé), que la boucle native relit.
 * La page est servie avec l'origine https://discord.com, comme dans l'appli officielle.
 */
public class CaptchaActivity extends Activity {
    private String out;
    private boolean written;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        out = getIntent().getStringExtra("out");
        String sitekey = getIntent().getStringExtra("sitekey");
        String rqdata = getIntent().getStringExtra("rqdata");
        WebView w = new WebView(this);
        w.setBackgroundColor(Color.rgb(0x1a, 0x1a, 0x1e));
        WebSettings s = w.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        w.addJavascriptInterface(new Object() {
            @JavascriptInterface public void done(String token) { finishWith(token); }
        }, "Phx");
        String html = "<!doctype html><html><head><meta name=viewport content='width=device-width,initial-scale=1'>"
            + "<style>html,body{margin:0;height:100%;background:#1a1a1e;color:#dbdee1;font-family:sans-serif}"
            + "body{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px}</style>"
            + "<script>function go(){var id=hcaptcha.render('c',{sitekey:" + q(sitekey) + ",theme:'dark',"
            + "callback:function(t){Phx.done(t)}});var rq=" + q(rqdata) + ";if(rq)hcaptcha.setData(id,{rqdata:rq});}</script>"
            + "<script src='https://js.hcaptcha.com/1/api.js?onload=go&render=explicit&recaptchacompat=off' async defer></script>"
            + "</head><body><div>Vérification demandée par Discord</div><div id=c></div></body></html>";
        w.loadDataWithBaseURL("https://discord.com/", html, "text/html", "utf-8", null);
        setContentView(w);
    }

    private static String q(String s) {
        if (s == null) return "null";
        StringBuilder o = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            if (c == '"' || c == '\\') o.append('\\').append(c);
            else if (c < 32 || c == '<' || c == '>') o.append(String.format("\\u%04x", (int) c));
            else o.append(c);
        }
        return o.append('"').toString();
    }

    private synchronized void finishWith(String token) {
        if (written) return;
        written = true;
        // écriture atomique : fichier temporaire puis renommage (la boucle native lit dès que le fichier existe)
        java.io.File tmp = new java.io.File(out + ".tmp");
        try (FileOutputStream f = new FileOutputStream(tmp)) { f.write(token.getBytes("UTF-8")); } catch (Exception e) { }
        tmp.renameTo(new java.io.File(out));
        runOnUiThread(this::finish);
    }

    @Override public void onBackPressed() { finishWith(""); }
    @Override protected void onDestroy() { if (!written) finishWith(""); super.onDestroy(); }
}
