//! Push notifications: a device registers a UnifiedPush endpoint; new messages reach it as Web Push
//! requests (RFC 8291 encrypted, VAPID signed) unless its app is open, per the notification
//! settings; endpoints that are gone are forgotten. A fake push service on localhost decrypts what
//! it receives with the device keys.

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use futures::{SinkExt, StreamExt};
use p256::SecretKey;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct Received {
    path: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

/// Fake push service: `/up/{id}` accepts (201), `/gone/{id}` answers 410.
async fn push_service() -> (String, UnboundedReceiver<Received>) {
    async fn up(
        State(tx): State<UnboundedSender<Received>>,
        Path(id): Path<String>,
        headers: HeaderMap,
        body: Bytes,
    ) -> StatusCode {
        let _ = tx.send(Received {
            path: format!("/up/{id}"),
            headers,
            body: body.to_vec(),
        });
        StatusCode::CREATED
    }
    async fn gone(
        State(tx): State<UnboundedSender<Received>>,
        Path(id): Path<String>,
    ) -> StatusCode {
        let _ = tx.send(Received {
            path: format!("/gone/{id}"),
            headers: HeaderMap::new(),
            body: Vec::new(),
        });
        StatusCode::GONE
    }
    let (tx, rx) = unbounded_channel();
    let router = axum::Router::new()
        .route("/up/{id}", axum::routing::post(up))
        .route("/gone/{id}", axum::routing::post(gone))
        .with_state(tx);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (base, rx)
}

struct Server {
    base: String,
    http: reqwest::Client,
}

async fn start() -> Server {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    let router = fenix_server::http::router(state);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server {
        base,
        http: reqwest::Client::new(),
    }
}

impl Server {
    async fn call(&self, method: reqwest::Method, token: &str, path: &str, body: Value) -> Value {
        let r = self
            .http
            .request(method.clone(), format!("{}/api/v9{path}", self.base))
            .header("authorization", token)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert!(r.status().is_success(), "{method} {path}: {}", r.status());
        r.json().await.unwrap_or(Value::Null)
    }
    async fn post(&self, token: &str, path: &str, body: Value) -> Value {
        self.call(reqwest::Method::POST, token, path, body).await
    }
    async fn get(&self, token: &str, path: &str) -> Value {
        self.call(reqwest::Method::GET, token, path, Value::Null)
            .await
    }

    /// Account; returns (token, user id).
    async fn register(&self, username: &str) -> (String, String) {
        let v = self
            .post(
                "",
                "/auth/register",
                json!({ "username": username, "password": "motdepasse" }),
            )
            .await;
        let token = v["token"].as_str().unwrap().to_owned();
        let me = self.get(&token, "/users/@me").await;
        (token, me["id"].as_str().unwrap().to_owned())
    }

    async fn say(&self, token: &str, channel: &str, content: &str) {
        self.post(
            token,
            &format!("/channels/{channel}/messages"),
            json!({ "content": content }),
        )
        .await;
    }

    async fn connect(&self, token: &str) -> Ws {
        let url = format!(
            "{}/gateway/?v=9&encoding=json",
            self.base.replacen("http", "ws", 1)
        );
        let (mut ws, _) = connect_async(url).await.unwrap();
        send(
            &mut ws,
            json!({ "op": 2, "d": { "token": token, "properties": {} } }),
        )
        .await;
        loop {
            let m = timeout(Duration::from_secs(10), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            if let Message::Text(t) = m
                && serde_json::from_str::<Value>(&t).unwrap()["t"] == "READY"
            {
                return ws;
            }
        }
    }
}

async fn send(ws: &mut Ws, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

struct Device {
    key: SecretKey,
    auth: [u8; 16],
}

impl Device {
    fn new() -> Self {
        Self {
            key: SecretKey::random(&mut rand::rngs::OsRng),
            auth: rand::random(),
        }
    }
    fn body(&self, endpoint: &str) -> Value {
        json!({
            "endpoint": endpoint,
            "p256dh": URL_SAFE_NO_PAD.encode(self.key.public_key().to_encoded_point(false).as_bytes()),
            "auth": URL_SAFE_NO_PAD.encode(self.auth),
        })
    }
    fn open(&self, r: &Received) -> Value {
        let clear = fenix_server::push::decrypt(&self.key, &self.auth, &r.body).unwrap();
        serde_json::from_slice(&clear).unwrap()
    }
}

async fn next(rx: &mut UnboundedReceiver<Received>) -> Received {
    timeout(Duration::from_secs(5), rx.recv())
        .await
        .expect("no push received")
        .unwrap()
}

async fn nothing(rx: &mut UnboundedReceiver<Received>) {
    if let Ok(Some(r)) = timeout(Duration::from_millis(600), rx.recv()).await {
        panic!("unexpected push to {}", r.path);
    }
}

#[tokio::test]
async fn messages_reach_devices_whose_app_is_closed() {
    let (push, mut rx) = push_service().await;
    let srv = start().await;
    let (alice, _) = srv.register("alice").await;
    let (bob, bob_id) = srv.register("bob").await;

    // Registration: VAPID key first, then the endpoint.
    let info = srv.get(&bob, "/users/@me/push").await;
    let vapid = info["vapid_public_key"].as_str().unwrap().to_owned();
    assert_eq!(URL_SAFE_NO_PAD.decode(&vapid).unwrap().len(), 65);
    assert_eq!(info["endpoints"], json!([]));
    let phone = Device::new();
    let endpoint = format!("{push}/up/bob-phone");
    srv.post(&bob, "/users/@me/push", phone.body(&endpoint))
        .await;
    assert_eq!(
        srv.get(&bob, "/users/@me/push").await["endpoints"],
        json!([endpoint])
    );
    // Bad keys are refused.
    let r = srv
        .http
        .post(format!("{}/api/v9/users/@me/push", srv.base))
        .header("authorization", &bob)
        .json(&json!({ "endpoint": endpoint, "p256dh": "AAAA", "auth": "AAAA" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);

    // A DM while Bob's app is closed: pushed, encrypted for the phone, signed by the instance.
    srv.post(
        &alice,
        "/users/@me/relationships",
        json!({ "username": "bob" }),
    )
    .await;
    srv.post(
        &bob,
        "/users/@me/relationships",
        json!({ "username": "alice" }),
    )
    .await;
    let dm = srv
        .post(
            &alice,
            "/users/@me/channels",
            json!({ "recipients": [bob_id] }),
        )
        .await;
    let dm = dm["id"].as_str().unwrap().to_owned();
    srv.say(&alice, &dm, &format!("salut <@{bob_id}>, ça va ?"))
        .await;
    let r = next(&mut rx).await;
    assert_eq!(r.path, "/up/bob-phone");
    assert_eq!(r.headers["content-encoding"], "aes128gcm");
    assert!(r.headers.contains_key("ttl"));
    let auth = r.headers["authorization"].to_str().unwrap();
    assert!(auth.starts_with("vapid t="), "{auth}");
    assert!(auth.ends_with(&format!(", k={vapid}")), "{auth}");
    let p = phone.open(&r);
    assert_eq!(p["type"], "message");
    assert_eq!(p["channel_id"], dm);
    assert_eq!(p["guild_id"], Value::Null);
    assert_eq!(p["author"], "alice");
    assert_eq!(p["body"], "salut @bob, ça va ?");
    assert_eq!(p["url"], format!("{}/channels/@me/{dm}", srv.base));

    // Bob's own messages do not notify him.
    srv.say(&bob, &dm, "oui").await;
    nothing(&mut rx).await;

    // App open on the phone (live gateway session of that token): no push.
    let mut ws = srv.connect(&bob).await;
    srv.say(&alice, &dm, "tu es là ?").await;
    nothing(&mut rx).await;
    // App in the background: pushed again.
    send(&mut ws, json!({ "op": 3, "d": { "afk": true } })).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    srv.say(&alice, &dm, "allô").await;
    assert_eq!(phone.open(&next(&mut rx).await)["body"], "allô");
    send(&mut ws, json!({ "op": 3, "d": { "afk": false } })).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    srv.say(&alice, &dm, "re").await;
    nothing(&mut rx).await;
    // Another device of Bob (another token) being open does not silence the phone.
    drop(ws);
    let (bob_desktop, _) = {
        let v = srv
            .post(
                "",
                "/auth/login",
                json!({ "login": "bob", "password": "motdepasse" }),
            )
            .await;
        (v["token"].as_str().unwrap().to_owned(), ())
    };
    let desk = srv.connect(&bob_desktop).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    srv.say(&alice, &dm, "et là ?").await;
    assert_eq!(phone.open(&next(&mut rx).await)["body"], "et là ?");

    // Guild channel: mentions only by default, everything once Bob asks for it.
    let g = srv
        .post(
            &alice,
            "/guilds",
            json!({ "name": "Aragonite", "icon": null, "channels": [], "system_channel_id": null }),
        )
        .await;
    let gid = g["id"].as_str().unwrap().to_owned();
    let ch = srv
        .post(
            &alice,
            &format!("/guilds/{gid}/channels"),
            json!({ "name": "general", "type": 0 }),
        )
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let code = srv
        .post(&alice, &format!("/channels/{ch}/invites"), json!({}))
        .await["code"]
        .as_str()
        .unwrap()
        .to_owned();
    srv.post(&bob, &format!("/invites/{code}"), json!({})).await;
    srv.say(&alice, &ch, "bonjour tout le monde").await;
    nothing(&mut rx).await;
    srv.say(&alice, &ch, &format!("<@{bob_id}> regarde")).await;
    let p = phone.open(&next(&mut rx).await);
    assert_eq!(p["guild_id"], gid);
    assert_eq!(p["guild"], "Aragonite");
    assert_eq!(p["channel"], "general");
    assert_eq!(p["mentioned"], true);
    srv.call(
        reqwest::Method::PATCH,
        &bob,
        &format!("/users/@me/guilds/{gid}/settings"),
        json!({ "message_notifications": 0 }),
    )
    .await;
    srv.say(&alice, &ch, "bonjour tout le monde").await;
    assert_eq!(
        phone.open(&next(&mut rx).await)["body"],
        "bonjour tout le monde"
    );
    srv.call(
        reqwest::Method::PATCH,
        &bob,
        &format!("/users/@me/guilds/{gid}/settings"),
        json!({ "channel_overrides": { ch.clone(): { "muted": true } } }),
    )
    .await;
    srv.say(&alice, &ch, &format!("<@{bob_id}> !")).await;
    nothing(&mut rx).await;

    // An endpoint answering 410 is forgotten (registered by the desktop token, now closed).
    drop(desk);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let tablet = Device::new();
    srv.post(
        &bob_desktop,
        "/users/@me/push",
        tablet.body(&format!("{push}/gone/bob-tablet")),
    )
    .await;
    srv.say(&alice, &dm, "dernier").await;
    let mut paths = vec![next(&mut rx).await.path, next(&mut rx).await.path];
    paths.sort();
    assert_eq!(paths, ["/gone/bob-tablet", "/up/bob-phone"]);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        srv.get(&bob_desktop, "/users/@me/push").await["endpoints"],
        json!([])
    );

    // Unregistering, then signing out, drop the device.
    srv.call(
        reqwest::Method::DELETE,
        &bob,
        "/users/@me/push",
        json!({ "endpoint": endpoint }),
    )
    .await;
    srv.say(&alice, &dm, "personne ?").await;
    nothing(&mut rx).await;
    srv.post(&bob, "/users/@me/push", phone.body(&endpoint))
        .await;
    srv.post(&bob, "/auth/logout", json!({})).await;
    srv.say(&alice, &dm, "toujours personne").await;
    nothing(&mut rx).await;
}
