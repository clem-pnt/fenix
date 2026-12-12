//! Gateway websocket: HELLO, IDENTIFY → READY, heartbeats (op 40 and op 1) and live dispatches.
//! Frames are plain JSON text; the client accepts that whatever `compress` it asks for.

use std::time::Duration;

use axum::extract::State as Ext;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use serde_json::{Value, json};

use crate::hub::Status;
use crate::{Shared, presence, store, views};

pub const HEARTBEAT_MS: u64 = 41_250;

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

async fn session(s: Shared, mut ws: WebSocket) {
    if !send(
        &mut ws,
        json!({ "op": 10, "d": { "heartbeat_interval": HEARTBEAT_MS } }),
    )
    .await
    {
        return;
    }
    let mut seq: u64 = 0;
    // Wait for IDENTIFY (or RESUME, which we cannot honour across restarts: ask for IDENTIFY).
    let (user, status) = loop {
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
                let asked = v["d"]["presence"]["status"].as_str().unwrap_or("unknown").to_owned();
                let found = s.db.run(move |c| store::user_for_token(c, &token)).await;
                match found {
                    Ok(Some(u)) => {
                        break (u, crate::settings::identify_status(&s, u, &asked).await);
                    }
                    _ => {
                        close(&mut ws, 4004, "Authentication failed.").await;
                        return;
                    }
                }
            }
            Some(6) => {
                let _ = send(&mut ws, json!({ "op": 9, "d": false })).await;
            }
            Some(1) | Some(40) => {
                let _ = send(&mut ws, json!({ "op": 11 })).await;
            }
            _ => {}
        }
    };
    let before = s.hub.status(user);
    let (sid, mut rx) = s.hub.join(user, status);
    let session_id = format!("{:016x}{sid:08x}", s.ids.next());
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
            end(&s, sid, user).await;
            close(&mut ws, 4000, "Unknown error.").await;
            return;
        }
    };
    seq += 1;
    if !send(
        &mut ws,
        json!({ "op": 0, "t": "READY", "s": seq, "d": ready }),
    )
    .await
    {
        end(&s, sid, user).await;
        return;
    }
    let online = s.hub.statuses();
    if let Ok(mut sup) =
        s.db.run(move |c| views::ready_supplemental(c, user, &online))
            .await
    {
        s.voice.patch_guilds(&mut sup["guilds"]);
        seq += 1;
        let _ = send(
            &mut ws,
            json!({ "op": 0, "t": "READY_SUPPLEMENTAL", "s": seq, "d": sup }),
        )
        .await;
    }
    presence::announce(&s, user, before).await;
    tracing::info!(user, sid, "gateway session ready");
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some((t, d)) = out else { break };
                seq += 1;
                if !send(&mut ws, json!({ "op": 0, "t": t, "s": seq, "d": d })).await {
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
                                let before = s.hub.status(user);
                                s.hub.set_status(sid, Status::parse(v["d"]["status"].as_str().unwrap_or("online")));
                                presence::announce(&s, user, before).await;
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
    end(&s, sid, user).await;
    tracing::info!(user, sid, "gateway session closed");
}

async fn end(s: &Shared, sid: u64, user: u64) {
    crate::voice::gateway_closed(s, sid, user).await;
    let before = s.hub.status(user);
    s.hub.leave(sid);
    presence::announce(s, user, before).await;
}
