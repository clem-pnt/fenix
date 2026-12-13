package fr.aragonite.phoenix;

import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.security.KeyFactory;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.PrivateKey;
import java.security.PublicKey;
import java.security.interfaces.ECPublicKey;
import java.security.spec.ECGenParameterSpec;
import java.security.spec.ECPoint;
import java.security.spec.ECPublicKeySpec;
import java.security.spec.PKCS8EncodedKeySpec;
import java.security.spec.X509EncodedKeySpec;
import java.util.Arrays;
import java.util.Base64;

import javax.crypto.Cipher;
import javax.crypto.KeyAgreement;
import javax.crypto.Mac;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Déchiffrement des messages Web Push (RFC 8291, aes128gcm) reçus par UnifiedPush. Uniquement
 * java.* : testable hors d'Android. Clés de l'appareil : paire P-256 (privée PKCS8, publique X.509,
 * en base64url) et secret d'authentification de 16 octets.
 */
final class PushChiffre {
    private PushChiffre() { }

    static String b64(byte[] b) { return Base64.getUrlEncoder().withoutPadding().encodeToString(b); }
    static byte[] deb64(String s) { return Base64.getUrlDecoder().decode(s.trim().replace("=", "")); }

    /** Nouvelle paire : { privée PKCS8, publique X.509, publique brute (65 octets, p256dh), auth } en base64url. */
    static String[] nouvellesCles() throws Exception {
        KeyPairGenerator g = KeyPairGenerator.getInstance("EC");
        g.initialize(new ECGenParameterSpec("secp256r1"));
        KeyPair kp = g.generateKeyPair();
        byte[] auth = new byte[16];
        new java.security.SecureRandom().nextBytes(auth);
        return new String[] { b64(kp.getPrivate().getEncoded()), b64(kp.getPublic().getEncoded()), b64(brute((ECPublicKey) kp.getPublic())), b64(auth) };
    }

    /** Point non compressé (0x04 ‖ x ‖ y). */
    static byte[] brute(ECPublicKey k) {
        byte[] out = new byte[65];
        out[0] = 4;
        place(k.getW().getAffineX(), out, 1);
        place(k.getW().getAffineY(), out, 33);
        return out;
    }

    private static void place(BigInteger v, byte[] out, int at) {
        byte[] b = v.toByteArray();
        int n = Math.min(b.length, 32);
        System.arraycopy(b, b.length - n, out, at + 32 - n, n);
    }

    private static byte[] hmac(byte[] key, byte[]... parts) throws Exception {
        Mac m = Mac.getInstance("HmacSHA256");
        m.init(new SecretKeySpec(key, "HmacSHA256"));
        for (byte[] p : parts) m.update(p);
        return m.doFinal();
    }

    private static byte[] txt(String s) { return s.getBytes(StandardCharsets.US_ASCII); }

    /** Texte clair du message `corps`, ou exception si la clé ou le format ne conviennent pas. */
    static byte[] dechiffrer(String privee, String publique, String auth, byte[] corps) throws Exception {
        if (corps.length < 21) throw new IllegalArgumentException("en-tête tronqué");
        KeyFactory kf = KeyFactory.getInstance("EC");
        PrivateKey priv = kf.generatePrivate(new PKCS8EncodedKeySpec(deb64(privee)));
        ECPublicKey pub = (ECPublicKey) kf.generatePublic(new X509EncodedKeySpec(deb64(publique)));
        byte[] salt = Arrays.copyOfRange(corps, 0, 16);
        int idlen = corps[20] & 0xff;
        if (idlen != 65 || corps.length < 21 + idlen + 17) throw new IllegalArgumentException("clé d'envoi invalide");
        byte[] cleEnvoi = Arrays.copyOfRange(corps, 21, 21 + idlen);
        byte[] chiffre = Arrays.copyOfRange(corps, 21 + idlen, corps.length);
        ECPoint pt = new ECPoint(new BigInteger(1, Arrays.copyOfRange(cleEnvoi, 1, 33)), new BigInteger(1, Arrays.copyOfRange(cleEnvoi, 33, 65)));
        PublicKey envoi = kf.generatePublic(new ECPublicKeySpec(pt, pub.getParams()));
        KeyAgreement ka = KeyAgreement.getInstance("ECDH");
        ka.init(priv);
        ka.doPhase(envoi, true);
        byte[] ecdh = ka.generateSecret();
        byte[] un = { 1 };
        byte[] prkCle = hmac(deb64(auth), ecdh);
        byte[] ikm = hmac(prkCle, txt("WebPush: info\0"), brute(pub), cleEnvoi, un);
        byte[] prk = hmac(salt, ikm);
        byte[] cek = Arrays.copyOf(hmac(prk, txt("Content-Encoding: aes128gcm\0"), un), 16);
        byte[] nonce = Arrays.copyOf(hmac(prk, txt("Content-Encoding: nonce\0"), un), 12);
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        c.init(Cipher.DECRYPT_MODE, new SecretKeySpec(cek, "AES"), new GCMParameterSpec(128, nonce));
        byte[] clair = c.doFinal(chiffre);
        int n = clair.length;
        while (n > 0 && clair[n - 1] == 0) n--;
        if (n == 0 || clair[n - 1] != 2) throw new IllegalArgumentException("délimiteur manquant");
        return Arrays.copyOf(clair, n - 1);
    }
}
