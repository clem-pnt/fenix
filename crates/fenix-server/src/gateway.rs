//! Gateway websocket: HELLO, IDENTIFY → READY or RESUME → replay + RESUMED, heartbeats (op 40
//! and op 1) and live dispatches.
//! Frames are plain JSON text; the client accepts that whatever `compress` it asks for.

use std::time::Duration;

use axum::extract::State as Ext;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::hub::{self, Status};
use crate::{Shared, presence, store, views};

pub const HEARTBEAT_MS: u64 = 41_250;

pub async fn upgrade(Ext(s): Ext<Shared>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| session(s, socket))
}

async fn send(ws: &mut WebSocket, v: Value) -> bool {
    send_raw(ws, v.to_string()).await
}

async fn send_raw(ws: &mut WebSocket, text: String) -> bool {
    ws.send(Message::Text(text.into())).await.is_ok()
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

/// How the connection started: a fresh session or a resumed one.
enum Start {
    Identify(u64, Status, String),
    /// User, public session id, the resumed session and the user's status before the RESUME.
    Resume(u64, String, hub::Resumed, &'static str),
}

async fn session(s: Shared, mut ws: WebSocket) {
    if !send(
        &mut ws,
        json!({ "op": 10, "d": { "heartbeat_interval": HEARTBEAT_MS } }),
    )
    .await
    {
        return;
    }
    // Wait for IDENTIFY or RESUME. A refused RESUME gets INVALID_SESSION (not resumable) and the
    // client may IDENTIFY on the same connection.
    let start = loop {
        let msg = match tokio::time::timeout(Duration::from_secs(60), ws.recv()).await {
            Ok(Some(Ok(m))) => m,
            _ => return,
        };
        let Message::Text(text) = msg else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        match v["op"].as_u64() {
            Some(2) => {
                let token = v["d"]["token"].as_str().unwrap_or_default().to_owned();
                let asked = v["d"]["presence"]["status"]
                    .as_str()
                    .unwrap_or("unknown")
                    .to_owned();
                let found = s.db.run(move |c| store::user_for_token(c, &token)).await;
                match found {
                    Ok(Some(u)) => {
                        break Start::Identify(
                            u,
                            crate::settings::identify_status(&s, u, &asked).await,
                            v["d"]["token"].as_str().unwrap_or_default().to_owned(),
                        );
                    }
                    _ => {
                        close(&mut ws, 4004, "Authentication failed.").await;
                        return;
                    }
                }
            }
            Some(6) => {
                let token = v["d"]["token"].as_str().unwrap_or_default().to_owned();
                let key = v["d"]["session_id"].as_str().unwrap_or_default().to_owned();
                let seq = v["d"]["seq"].as_u64().unwrap_or(0);
                let found = {
                    let token = token.clone();
                    s.db.run(move |c| store::user_for_token(c, &token)).await
                };
                let resumed = match found {
                    Ok(Some(u)) => {
                        let before = s.hub.status(u);
                        s.hub.resume(&key, u, &token, seq).map(|r| (u, r, before))
                    }
                    _ => None,
                };
                match resumed {
                    Some((u, r, before)) => break Start::Resume(u, key, r, before),
                    None => {
                        tracing::info!(session = key, seq, "RESUME refused");
                        if !send(&mut ws, json!({ "op": 9, "d": false })).await {
                            return;
                        }
                    }
                }
            }
            Some(1) | Some(40) => {
                let _ = send(&mut ws, json!({ "op": 11 })).await;
            }
            _ => {}
        }
    };
    let (user, sid, conn, session_id, mut rx) = match start {
        Start::Identify(user, status, token) => {
            match identify(&s, &mut ws, user, &token, status).await {
                Some((sid, conn, key, rx)) => (user, sid, conn, key, rx),
                None => return,
            }
        }
        Start::Resume(user, key, r, before) => {
            for ev in &r.replay {
                if !send_raw(&mut ws, ev.frame()).await {
                    end(&s, r.sid, r.conn, user).await;
                    return;
                }
            }
            presence::announce(&s, user, before).await;
            tracing::info!(
                user,
                sid = r.sid,
                replayed = r.replay.len() - 1,
                "gateway session resumed"
            );
            (user, r.sid, r.conn, key, r.rx)
        }
    };
    loop {
        tokio::select! {
            out = rx.recv() => {
                // None: a RESUME took this session over on another connection.
                let Some(ev) = out else { break };
                if !send_raw(&mut ws, ev.frame()).await {
                    break;
                }
            }
            msg = tokio::time::timeout(Duration::from_millis(HEARTBEAT_MS * 2), ws.recv()) => {
                let Ok(Some(Ok(msg))) = msg else { break };
                match msg {
                    Message::Text(text) => {
                        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                        match v["op"].as_u64() {
                            Some(1) | Some(40) => {
                                if !send(&mut ws, json!({ "op": 11 })).await {
                                    break;
                                }
                            }
                            Some(4) => {
                                crate::voice::state_update(&s, sid, user, &session_id, &v["d"]).await;
                            }
                            Some(3) => {
                                if let Some(afk) = v["d"]["afk"].as_bool() {
                                    s.hub.set_afk(sid, afk);
                                }
                                // `{"afk": true}` alone: the mobile app going to the background.
                                if let Some(st) = v["d"]["status"].as_str() {
                                    let before = s.hub.status(user);
                                    s.hub.set_status(sid, Status::parse(st));
                                    presence::announce(&s, user, before).await;
                                }
                            }
                            _ => {}
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
    }
    end(&s, sid, conn, user).await;
    tracing::info!(user, sid, "gateway connection closed");
}

/// New session: READY (s = 1), READY_SUPPLEMENTAL (s = 2), presence. Returns the session id,
/// connection id, public session id and the dispatch receiver.
async fn identify(
    s: &Shared,
    ws: &mut WebSocket,
    user: u64,
    token: &str,
    status: Status,
) -> Option<(u64, u64, String, UnboundedReceiver<hub::Dispatch>)> {
    let before = s.hub.status(user);
    // Unguessable, although RESUME also checks that the token belongs to the session's user.
    let session_id: String = format!("{:016x}{}", s.ids.next(), crate::auth::new_token())
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(32)
        .collect();
    let (sid, conn, rx) = s.hub.join(user, session_id.clone(), token, status);
    let instance = s.ctx();
    let gw = crate::http::gateway_url(&s.cfg.public_url);
    let sess = session_id.clone();
    let online = s.hub.statuses();
    let ready =
        s.db.run(move |c| views::ready(c, &instance, user, &sess, &gw, &online))
            .await
            .map(|mut r| {
                s.voice.patch_guilds(&mut r["guilds"]);
                r
            });
    let ready = match ready {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("READY for {user}: {e:#}");
            crate::voice::gateway_closed(s, sid, user).await;
            s.hub.leave(sid);
            close(ws, 4000, "Unknown error.").await;
            return None;
        }
    };
    if !send(ws, json!({ "op": 0, "t": "READY", "s": 1, "d": ready })).await {
        end(s, sid, conn, user).await;
        return None;
    }
    let online = s.hub.statuses();
    if let Ok(mut sup) =
        s.db.run(move |c| views::ready_supplemental(c, user, &online))
            .await
    {
        s.voice.patch_guilds(&mut sup["guilds"]);
        let _ = send(
            ws,
            json!({ "op": 0, "t": "READY_SUPPLEMENTAL", "s": 2, "d": sup }),
        )
        .await;
    }
    presence::announce(s, user, before).await;
    tracing::info!(user, sid, "gateway session ready");
    Some((sid, conn, session_id, rx))
}

/// The connection closed: the session stays resumable for a while but its user may now appear
/// offline. Nothing to do if a RESUME already moved the session to another connection.
async fn end(s: &Shared, sid: u64, conn: u64, user: u64) {
    let before = s.hub.status(user);
    if !s.hub.detach(sid, conn) {
        return;
    }
    crate::voice::gateway_closed(s, sid, user).await;
    presence::announce(s, user, before).await;
}
