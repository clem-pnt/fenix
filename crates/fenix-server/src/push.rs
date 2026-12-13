//! Push notifications without Google: Web Push (RFC 8030) to the endpoints UnifiedPush
//! distributors (ntfy...) hand to the mobile app, payload encrypted per RFC 8291 (aes128gcm) and
//! requests signed with the instance's VAPID key (RFC 8292, `<data>/vapid.key`).
//!
//! Each device registers its endpoint with the token it is signed in with. A new message is
//! pushed to the devices of the people who can see it, except its author, devices whose app is
//! open (live gateway session of that token, not in the background) and people whose notification
//! settings say no. Sending happens in a background task; endpoints answering 404 or 410 are
//! forgotten.

use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use anyhow::{Context, Result, anyhow, bail};
use axum::Json;
use axum::body::Bytes;
use axum::extract::State as Ext;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use rand::RngCore;
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Sha256;

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::snowflake::now_ms;
use crate::{Shared, store};

/// Record size announced in the aes128gcm header; a push message is a single record.
const RECORD_SIZE: u32 = 4096;
/// Longest cleartext a UnifiedPush message may carry.
pub const MAX_PLAINTEXT: usize = 3993;
/// Excerpt of the message text put in the notification, in characters.
const EXCERPT_CHARS: usize = 180;
/// Devices registered per account; the oldest go first.
const PER_USER: i64 = 20;
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the push service keeps a message for an unreachable device.
const TTL_SECS: u32 = 24 * 3600;

pub struct Push {
    key: SecretKey,
    client: reqwest::Client,
    /// Accept `http://` endpoints (tests, local experiments); otherwise HTTPS only.
    allow_http: bool,
}

fn b64(data: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

/// Base64url with or without padding (clients differ).
fn unb64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    URL_SAFE_NO_PAD
        .decode(s)
        .or_else(|_| URL_SAFE.decode(s))
        .ok()
}

/// Addresses a push endpoint may resolve to: public unicast only.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
                || (o[0] == 198 && (o[1] & 0xfe) == 18))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80)
        }
    }
}

/// DNS resolution that drops non-public addresses (a name pointing at 127.0.0.1 fails).
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| is_public(a.ip()))
                .collect();
            if addrs.is_empty() {
                return Err("push endpoint does not resolve to a public address".into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

impl Push {
    fn with_key(key: SecretKey, allow_http: bool) -> Self {
        let client = reqwest::Client::builder()
            .timeout(SEND_TIMEOUT)
            .connect_timeout(SEND_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none());
        // Endpoints come from users: never reach the instance's own network (loopback, LAN,
        // link-local…), except on throwaway instances used by tests.
        let client = if allow_http {
            client
        } else {
            client.dns_resolver(std::sync::Arc::new(PublicOnly))
        };
        let client = client
            .user_agent(concat!("fenix-server/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        Self {
            key,
            client,
            allow_http,
        }
    }

    /// Throwaway VAPID key (ephemeral instances, tests).
    pub fn generate(allow_http: bool) -> Self {
        Self::with_key(SecretKey::random(&mut rand::rngs::OsRng), allow_http)
    }

    /// The instance's VAPID key, created on first use.
    pub fn load_or_create(path: &Path, allow_http: bool) -> Result<Self> {
        if !path.exists() {
            let key = SecretKey::random(&mut rand::rngs::OsRng);
            crate::identity::write_private(path, b64(key.to_bytes()).as_bytes())?;
            tracing::info!("VAPID key created in {}", path.display());
        }
        let raw =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let bytes = unb64(&raw).context("VAPID key is not base64")?;
        let key = SecretKey::from_slice(&bytes).map_err(|_| anyhow!("invalid VAPID key"))?;
        Ok(Self::with_key(key, allow_http))
    }

    /// VAPID public key (uncompressed P-256 point, base64url): what the app passes to the
    /// distributor when registering.
    pub fn public_key(&self) -> String {
        b64(self.key.public_key().to_encoded_point(false).as_bytes())
    }

    /// `Authorization` header for a request to `endpoint` (RFC 8292).
    pub fn vapid_header(&self, endpoint: &str, subject: &str) -> Result<String> {
        let url = reqwest::Url::parse(endpoint)?;
        let aud = url.origin().ascii_serialization();
        let exp = now_ms() / 1000 + 12 * 3600;
        let head = b64(r#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = b64(json!({ "aud": aud, "exp": exp, "sub": subject }).to_string());
        let input = format!("{head}.{claims}");
        let sig: p256::ecdsa::Signature =
            p256::ecdsa::SigningKey::from(&self.key).sign(input.as_bytes());
        Ok(format!(
            "vapid t={input}.{}, k={}",
            b64(sig.to_bytes()),
            self.public_key()
        ))
    }

    fn endpoint_ok(&self, endpoint: &str) -> bool {
        let Ok(url) = reqwest::Url::parse(endpoint) else {
            return false;
        };
        let scheme_ok = url.scheme() == "https" || (self.allow_http && url.scheme() == "http");
        let host_ok = match url.host_str() {
            None => false,
            Some(_) if self.allow_http => true,
            Some(h) => match h.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
                Ok(ip) => is_public(ip),
                Err(_) => !(h == "localhost" || h.ends_with(".localhost")),
            },
        };
        scheme_ok && host_ok && endpoint.len() <= 1000
    }

    /// Sends one push message. `Ok(false)`: the endpoint is gone (404, 410).
    async fn deliver(&self, sub: &Subscription, subject: &str, payload: &[u8]) -> Result<bool> {
        let p256dh = unb64(&sub.p256dh).context("p256dh")?;
        let auth = unb64(&sub.auth).context("auth")?;
        let body = encrypt(&p256dh, &auth, payload)?;
        let res = self
            .client
            .post(&sub.endpoint)
            .header("TTL", TTL_SECS.to_string())
            .header("Urgency", "high")
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("Authorization", self.vapid_header(&sub.endpoint, subject)?)
            .body(body)
            .send()
            .await?;
        match res.status().as_u16() {
            404 | 410 => Ok(false),
            200..=299 => Ok(true),
            code => bail!("push service answered {code}"),
        }
    }
}

// --- RFC 8291 ------------------------------------------------------------------------------------

/// Content encryption key and nonce for a message (RFC 8291 section 3.4).
fn derive(
    ecdh: &[u8],
    auth: &[u8],
    ua_public: &[u8],
    as_public: &[u8],
    salt: &[u8],
) -> Result<([u8; 16], [u8; 12])> {
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_public);
    info.extend_from_slice(as_public);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), ecdh)
        .expand(&info, &mut ikm)
        .map_err(|_| anyhow!("hkdf"))?;
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|_| anyhow!("hkdf"))?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce)
        .map_err(|_| anyhow!("hkdf"))?;
    Ok((cek, nonce))
}

/// Encrypts `plaintext` for the subscription keys `ua_public` (p256dh) and `auth`.
pub fn encrypt(ua_public: &[u8], auth: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    if plaintext.len() > MAX_PLAINTEXT {
        bail!("push payload too large");
    }
    if auth.len() != 16 {
        bail!("auth secret must be 16 bytes");
    }
    let ua = PublicKey::from_sec1_bytes(ua_public).map_err(|_| anyhow!("invalid p256dh"))?;
    let eph = p256::ecdh::EphemeralSecret::random(&mut rand::rngs::OsRng);
    let as_public = eph.public_key().to_encoded_point(false);
    let shared = eph.diffie_hellman(&ua);
    let mut salt = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    let ua_bytes = ua.to_encoded_point(false);
    let (cek, nonce) = derive(
        shared.raw_secret_bytes(),
        auth,
        ua_bytes.as_bytes(),
        as_public.as_bytes(),
        &salt,
    )?;
    let mut record = plaintext.to_vec();
    record.push(2); // last (and only) record, no padding
    let ct = Aes128Gcm::new_from_slice(&cek)
        .map_err(|_| anyhow!("aes"))?
        .encrypt(Nonce::from_slice(&nonce), record.as_slice())
        .map_err(|_| anyhow!("encryption failed"))?;
    let mut out = Vec::with_capacity(86 + ct.len());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    out.push(as_public.as_bytes().len() as u8);
    out.extend_from_slice(as_public.as_bytes());
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts a push message body with the receiving side's keys: what the app does, and the fake
/// push service of the tests.
pub fn decrypt(ua_secret: &SecretKey, auth: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    if body.len() < 21 {
        bail!("truncated header");
    }
    let (salt, rest) = body.split_at(16);
    let idlen = rest[4] as usize;
    let rest = &rest[5..];
    if rest.len() < idlen + 17 {
        bail!("truncated message");
    }
    let (as_public, ct) = rest.split_at(idlen);
    let sender = PublicKey::from_sec1_bytes(as_public).map_err(|_| anyhow!("bad sender key"))?;
    let shared = p256::ecdh::diffie_hellman(ua_secret.to_nonzero_scalar(), sender.as_affine());
    let ua_public = ua_secret.public_key().to_encoded_point(false);
    let (cek, nonce) = derive(
        shared.raw_secret_bytes(),
        auth,
        ua_public.as_bytes(),
        as_public,
        salt,
    )?;
    let mut plain = Aes128Gcm::new_from_slice(&cek)
        .map_err(|_| anyhow!("aes"))?
        .decrypt(Nonce::from_slice(&nonce), ct)
        .map_err(|_| anyhow!("decryption failed"))?;
    while plain.last() == Some(&0) {
        plain.pop();
    }
    if plain.pop() != Some(2) {
        bail!("missing last-record delimiter");
    }
    Ok(plain)
}

// --- Subscriptions -------------------------------------------------------------------------------

pub struct Subscription {
    pub endpoint: String,
    pub user: u64,
    pub token: String,
    pub p256dh: String,
    pub auth: String,
}

pub fn routes() -> axum::Router<Shared> {
    axum::Router::new().route(
        "/users/@me/push",
        get(info).post(register).delete(unregister),
    )
}

/// What the app needs before registering with its distributor, and whether this device is
/// already registered.
async fn info(Ext(s): Ext<Shared>, Me(_): Me, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let token = crate::api::bearer(&headers);
    let endpoints: Vec<String> =
        s.db.run(move |c| {
            let mut st = c.prepare("SELECT endpoint FROM push_subscriptions WHERE token = ?1")?;
            let rows = st.query_map([token], |r| r.get(0))?;
            Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
        })
        .await?;
    Ok(Json(json!({
        "vapid_public_key": s.push.public_key(),
        "endpoints": endpoints,
    })))
}

#[derive(Deserialize)]
struct RegisterBody {
    endpoint: String,
    p256dh: String,
    auth: String,
}

async fn register(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    headers: HeaderMap,
    Json(b): Json<RegisterBody>,
) -> ApiResult<Json<Value>> {
    if !s.push.endpoint_ok(&b.endpoint) {
        return Err(ApiError::field("endpoint", "Invalid push endpoint."));
    }
    if unb64(&b.p256dh)
        .and_then(|k| PublicKey::from_sec1_bytes(&k).ok())
        .is_none()
    {
        return Err(ApiError::field("p256dh", "Invalid key."));
    }
    if unb64(&b.auth).is_none_or(|a| a.len() != 16) {
        return Err(ApiError::field("auth", "Invalid secret."));
    }
    let token = crate::api::bearer(&headers);
    s.db.run(move |c| {
        c.execute(
            "INSERT INTO push_subscriptions (endpoint, user_id, token, p256dh, auth, created_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (endpoint) DO UPDATE SET user_id = excluded.user_id,
               token = excluded.token, p256dh = excluded.p256dh, auth = excluded.auth,
               created_ms = excluded.created_ms",
            params![
                b.endpoint,
                user as i64,
                token,
                b.p256dh.trim(),
                b.auth.trim(),
                now_ms() as i64
            ],
        )?;
        c.execute(
            "DELETE FROM push_subscriptions WHERE user_id = ?1 AND endpoint NOT IN (
               SELECT endpoint FROM push_subscriptions WHERE user_id = ?1
               ORDER BY created_ms DESC LIMIT ?2)",
            params![user as i64, PER_USER],
        )?;
        Ok(())
    })
    .await?;
    Ok(Json(json!({ "vapid_public_key": s.push.public_key() })))
}

/// Forgets this device's endpoint (`{"endpoint": ...}`), or all of this token's without a body.
async fn unregister(
    Ext(s): Ext<Shared>,
    Me(_): Me,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<StatusCode> {
    let token = crate::api::bearer(&headers);
    let endpoint = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v["endpoint"].as_str().map(str::to_owned));
    s.db.run(move |c| {
        match endpoint {
            Some(e) => c.execute(
                "DELETE FROM push_subscriptions WHERE token = ?1 AND endpoint = ?2",
                params![token, e],
            )?,
            None => c.execute("DELETE FROM push_subscriptions WHERE token = ?1", [token])?,
        };
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn subscriptions(c: &Connection, user: u64) -> Result<Vec<Subscription>> {
    let mut st = c.prepare_cached(
        "SELECT endpoint, token, p256dh, auth FROM push_subscriptions WHERE user_id = ?1",
    )?;
    let rows = st.query_map([user as i64], |r| {
        Ok(Subscription {
            endpoint: r.get(0)?,
            user,
            token: r.get(1)?,
            p256dh: r.get(2)?,
            auth: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// --- New messages --------------------------------------------------------------------------------

/// A message just sent, as needed to notify people.
pub struct NewMessage {
    pub id: u64,
    pub channel: u64,
    pub guild: Option<u64>,
    pub author: u64,
    pub content: String,
    pub attachments: usize,
    pub reference: Option<u64>,
    /// Who can see the channel.
    pub audience: Vec<u64>,
}

/// Notifies the people concerned by `m` in the background.
pub fn message_created(s: &Shared, m: NewMessage) {
    if m.audience.iter().all(|u| *u == m.author) {
        return;
    }
    let s = s.clone();
    tokio::spawn(async move {
        if let Err(e) = notify(&s, m).await {
            tracing::warn!("push notifications: {e:#}");
        }
    });
}

fn display_name(c: &Connection, user: u64) -> Result<String> {
    Ok(store::user(c, user)?
        .map(|u| {
            u.global_name
                .filter(|n| !n.is_empty())
                .unwrap_or(u.username)
        })
        .unwrap_or_default())
}

/// Mentions, channels and custom emojis of the raw text made readable, cut to a short excerpt.
fn excerpt(c: &Connection, content: &str) -> Result<String> {
    let mut out = String::new();
    let mut rest = content;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(j) = tail.find('>').filter(|j| *j <= 80) else {
            out.push('<');
            rest = &tail[1..];
            continue;
        };
        let inner = &tail[1..j];
        let id = |p: &str| inner.strip_prefix(p).and_then(|v| v.parse::<u64>().ok());
        if let Some(u) = id("@!").or_else(|| id("@")) {
            out.push('@');
            out.push_str(&display_name(c, u)?);
        } else if let Some(ch) = id("#") {
            let name = store::channel(c, ch)?
                .and_then(|ch| ch.name)
                .unwrap_or_default();
            out.push('#');
            out.push_str(&name);
        } else if id("@&").is_some() {
            out.push_str("@role");
        } else if let Some(name) = inner
            .strip_prefix("a:")
            .or_else(|| inner.strip_prefix(':'))
            .and_then(|e| e.split(':').next())
        {
            out.push(':');
            out.push_str(name);
            out.push(':');
        } else {
            out.push_str(&tail[..=j]);
        }
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(if flat.chars().count() > EXCERPT_CHARS {
        let cut: String = flat.chars().take(EXCERPT_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    } else {
        flat
    })
}

/// Subscriptions to notify, with the payload for each.
fn targets(s: &Shared, c: &Connection, m: &NewMessage) -> Result<Vec<(Subscription, Value)>> {
    let mut picked: Vec<(u64, Vec<Subscription>)> = Vec::new();
    for &u in m.audience.iter().filter(|u| **u != m.author) {
        let subs: Vec<Subscription> = subscriptions(c, u)?
            .into_iter()
            .filter(|sub| !s.hub.device_active(u, &sub.token))
            .collect();
        if !subs.is_empty() {
            picked.push((u, subs));
        }
    }
    if picked.is_empty() {
        return Ok(Vec::new());
    }
    let Some(ch) = store::channel(c, m.channel)? else {
        return Ok(Vec::new());
    };
    let replied_to: Option<u64> = match m.reference {
        Some(r) => c
            .query_row(
                "SELECT author_id FROM messages WHERE id = ?1",
                [r as i64],
                |r| r.get::<_, i64>(0),
            )
            .ok()
            .map(|a| a as u64),
        None => None,
    };
    let everyone = m.content.contains("@everyone") || m.content.contains("@here");
    let author = display_name(c, m.author)?;
    let guild = match m.guild {
        Some(g) => store::guild(c, g)?.map(|g| g.name),
        None => None,
    };
    let body = excerpt(c, &m.content)?;
    let base = s.cfg.public_url.trim_end_matches('/');
    let url = format!(
        "{base}/channels/{}/{}",
        m.guild.map_or("@me".to_owned(), |g| g.to_string()),
        m.channel
    );
    let mut out = Vec::new();
    for (u, subs) in picked {
        let mentioned = replied_to == Some(u)
            || m.content.contains(&format!("<@{u}>"))
            || m.content.contains(&format!("<@!{u}>"));
        if !crate::settings::push_wanted(
            c,
            u,
            m.guild,
            m.channel,
            ch.parent_id,
            mentioned,
            everyone,
        )? {
            continue;
        }
        if store::relationship(c, u, m.author)?.is_some_and(|(k, _)| k == store::BLOCKED) {
            continue;
        }
        let payload = json!({
            "type": "message",
            "message_id": m.id.to_string(),
            "channel_id": m.channel.to_string(),
            "guild_id": m.guild.map(|g| g.to_string()),
            "author_id": m.author.to_string(),
            "author": author,
            "channel": ch.name.clone().unwrap_or_default(),
            "guild": guild,
            "body": body,
            "attachments": m.attachments,
            "mentioned": mentioned,
            "url": url,
        });
        out.extend(subs.into_iter().map(|sub| (sub, payload.clone())));
    }
    Ok(out)
}

async fn notify(s: &Shared, m: NewMessage) -> Result<()> {
    let st = s.clone();
    let targets = s.db.run(move |c| targets(&st, c, &m)).await?;
    if targets.is_empty() {
        return Ok(());
    }
    let mut tasks = tokio::task::JoinSet::new();
    for (sub, payload) in targets {
        let s = s.clone();
        tasks.spawn(async move {
            let subject = s.cfg.public_url.clone();
            let r = s
                .push
                .deliver(&sub, &subject, payload.to_string().as_bytes())
                .await;
            (sub, r)
        });
    }
    let mut gone = Vec::new();
    while let Some(done) = tasks.join_next().await {
        let Ok((sub, r)) = done else { continue };
        match r {
            Ok(true) => {}
            Ok(false) => gone.push(sub.endpoint),
            Err(e) => tracing::debug!(user = sub.user, "push failed: {e:#}"),
        }
    }
    if !gone.is_empty() {
        tracing::info!(count = gone.len(), "dropping expired push endpoints");
        s.db.run(move |c| {
            for e in &gone {
                c.execute("DELETE FROM push_subscriptions WHERE endpoint = ?1", [e])?;
            }
            Ok(())
        })
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    fn d(s: &str) -> Vec<u8> {
        unb64(s).unwrap()
    }

    /// The worked example of RFC 8291 section 5.
    #[test]
    fn decrypts_the_rfc_8291_example() {
        let ua = SecretKey::from_slice(&d("q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94")).unwrap();
        let auth = d("BTBZMqHH6r4Tts7J_aSIgg");
        let body = d(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
        );
        assert_eq!(
            decrypt(&ua, &auth, &body).unwrap(),
            b"When I grow up, I want to be a watermelon"
        );
    }

    #[test]
    fn encrypt_round_trips() {
        let ua = SecretKey::random(&mut rand::rngs::OsRng);
        let public = ua.public_key().to_encoded_point(false);
        let auth = [7u8; 16];
        let msg = br#"{"body":"salut"}"#;
        let body = encrypt(public.as_bytes(), &auth, msg).unwrap();
        assert_eq!(&body[16..20], &RECORD_SIZE.to_be_bytes());
        assert_eq!(decrypt(&ua, &auth, &body).unwrap(), msg);
        assert!(
            decrypt(&ua, &[8u8; 16], &body).is_err(),
            "wrong auth secret"
        );
        assert!(encrypt(public.as_bytes(), &auth, &[b'a'; MAX_PLAINTEXT + 1]).is_err());
    }

    #[test]
    fn vapid_header_verifies() {
        let p = Push::generate(false);
        let h = p
            .vapid_header(
                "https://ntfy.example.org/upAbC?up=1",
                "https://fenix.example.org",
            )
            .unwrap();
        let (t, k) = h
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        assert_eq!(k, p.public_key());
        assert_eq!(d(k).len(), 65);
        let (input, sig) = t.rsplit_once('.').unwrap();
        let claims: Value = serde_json::from_slice(&d(input.split_once('.').unwrap().1)).unwrap();
        assert_eq!(claims["aud"], "https://ntfy.example.org");
        let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&d(k)).unwrap();
        let sig = p256::ecdsa::Signature::from_slice(&d(sig)).unwrap();
        key.verify(input.as_bytes(), &sig).unwrap();
    }

    #[test]
    fn endpoints_must_be_public() {
        let p = Push::generate(false);
        assert!(!p.endpoint_ok("https://127.0.0.1/up"));
        assert!(!p.endpoint_ok("https://10.0.0.5/up"));
        assert!(!p.endpoint_ok("https://[::1]/up"));
        assert!(!p.endpoint_ok("https://[::ffff:192.168.1.1]/up"));
        assert!(!p.endpoint_ok("https://localhost/up"));
        assert!(p.endpoint_ok("https://1.1.1.1/up"));
        assert!(is_public("95.170.26.32".parse().unwrap()));
        assert!(!is_public("100.64.1.1".parse().unwrap()));
        assert!(!is_public("fd00::1".parse().unwrap()));
    }

    #[test]
    fn endpoints_must_be_https() {
        let p = Push::generate(false);
        assert!(p.endpoint_ok("https://ntfy.sh/upXYZ?up=1"));
        assert!(!p.endpoint_ok("http://ntfy.sh/upXYZ"));
        assert!(!p.endpoint_ok("file:///etc/passwd"));
        assert!(Push::generate(true).endpoint_ok("http://127.0.0.1:9/up"));
    }

    #[test]
    fn excerpts_are_readable() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::db::tests_schema(&mut c);
        c.execute_batch(
            "INSERT INTO users (id, username, global_name, password_hash, created_ms) VALUES (1, 'clem', 'Clem', '', 0);",
        )
        .unwrap();
        assert_eq!(
            excerpt(&c, "salut <@1>  <:ok:5> <a:wave:6> <@&3> a<b").unwrap(),
            "salut @Clem :ok: :wave: @role a<b"
        );
        let long = "x".repeat(400);
        assert_eq!(excerpt(&c, &long).unwrap().chars().count(), EXCERPT_CHARS);
    }
}
