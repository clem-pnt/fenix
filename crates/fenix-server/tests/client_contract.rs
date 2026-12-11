//! Runs the real client crates (phoenix-api REST client and gateway) against a fenix-server
//! instance: if this passes, the client parses everything the server sends.

use std::time::Duration;

use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::models::Snowflake;
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::{CreateMessage, LoginResponse, MessageQuery, RestClient};
use reqwest::Method;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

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

async fn wait_for(
    rx: &mut UnboundedReceiver<GatewayEvent>,
    pred: impl Fn(&GatewayEvent) -> bool,
) -> GatewayEvent {
    loop {
        let ev = timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("gateway event timeout")
            .expect("gateway closed");
        if pred(&ev) {
            return ev;
        }
    }
}

async fn account(api: &str, username: &str) -> (String, RestClient) {
    let anon = RestClient::with_base(None, ClientProperties::default(), api);
    let reg = anon
        .request_json(Method::POST, "/auth/register", Some(json!({ "username": username, "password": "motdepasse", "email": format!("{username}@example.org"), "global_name": username.to_uppercase() })))
        .await
        .unwrap();
    assert!(reg["token"].as_str().is_some());
    let token = match anon
        .login(&format!("{username}@aragonite"), "motdepasse")
        .await
        .unwrap()
    {
        LoginResponse::Token { token, .. } => token,
        other => panic!("unexpected login response {other:?}"),
    };
    let client = RestClient::with_base(Some(token.clone()), ClientProperties::default(), api);
    (token, client)
}

fn gateway(
    token: &str,
    base: &str,
) -> (
    phoenix_api::gateway::GatewayHandle,
    UnboundedReceiver<GatewayEvent>,
) {
    let mut cfg = GatewayConfig::new(token);
    cfg.url = format!("{}/gateway", base.replacen("http://", "ws://", 1));
    Gateway::spawn(cfg)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_ready_guild_channel_and_messages_with_the_real_client() {
    let base = start().await;
    let api = format!("{base}/api/v9");

    let anon = RestClient::with_base(None, ClientProperties::default(), api.as_str());
    let bad = anon.login("nobody", "wrong").await;
    assert!(bad.is_err(), "unknown accounts are refused");

    let (token, clem) = account(&api, "clem").await;
    let me = clem.get_me().await.unwrap();
    assert_eq!(me.username, "clem@aragonite");

    let created = clem.request_json(Method::POST, "/guilds", Some(json!({ "name": "Aragonite", "icon": null, "channels": [], "system_channel_id": null }))).await.unwrap();
    let gid: u64 = created["id"]
        .as_str()
        .expect("guild id is a string")
        .parse()
        .unwrap();

    let (_gw, mut events) = gateway(&token, &base);
    let GatewayEvent::Ready(ready) =
        wait_for(&mut events, |e| matches!(e, GatewayEvent::Ready(_))).await
    else {
        unreachable!()
    };
    assert_eq!(ready.user.id, me.id);
    let guild = ready
        .guilds
        .iter()
        .find(|g| g.id.get() == gid)
        .expect("guild in READY");
    let text = guild
        .channels
        .iter()
        .find(|c| c.kind == phoenix_api::models::ChannelType::GuildText)
        .expect("a text channel")
        .id;

    let sent = clem
        .send_message(text, CreateMessage::text("Salut Fenix !"))
        .await
        .unwrap();
    assert_eq!(sent.content, "Salut Fenix !");
    let GatewayEvent::MessageCreate(live) =
        wait_for(&mut events, |e| matches!(e, GatewayEvent::MessageCreate(_))).await
    else {
        unreachable!()
    };
    assert_eq!(live.id, sent.id);
    assert_eq!(live.author.username, "clem@aragonite");

    let history = clem
        .get_messages(text, MessageQuery::latest(50))
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].id, sent.id);

    let ch = clem
        .request_json(
            Method::POST,
            &format!("/guilds/{gid}/channels"),
            Some(json!({ "name": "Annonces", "type": 0 })),
        )
        .await
        .unwrap();
    assert!(ch["id"].as_str().is_some(), "channel id is a string");
    let GatewayEvent::ChannelCreate(c) =
        wait_for(&mut events, |e| matches!(e, GatewayEvent::ChannelCreate(_))).await
    else {
        unreachable!()
    };
    assert_eq!(c.name.as_deref(), Some("annonces"));

    let (_, other) = account(&api, "alice").await;
    assert!(
        other
            .get_messages(text, MessageQuery::latest(50))
            .await
            .is_err(),
        "non-members cannot read the guild"
    );
    let _ = Snowflake::new(1);
}
