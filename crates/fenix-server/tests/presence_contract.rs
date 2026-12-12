//! Initial presences: READY and GUILD_CREATE say who is already online, so nobody looks offline
//! until their next status change. Raw websocket, to read the payloads exactly as sent.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::RestClient;
use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fenix_server::http::router(state))
            .await
            .unwrap()
    });
    base
}

struct Account {
    token: String,
    rest: RestClient,
    id: String,
}

async fn account(api: &str, username: &str) -> Account {
    let anon = RestClient::with_base(None, ClientProperties::default(), api);
    let reg = anon
        .request_json(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": username, "password": "motdepasse" })),
        )
        .await
        .unwrap();
    let token = reg["token"].as_str().unwrap().to_owned();
    Account {
        rest: RestClient::with_base(Some(token.clone()), ClientProperties::default(), api),
        token,
        id: reg["user_id"].as_str().unwrap().to_owned(),
    }
}

/// Connects, identifies with `status`, and returns the socket with its READY payload.
async fn connect(base: &str, token: &str, status: &str) -> (Ws, Value) {
    let url = format!("{}/gateway", base.replacen("http://", "ws://", 1));
    let (mut ws, _) = connect_async(url).await.unwrap();
    let identify = json!({ "op": 2, "d": { "token": token, "presence": { "status": status } } });
    ws.send(Message::Text(identify.to_string().into()))
        .await
        .unwrap();
    let ready = dispatch(&mut ws, "READY").await;
    (ws, ready)
}

/// Waits for the next dispatch of type `t`, skipping the others.
async fn dispatch(ws: &mut Ws, t: &str) -> Value {
    loop {
        let msg = timeout(Duration::from_secs(10), ws.next())
            .await
            .unwrap_or_else(|_| panic!("timeout waiting for {t}"))
            .expect("gateway closed")
            .unwrap();
        let Message::Text(text) = msg else { continue };
        let v: Value = serde_json::from_str(&text).unwrap();
        if v["op"] == 0 && v["t"] == t {
            return v["d"].clone();
        }
    }
}

fn statuses(presences: &Value) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = presences
        .as_array()
        .expect("presences is an array")
        .iter()
        .map(|p| {
            (
                p["user"]["id"].as_str().unwrap().to_owned(),
                p["status"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ready_and_guild_create_carry_who_is_online() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let clem = account(&api, "clem").await;
    let alice = account(&api, "alice").await;
    let bob = account(&api, "bob").await;

    let g = clem
        .rest
        .request_json(Method::POST, "/guilds", Some(json!({ "name": "Aragonite" })))
        .await
        .unwrap();
    let gid = g["id"].as_str().unwrap().to_owned();
    let text = g["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == 0)
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .unwrap();
    let inv = clem
        .rest
        .request_json(
            Method::POST,
            &format!("/channels/{text}/invites"),
            Some(json!({ "max_age": 0, "max_uses": 0 })),
        )
        .await
        .unwrap();
    let code = inv["code"].as_str().unwrap().to_owned();
    alice
        .rest
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();
    // clem and alice become friends: friend presences travel at READY's top level.
    alice
        .rest
        .request_json(
            Method::POST,
            "/users/@me/relationships",
            Some(json!({ "username": "clem", "discriminator": null })),
        )
        .await
        .unwrap();
    clem.rest
        .request_json(
            Method::PUT,
            &format!("/users/@me/relationships/{}", alice.id),
            Some(json!({})),
        )
        .await
        .unwrap();

    // alice is online (idle); bob is not connected.
    let (_alice_ws, _) = connect(&base, &alice.token, "idle").await;
    let (mut clem_ws, ready) = connect(&base, &clem.token, "online").await;
    let guild = ready["guilds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == gid.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        statuses(&guild["presences"]),
        vec![(alice.id.clone(), "idle".to_owned())],
        "the online member is listed, never myself"
    );
    assert_eq!(guild["presences"][0]["guild_id"], gid.as_str());
    assert_eq!(
        statuses(&ready["presences"]),
        vec![(alice.id.clone(), "idle".to_owned())],
        "online friends at the top level"
    );

    // bob joins while clem and alice are online: his GUILD_CREATE already knows it.
    let (mut bob_ws, _) = connect(&base, &bob.token, "online").await;
    let joined = bob
        .rest
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();
    assert_eq!(joined["new_member"], true);
    let created = dispatch(&mut bob_ws, "GUILD_CREATE").await;
    let mut expected = vec![
        (alice.id.clone(), "idle".to_owned()),
        (clem.id.clone(), "online".to_owned()),
    ];
    expected.sort();
    assert_eq!(statuses(&created["presences"]), expected);

    // The others learn about bob through GUILD_MEMBER_ADD, as before.
    let added = dispatch(&mut clem_ws, "GUILD_MEMBER_ADD").await;
    assert_eq!(added["user"]["id"], bob.id.as_str());
}
