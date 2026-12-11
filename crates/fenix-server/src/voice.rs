//! Voice: who is in which voice channel (main gateway op 4), the voice gateway on `/voice` (v8,
//! no DAVE) and a UDP relay. Every participant gets their own key: the relay decrypts each RTP
//! packet with the sender's key and re-encrypts it for every listener in the room, keeping the
//! sender's SSRC so clients can map it to a user through op 5.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket as StdUdp};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::extract::State as Ext;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use phoenix_voice::crypto::{EncryptionMode, TransportCipher};
use rand::RngCore;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::{Shared, store};

const HEARTBEAT_MS: u64 = 13_750;
const DISCOVERY_LEN: usize = 74;
const MODES: [&str; 2] = ["aead_aes256_gcm_rtpsize", "aead_xchacha20_poly1305_rtpsize"];

/// A user's place in voice, as the main gateway reports it.
#[derive(Clone)]
pub struct VoiceState {
    pub user: u64,
    pub guild: Option<u64>,
    pub channel: u64,
    pub session_id: String,
    /// Main gateway session that joined; the state goes when it disconnects.
    pub gw_sid: u64,
    pub self_mute: bool,
    pub self_deaf: bool,
}

impl VoiceState {
    pub fn json(&self) -> Value {
        json!({
            "user_id": self.user.to_string(),
            "guild_id": self.guild.map(|g| g.to_string()),
            "channel_id": self.channel.to_string(),
            "session_id": self.session_id,
            "deaf": false,
            "mute": false,
            "self_mute": self.self_mute,
            "self_deaf": self.self_deaf,
            "self_video": false,
            "self_stream": false,
            "suppress": false,
            "request_to_speak_timestamp": null,
        })
    }
}

enum Out {
    Json(Value),
    Close,
}

struct Peer {
    user: u64,
    room: u64,
    tx: UnboundedSender<Out>,
    cipher: Option<TransportCipher>,
    addr: Option<SocketAddr>,
}

struct Ticket {
    user: u64,
    room: u64,
    server_id: u64,
}

#[derive(Default)]
struct Inner {
    states: HashMap<u64, VoiceState>,
    tickets: HashMap<String, Ticket>,
    peers: HashMap<u32, Peer>,
    next_ssrc: u32,
}

pub struct Voice {
    inner: Mutex<Inner>,
    socket: Mutex<Option<StdUdp>>,
    udp: OnceLock<Arc<tokio::net::UdpSocket>>,
    /// Host and port clients send UDP to.
    host: String,
    port: u16,
}

impl Voice {
    /// Binds the UDP socket now (so a busy port fails at startup); the relay starts with
    /// [`spawn`].
    pub fn bind(addr: SocketAddr, host: String) -> anyhow::Result<Self> {
        let socket =
            StdUdp::bind(addr).map_err(|e| anyhow::anyhow!("binding voice UDP on {addr}: {e}"))?;
        socket.set_nonblocking(true)?;
        let port = socket.local_addr()?.port();
        Ok(Self {
            inner: Mutex::new(Inner {
                next_ssrc: 1,
                ..Default::default()
            }),
            socket: Mutex::new(Some(socket)),
            udp: OnceLock::new(),
            host,
            port,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("voice lock")
    }

    pub fn states_in_guild(&self, guild: u64) -> Vec<Value> {
        self.lock()
            .states
            .values()
            .filter(|v| v.guild == Some(guild))
            .map(VoiceState::json)
            .collect()
    }

    pub fn state_of(&self, user: u64) -> Option<VoiceState> {
        self.lock().states.get(&user).cloned()
    }

    /// Fills `voice_states` of every guild in READY and READY_SUPPLEMENTAL.
    pub fn patch_guilds(&self, guilds: &mut Value) {
        let Some(list) = guilds.as_array_mut() else {
            return;
        };
        for g in list {
            let Some(id) = g["id"].as_str().and_then(|s| s.parse().ok()) else {
                continue;
            };
            g["voice_states"] = Value::Array(self.states_in_guild(id));
        }
    }

    fn kick_user(inner: &mut Inner, user: u64) {
        inner.tickets.retain(|_, t| t.user != user);
        for p in inner.peers.values().filter(|p| p.user == user) {
            drop(p.tx.send(Out::Close));
        }
    }
}

/// Start the UDP relay (idempotent).
pub fn spawn(s: &Shared) {
    let Some(std) = s.voice.socket.lock().expect("voice socket").take() else {
        return;
    };
    let udp = match tokio::net::UdpSocket::from_std(std) {
        Ok(u) => Arc::new(u),
        Err(e) => {
            tracing::error!("voice UDP: {e}");
            return;
        }
    };
    drop(s.voice.udp.set(udp.clone()));
    let s = s.clone();
    tokio::spawn(async move { relay(s, udp).await });
}

/// Who should hear about voice changes in `channel`: guild members, or DM recipients.
fn audience(
    c: &rusqlite::Connection,
    guild: Option<u64>,
    channel: u64,
) -> anyhow::Result<Vec<u64>> {
    match guild {
        Some(g) => store::member_ids(c, g),
        None => store::recipients(c, channel),
    }
}

async fn broadcast(s: &Shared, state: Value, guild: Option<u64>, channel: u64) {
    if let Ok(users) = s.db.run(move |c| audience(c, guild, channel)).await {
        s.hub.send_to(&users, "VOICE_STATE_UPDATE", &state);
    }
}

/// Main gateway op 4 from session `gw_sid` of `user`.
pub async fn state_update(s: &Shared, gw_sid: u64, user: u64, session_id: &str, d: &Value) {
    let target: Option<u64> = d["channel_id"].as_str().and_then(|v| v.parse().ok());
    let self_mute = d["self_mute"].as_bool().unwrap_or(false);
    let self_deaf = d["self_deaf"].as_bool().unwrap_or(false);
    let Some(channel) = target else {
        leave(s, user, None).await;
        return;
    };
    // Same channel: only mute/deafen changed.
    let same = {
        let mut inner = s.voice.lock();
        match inner.states.get_mut(&user) {
            Some(v) if v.channel == channel => {
                v.self_mute = self_mute;
                v.self_deaf = self_deaf;
                v.session_id = session_id.to_owned();
                v.gw_sid = gw_sid;
                Some(v.clone())
            }
            _ => None,
        }
    };
    let allowed =
        s.db.run(move |c| {
            let Some(ch) = store::channel(c, channel)? else {
                return Ok(None);
            };
            let ok = match ch.guild_id {
                Some(g) => matches!(ch.kind, 2 | 13) && store::is_member(c, g, user)?,
                None => store::recipients(c, channel)?.contains(&user),
            };
            Ok(ok.then_some(ch.guild_id))
        })
        .await;
    let Ok(Some(guild)) = allowed else {
        return;
    };
    let state = match same {
        Some(v) => v,
        None => {
            leave(s, user, Some(channel)).await;
            let v = VoiceState {
                user,
                guild,
                channel,
                session_id: session_id.to_owned(),
                gw_sid,
                self_mute,
                self_deaf,
            };
            s.voice.lock().states.insert(user, v.clone());
            v
        }
    };
    broadcast(s, state.json(), guild, channel).await;
    let token = crate::auth::new_token();
    s.voice.lock().tickets.insert(
        token.clone(),
        Ticket {
            user,
            room: channel,
            server_id: guild.unwrap_or(channel),
        },
    );
    let endpoint = format!(
        "{}/voice",
        crate::http::gateway_url(&s.cfg.public_url).trim_end_matches("/gateway")
    );
    s.hub.send_to_session(
        gw_sid,
        "VOICE_SERVER_UPDATE",
        &json!({
            "token": token,
            "guild_id": guild.map(|g| g.to_string()),
            "channel_id": channel.to_string(),
            "endpoint": endpoint,
        }),
    );
}

/// Takes `user` out of voice (unless they are moving to `moving_to`, which re-announces).
pub async fn leave(s: &Shared, user: u64, moving_to: Option<u64>) {
    let old = {
        let mut inner = s.voice.lock();
        let old = inner.states.remove(&user);
        Voice::kick_user(&mut inner, user);
        old
    };
    let Some(old) = old else { return };
    if moving_to == Some(old.channel) {
        return;
    }
    let mut gone = old.json();
    gone["channel_id"] = Value::Null;
    broadcast(s, gone, old.guild, old.channel).await;
}

/// The main gateway session `gw_sid` closed.
pub async fn gateway_closed(s: &Shared, gw_sid: u64, user: u64) {
    let held = s.voice.state_of(user).is_some_and(|v| v.gw_sid == gw_sid);
    if held {
        leave(s, user, None).await;
    }
}

pub async fn upgrade(Ext(s): Ext<Shared>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| session(s, socket))
}

async fn send(ws: &mut WebSocket, v: Value) -> bool {
    ws.send(Message::Text(v.to_string().into())).await.is_ok()
}

async fn close(ws: &mut WebSocket, code: u16, reason: &str) {
    drop(
        ws.send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.to_owned().into(),
        })))
        .await,
    );
}

fn heartbeat_ack(d: &Value) -> Value {
    let t = d.get("t").cloned().unwrap_or_else(|| d.clone());
    json!({ "op": 6, "d": { "t": t } })
}

async fn session(s: Shared, mut ws: WebSocket) {
    if !send(
        &mut ws,
        json!({ "op": 8, "d": { "heartbeat_interval": HEARTBEAT_MS, "v": 8 } }),
    )
    .await
    {
        return;
    }
    // IDENTIFY with the token from VOICE_SERVER_UPDATE.
    let (ticket, ssrc, mut rx) = loop {
        let msg = match tokio::time::timeout(Duration::from_secs(30), ws.recv()).await {
            Ok(Some(Ok(m))) => m,
            _ => return,
        };
        let Message::Text(text) = msg else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        match v["op"].as_u64() {
            Some(0) => {
                let d = &v["d"];
                let token = d["token"].as_str().unwrap_or_default();
                let user: Option<u64> = d["user_id"].as_str().and_then(|u| u.parse().ok());
                let server: Option<u64> = d["server_id"].as_str().and_then(|u| u.parse().ok());
                let joined = {
                    let mut inner = s.voice.lock();
                    let ok = inner
                        .tickets
                        .get(token)
                        .is_some_and(|t| Some(t.user) == user && Some(t.server_id) == server);
                    ok.then(|| {
                        let ticket = inner.tickets.remove(token).expect("checked");
                        // One voice connection per user.
                        for p in inner.peers.values().filter(|p| p.user == ticket.user) {
                            drop(p.tx.send(Out::Close));
                        }
                        let ssrc = inner.next_ssrc;
                        inner.next_ssrc = inner.next_ssrc.wrapping_add(1).max(1);
                        let (tx, rx) = unbounded_channel();
                        inner.peers.insert(
                            ssrc,
                            Peer {
                                user: ticket.user,
                                room: ticket.room,
                                tx,
                                cipher: None,
                                addr: None,
                            },
                        );
                        (ticket, ssrc, rx)
                    })
                };
                match joined {
                    Some(j) => break j,
                    None => {
                        close(&mut ws, 4004, "Authentication failed.").await;
                        return;
                    }
                }
            }
            Some(3) => {
                let _ = send(&mut ws, heartbeat_ack(&v["d"])).await;
            }
            Some(7) => {
                close(&mut ws, 4006, "Session no longer valid.").await;
                return;
            }
            _ => {}
        }
    };
    let user = ticket.user;
    let room = ticket.room;
    let ready = json!({ "op": 2, "d": {
        "ssrc": ssrc,
        "ip": s.voice.host,
        "port": s.voice.port,
        "modes": MODES,
        "streams": [],
        "experiments": [],
    }});
    if !send(&mut ws, ready).await {
        drop_peer(&s, ssrc);
        return;
    }
    // Tell both sides who is here so SSRCs map to users.
    let others: Vec<(u32, u64)> = {
        let inner = s.voice.lock();
        for p in inner
            .peers
            .iter()
            .filter(|(o, p)| p.room == room && **o != ssrc)
            .map(|(_, p)| p)
        {
            drop(p.tx.send(Out::Json(
                json!({ "op": 11, "d": { "user_ids": [user.to_string()] } }),
            )));
            drop(p.tx.send(Out::Json(json!({ "op": 5, "d": {
                "user_id": user.to_string(), "ssrc": ssrc, "speaking": 0,
            }}))));
        }
        inner
            .peers
            .iter()
            .filter(|(o, p)| p.room == room && **o != ssrc)
            .map(|(o, p)| (*o, p.user))
            .collect()
    };
    if !others.is_empty() {
        let ids: Vec<String> = others.iter().map(|(_, u)| u.to_string()).collect();
        let _ = send(&mut ws, json!({ "op": 11, "d": { "user_ids": ids } })).await;
        for (o, u) in &others {
            let _ = send(
                &mut ws,
                json!({ "op": 5, "d": { "user_id": u.to_string(), "ssrc": o, "speaking": 0 } }),
            )
            .await;
        }
    }
    tracing::info!(user, room, ssrc, "voice session ready");
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(Out::Json(v)) => if !send(&mut ws, v).await { break },
                Some(Out::Close) | None => {
                    close(&mut ws, 4014, "Disconnected.").await;
                    break;
                }
            },
            msg = tokio::time::timeout(Duration::from_millis(HEARTBEAT_MS * 3), ws.recv()) => {
                let Ok(Some(Ok(msg))) = msg else { break };
                let Message::Text(text) = msg else {
                    if matches!(msg, Message::Close(_)) { break }
                    continue;
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                match v["op"].as_u64() {
                    Some(3) => if !send(&mut ws, heartbeat_ack(&v["d"])).await { break },
                    Some(1) => {
                        let asked = v["d"]["data"]["mode"].as_str().unwrap_or_default();
                        let mode = EncryptionMode::from_name(asked)
                            .unwrap_or(EncryptionMode::Aes256GcmRtpSize);
                        let mut key = [0u8; 32];
                        rand::rngs::OsRng.fill_bytes(&mut key);
                        let Ok(cipher) = TransportCipher::new(mode, &key) else { break };
                        if let Some(p) = s.voice.lock().peers.get_mut(&ssrc) {
                            p.cipher = Some(cipher);
                        }
                        let desc = json!({ "op": 4, "d": {
                            "mode": mode.name(),
                            "secret_key": key.to_vec(),
                            "audio_codec": "opus",
                            "video_codec": "H264",
                            "media_session_id": format!("{ssrc:08x}"),
                            "dave_protocol_version": 0,
                        }});
                        if !send(&mut ws, desc).await { break }
                    }
                    Some(5) => {
                        let speaking = v["d"]["speaking"].clone();
                        relay_speaking(&s, room, ssrc, user, speaking);
                    }
                    _ => {}
                }
            }
        }
    }
    drop_peer(&s, ssrc);
    tracing::info!(user, room, ssrc, "voice session closed");
}

fn relay_speaking(s: &Shared, room: u64, ssrc: u32, user: u64, speaking: Value) {
    let inner = s.voice.lock();
    for (o, p) in &inner.peers {
        if p.room == room && *o != ssrc {
            drop(p.tx.send(Out::Json(json!({ "op": 5, "d": {
                "user_id": user.to_string(), "ssrc": ssrc, "speaking": speaking,
            }}))));
        }
    }
}

fn drop_peer(s: &Shared, ssrc: u32) {
    let mut inner = s.voice.lock();
    let Some(p) = inner.peers.remove(&ssrc) else {
        return;
    };
    for o in inner.peers.values().filter(|o| o.room == p.room) {
        drop(o.tx.send(Out::Json(
            json!({ "op": 13, "d": { "user_id": p.user.to_string() } }),
        )));
    }
}

fn discovery_response(ssrc: u32, addr: SocketAddr) -> [u8; DISCOVERY_LEN] {
    let mut b = [0u8; DISCOVERY_LEN];
    b[0..2].copy_from_slice(&2u16.to_be_bytes());
    b[2..4].copy_from_slice(&70u16.to_be_bytes());
    b[4..8].copy_from_slice(&ssrc.to_be_bytes());
    let ip = addr.ip().to_string();
    let n = ip.len().min(63);
    b[8..8 + n].copy_from_slice(&ip.as_bytes()[..n]);
    b[72..74].copy_from_slice(&addr.port().to_be_bytes());
    b
}

async fn relay(s: Shared, udp: Arc<tokio::net::UdpSocket>) {
    let mut buf = vec![0u8; 2048];
    loop {
        let (n, from) = match udp.recv_from(&mut buf).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("voice UDP: {e}");
                continue;
            }
        };
        let pkt = &buf[..n];
        if n == DISCOVERY_LEN && pkt[0..2] == [0, 1] {
            let ssrc = u32::from_be_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]);
            let known = match s.voice.lock().peers.get_mut(&ssrc) {
                Some(p) => {
                    p.addr = Some(from);
                    true
                }
                None => false,
            };
            if known {
                drop(udp.send_to(&discovery_response(ssrc, from), from).await);
            }
            continue;
        }
        // RTP only (RTCP has payload types 192..=223 in byte 1 and is not relayed).
        if n < 12 || pkt[0] >> 6 != 2 || (192..=223).contains(&pkt[1]) {
            continue;
        }
        let ssrc = u32::from_be_bytes([pkt[8], pkt[9], pkt[10], pkt[11]]);
        let out: Vec<(SocketAddr, Vec<u8>)> = {
            let mut inner = s.voice.lock();
            let Some(sender) = inner.peers.get_mut(&ssrc) else {
                continue;
            };
            let Some(plain) = sender.cipher.as_ref().and_then(|c| c.decrypt_rtp(pkt).ok()) else {
                continue;
            };
            sender.addr = Some(from);
            let (room, speaker) = (sender.room, sender.user);
            let muted = inner
                .states
                .get(&speaker)
                .is_some_and(|v| v.self_mute || v.self_deaf);
            if muted {
                continue;
            }
            let deaf: Vec<u64> = inner
                .states
                .values()
                .filter(|v| v.self_deaf)
                .map(|v| v.user)
                .collect();
            inner
                .peers
                .iter_mut()
                .filter(|(o, p)| **o != ssrc && p.room == room && !deaf.contains(&p.user))
                .filter_map(|(_, p)| {
                    let addr = p.addr?;
                    let sealed = p.cipher.as_mut()?.encrypt_rtp(&plain).ok()?;
                    Some((addr, sealed))
                })
                .collect()
        };
        for (addr, data) in out {
            drop(udp.send_to(&data, addr).await);
        }
    }
}

/// Host clients should send voice UDP to: `voice_host` if set, else the public URL's host.
pub fn public_host(public_url: &str) -> String {
    let rest = public_url.split_once("://").map_or(public_url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    if let Some(v6) = authority.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6).to_owned();
    }
    authority.split(':').next().unwrap_or(authority).to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn public_host_strips_scheme_port_and_path() {
        assert_eq!(
            super::public_host("https://chat.example.org/"),
            "chat.example.org"
        );
        assert_eq!(super::public_host("http://127.0.0.1:8080"), "127.0.0.1");
        assert_eq!(super::public_host("http://[::1]:80/x"), "::1");
    }
}
