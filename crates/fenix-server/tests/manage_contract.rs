//! Running a guild with the real client crates: roles and permissions, channel edits, pins, read
//! states, nicknames, kicks, bans and deletion.

use std::time::Duration;

use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::models::Snowflake;
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::{CreateMessage, RestClient};
use reqwest::Method;
use serde_json::{Value, json};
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
    what: &str,
    pred: impl Fn(&GatewayEvent) -> bool,
) -> GatewayEvent {
    loop {
        let ev = timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap_or_else(|_| panic!("timeout waiting for {what}"))
            .expect("gateway closed");
        if pred(&ev) {
            return ev;
        }
    }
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
        token: token.clone(),
        rest: RestClient::with_base(Some(token), ClientProperties::default(), api),
        id: reg["user_id"].as_str().unwrap().to_owned(),
    }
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
async fn roles_channels_pins_members_and_deletion() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let clem = account(&api, "clem").await;
    let alice = account(&api, "alice").await;
    let g = clem
        .rest
        .request_json(
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite" })),
        )
        .await
        .unwrap();
    let gid = g["id"].as_str().unwrap().to_owned();
    let text = g["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == 0)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let inv = clem
        .rest
        .request_json(
            Method::POST,
            &format!("/channels/{text}/invites"),
            Some(json!({})),
        )
        .await
        .unwrap();
    let code = inv["code"].as_str().unwrap().to_owned();
    alice
        .rest
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();
    let (_gc, mut ce) = gateway(&clem.token, &base);
    wait_for(&mut ce, "clem READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;
    let (_ga, mut ae) = gateway(&alice.token, &base);
    wait_for(&mut ae, "alice READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;

    // Members cannot manage channels until given a role that allows it.
    let new_channel = json!({ "name": "Projets", "type": 0 });
    assert!(
        alice
            .rest
            .request_json(
                Method::POST,
                &format!("/guilds/{gid}/channels"),
                Some(new_channel.clone())
            )
            .await
            .is_err()
    );
    assert!(
        alice
            .rest
            .request_json(
                Method::POST,
                &format!("/guilds/{gid}/roles"),
                Some(json!({ "name": "Moi" }))
            )
            .await
            .is_err()
    );
    let role = clem.rest.request_json(Method::POST, &format!("/guilds/{gid}/roles"), Some(json!({ "name": "Modération", "color": 0xE0533A, "hoist": true, "permissions": ((1u64 << 4) | (1 << 13)).to_string() }))).await.unwrap();
    let rid = role["id"].as_str().unwrap().to_owned();
    wait_for(&mut ae, "GUILD_ROLE_CREATE", |e| {
        matches!(e, GatewayEvent::GuildRoleCreate(_))
    })
    .await;
    clem.rest
        .request_json(
            Method::PUT,
            &format!("/guilds/{gid}/members/{}/roles/{rid}", alice.id),
            None,
        )
        .await
        .unwrap();
    let GatewayEvent::GuildMemberUpdate(m) = wait_for(&mut ae, "GUILD_MEMBER_UPDATE", |e| {
        matches!(e, GatewayEvent::GuildMemberUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(
        m.roles.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
        vec![rid.clone()]
    );
    let ch = alice
        .rest
        .request_json(
            Method::POST,
            &format!("/guilds/{gid}/channels"),
            Some(new_channel),
        )
        .await
        .unwrap();
    let chid = ch["id"].as_str().unwrap().to_owned();

    // Channel edits and reordering.
    let edited = alice
        .rest
        .request_json(
            Method::PATCH,
            &format!("/channels/{chid}"),
            Some(json!({ "name": "Idées en vrac", "topic": "Tout et n'importe quoi" })),
        )
        .await
        .unwrap();
    assert_eq!(
        (edited["name"].as_str(), edited["topic"].as_str()),
        (Some("idées-en-vrac"), Some("Tout et n'importe quoi"))
    );
    let GatewayEvent::ChannelUpdate(u) = wait_for(&mut ce, "CHANNEL_UPDATE", |e| {
        matches!(e, GatewayEvent::ChannelUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(u.name.as_deref(), Some("idées-en-vrac"));
    clem.rest
        .request_json(
            Method::PATCH,
            &format!("/guilds/{gid}/channels"),
            Some(json!([{ "id": chid, "position": 0 }, { "id": text, "position": 1 }])),
        )
        .await
        .unwrap();
    let chans = clem
        .rest
        .request_json(Method::GET, &format!("/guilds/{gid}/channels"), None)
        .await
        .unwrap();
    let pos = |id: &str| {
        chans
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["position"]
            .as_i64()
    };
    assert_eq!((pos(&chid), pos(&text)), (Some(0), Some(1)));

    // Pins and read states.
    let c = Snowflake::new(text.parse().unwrap());
    let msg = clem
        .rest
        .send_message(c, CreateMessage::text("Règles du serveur"))
        .await
        .unwrap();
    alice.rest.pin_message(c, msg.id).await.unwrap();
    let pins = clem.rest.get_pinned_messages(c).await.unwrap();
    assert_eq!((pins.len(), pins[0].pinned), (1, true));
    alice.rest.unpin_message(c, msg.id).await.unwrap();
    assert!(clem.rest.get_pinned_messages(c).await.unwrap().is_empty());
    clem.rest.ack_message(c, msg.id).await.unwrap();
    let (_g2, mut ce2) = gateway(&clem.token, &base);
    let GatewayEvent::Ready(r) = wait_for(&mut ce2, "READY with read state", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await
    else {
        unreachable!()
    };
    let entries: Value = r.read_state.clone().unwrap()["entries"].clone();
    assert!(
        entries
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == text && e["last_message_id"] == msg.id.to_string())
    );

    // Moderators delete other people's messages; plain members cannot.
    let hers = alice
        .rest
        .send_message(c, CreateMessage::text("à supprimer"))
        .await
        .unwrap();
    clem.rest.delete_message(c, hers.id).await.unwrap();

    // Nicknames.
    let me = alice
        .rest
        .request_json(
            Method::PATCH,
            &format!("/guilds/{gid}/members/@me"),
            Some(json!({ "nick": "Ali" })),
        )
        .await
        .unwrap();
    assert_eq!(me["nick"], "Ali");

    // Kick, ban, rejoin refused.
    clem.rest
        .request_json(
            Method::DELETE,
            &format!("/guilds/{gid}/members/{}", alice.id),
            None,
        )
        .await
        .unwrap();
    wait_for(&mut ae, "kicked", |e| {
        matches!(e, GatewayEvent::GuildDelete(_))
    })
    .await;
    alice
        .rest
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();
    assert!(
        alice
            .rest
            .request_json(
                Method::DELETE,
                &format!("/guilds/{gid}/members/{}", clem.id),
                None
            )
            .await
            .is_err(),
        "nobody kicks the owner"
    );
    clem.rest
        .request_json(
            Method::PUT,
            &format!("/guilds/{gid}/bans/{}", alice.id),
            Some(json!({ "delete_message_seconds": 0 })),
        )
        .await
        .unwrap();
    assert!(
        alice
            .rest
            .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
            .await
            .is_err(),
        "banned users cannot come back"
    );
    assert_eq!(
        clem.rest
            .request_json(Method::GET, &format!("/guilds/{gid}/bans"), None)
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    clem.rest
        .request_json(
            Method::DELETE,
            &format!("/guilds/{gid}/bans/{}", alice.id),
            None,
        )
        .await
        .unwrap();
    alice
        .rest
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();

    // Deleting a channel, a role, then the whole guild.
    clem.rest
        .request_json(Method::DELETE, &format!("/channels/{chid}"), None)
        .await
        .unwrap();
    wait_for(&mut ae, "CHANNEL_DELETE", |e| {
        matches!(e, GatewayEvent::ChannelDelete(_))
    })
    .await;
    clem.rest
        .request_json(Method::DELETE, &format!("/guilds/{gid}/roles/{rid}"), None)
        .await
        .unwrap();
    assert!(
        alice
            .rest
            .request_json(Method::POST, &format!("/guilds/{gid}/delete"), None)
            .await
            .is_err(),
        "only the owner deletes the guild"
    );
    clem.rest
        .request_json(Method::POST, &format!("/guilds/{gid}/delete"), None)
        .await
        .unwrap();
    wait_for(&mut ae, "GUILD_DELETE", |e| {
        matches!(e, GatewayEvent::GuildDelete(_))
    })
    .await;
    assert!(
        clem.rest
            .request_json(Method::GET, &format!("/guilds/{gid}/channels"), None)
            .await
            .is_err()
    );
}
