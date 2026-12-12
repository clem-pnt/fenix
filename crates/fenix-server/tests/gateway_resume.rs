//! Gateway RESUME (op 6): a client whose connection dropped gets the dispatches it missed, in
//! order, then RESUMED; too late, with a wrong token or an unknown session it gets
//! INVALID_SESSION and can IDENTIFY again.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Server {
    base: String,
    state: fenix_server::Shared,
    http: reqwest::Client,
}

async fn start() -> Server {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    let router = fenix_server::http::router(state.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server {
        base,
        state,
        http: reqwest::Client::new(),
    }
}

impl Server {
    async fn post(&self, token: &str, path: &str, body: Value) -> Value {
        let r = self
            .http
            .post(format!("{}/api/v9{path}", self.base))
            .header("authorization", token)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert!(r.status().is_success(), "POST {path}: {}", r.status());
        r.json().await.unwrap()
    }

    async fn register(&self, username: &str) -> String {
        let v = self
            .post(
                "",
                "/auth/register",
                json!({ "username": username, "password": "motdepasse" }),
            )
            .await;
        v["token"].as_str().unwrap().to_owned()
    }

    /// A guild with a text channel; returns the channel id.
    async fn channel(&self, token: &str) -> String {
        let g = self
            .post(
                token,
                "/guilds",
                json!({ "name": "Aragonite", "icon": null, "channels": [], "system_channel_id": null }),
            )
            .await;
        let gid = g["id"].as_str().unwrap();
        let c = self
            .post(
                token,
                &format!("/guilds/{gid}/channels"),
                json!({ "name": "general", "type": 0 }),
            )
            .await;
        c["id"].as_str().unwrap().to_owned()
    }

    async fn say(&self, token: &str, channel: &str, content: &str) {
        self.post(
            token,
            &format!("/channels/{channel}/messages"),
            json!({ "content": content }),
        )
        .await;
    }

    /// Connects and reads HELLO.
    async fn connect(&self) -> Ws {
        let url = format!(
            "{}/gateway/?v=9&encoding=json",
            self.base.replacen("http", "ws", 1)
        );
        let (mut ws, _) = connect_async(url).await.unwrap();
        let hello = recv(&mut ws).await;
        assert_eq!(hello["op"], 10);
        ws
    }
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

async fn recv(ws: &mut Ws) -> Value {
    loop {
        let m = timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("gateway frame timeout")
            .expect("gateway closed")
            .unwrap();
        if let Message::Text(t) = m {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

/// Next dispatch named `t`, skipping the others (presence and so on).
async fn dispatch(ws: &mut Ws, t: &str) -> Value {
    loop {
        let v = recv(ws).await;
        if v["op"] == 0 && v["t"] == t {
            return v;
        }
    }
}

/// IDENTIFY, then READY and READY_SUPPLEMENTAL. Returns the session id and last sequence number.
async fn identify(ws: &mut Ws, token: &str) -> (String, u64) {
    send(
        ws,
        json!({ "op": 2, "d": { "token": token, "properties": {} } }),
    )
    .await;
    let ready = dispatch(ws, "READY").await;
    assert_eq!(ready["s"], 1);
    let sup = dispatch(ws, "READY_SUPPLEMENTAL").await;
    assert_eq!(sup["s"], 2);
    (ready["d"]["session_id"].as_str().unwrap().to_owned(), 2)
}

fn resume(token: &str, session: &str, seq: u64) -> Value {
    json!({ "op": 6, "d": { "token": token, "session_id": session, "seq": seq } })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_replays_what_was_missed_then_goes_live() {
    let srv = start().await;
    let token = srv.register("clem").await;
    let channel = srv.channel(&token).await;

    let mut ws = srv.connect().await;
    let (session, _) = identify(&mut ws, &token).await;
    srv.say(&token, &channel, "un").await;
    let un = dispatch(&mut ws, "MESSAGE_CREATE").await;
    assert_eq!(un["d"]["content"], "un");
    let seq = un["s"].as_u64().unwrap();

    // Connection lost; the conversation goes on without us.
    drop(ws);
    tokio::time::sleep(Duration::from_millis(100)).await;
    srv.say(&token, &channel, "deux").await;
    srv.say(&token, &channel, "trois").await;

    let mut ws = srv.connect().await;
    send(&mut ws, resume(&token, &session, seq)).await;
    let mut missed = Vec::new();
    let mut last = seq;
    let resumed = loop {
        let v = recv(&mut ws).await;
        assert_eq!(v["op"], 0, "no INVALID_SESSION: {v}");
        let s = v["s"].as_u64().unwrap();
        assert!(s > last, "sequence numbers keep increasing");
        last = s;
        match v["t"].as_str().unwrap() {
            "RESUMED" => break v,
            "MESSAGE_CREATE" => missed.push(v["d"]["content"].as_str().unwrap().to_owned()),
            _ => {}
        }
    };
    assert_eq!(missed, ["deux", "trois"]);
    assert!(resumed["d"].is_null());

    // Live again, numbering continues.
    srv.say(&token, &channel, "quatre").await;
    let quatre = dispatch(&mut ws, "MESSAGE_CREATE").await;
    assert_eq!(quatre["d"]["content"], "quatre");
    assert!(quatre["s"].as_u64().unwrap() > resumed["s"].as_u64().unwrap());

    // Heartbeats still answered.
    send(&mut ws, json!({ "op": 1, "d": quatre["s"] })).await;
    loop {
        if recv(&mut ws).await["op"] == 11 {
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_takes_over_a_connection_that_still_looks_alive() {
    let srv = start().await;
    let token = srv.register("clem").await;
    let channel = srv.channel(&token).await;

    let mut old = srv.connect().await;
    let (session, seq) = identify(&mut old, &token).await;

    // A zombie connection: the server has not noticed it is gone.
    let mut ws = srv.connect().await;
    send(&mut ws, resume(&token, &session, seq)).await;
    dispatch(&mut ws, "RESUMED").await;
    srv.say(&token, &channel, "ici").await;
    assert_eq!(
        dispatch(&mut ws, "MESSAGE_CREATE").await["d"]["content"],
        "ici"
    );

    // The old connection is dropped by the server.
    let ended = timeout(Duration::from_secs(10), async {
        loop {
            match old.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "old connection closed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_is_refused_with_a_wrong_token_or_session_and_identify_still_works() {
    let srv = start().await;
    let token = srv.register("clem").await;
    let intruder = srv.register("alice").await;

    let mut ws = srv.connect().await;
    let (session, seq) = identify(&mut ws, &token).await;
    drop(ws);
    tokio::time::sleep(Duration::from_millis(100)).await;

    let mut ws = srv.connect().await;
    // Someone else's session.
    send(&mut ws, resume(&intruder, &session, seq)).await;
    assert_eq!(recv(&mut ws).await, json!({ "op": 9, "d": false }));
    // Unknown session.
    send(&mut ws, resume(&token, "nope", seq)).await;
    assert_eq!(recv(&mut ws).await, json!({ "op": 9, "d": false }));
    // A sequence number the session never reached.
    send(&mut ws, resume(&token, &session, seq + 100)).await;
    assert_eq!(recv(&mut ws).await, json!({ "op": 9, "d": false }));
    // Falling back to IDENTIFY on the same connection.
    let (fresh, _) = identify(&mut ws, &token).await;
    assert_ne!(fresh, session);

    // The genuine owner can still resume the old session.
    let mut ws2 = srv.connect().await;
    send(&mut ws2, resume(&token, &session, seq)).await;
    dispatch(&mut ws2, "RESUMED").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_too_late_is_an_invalid_session() {
    let srv = start().await;
    srv.state.hub.set_resume_window(Duration::from_millis(300));
    let token = srv.register("clem").await;
    let channel = srv.channel(&token).await;

    let mut ws = srv.connect().await;
    let (session, seq) = identify(&mut ws, &token).await;
    drop(ws);
    tokio::time::sleep(Duration::from_millis(100)).await;
    srv.say(&token, &channel, "pendant").await;
    tokio::time::sleep(Duration::from_millis(600)).await;

    let mut ws = srv.connect().await;
    send(&mut ws, resume(&token, &session, seq)).await;
    assert_eq!(recv(&mut ws).await, json!({ "op": 9, "d": false }));
    let (_, _) = identify(&mut ws, &token).await;
}
