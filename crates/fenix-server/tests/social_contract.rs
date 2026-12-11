//! Social features against the real client crates: invites, edits, deletes, reactions, friends,
//! DMs, presence and leaving a guild.

use std::time::Duration;

use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::models::{ChannelType, ReactionEmoji, RelationshipType};
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::{CreateMessage, MessageQuery, RestClient};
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
    id: u64,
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
    let rest = RestClient::with_base(Some(token.clone()), ClientProperties::default(), api);
    let id = rest.get_me().await.unwrap().id.get();
    Account { token, rest, id }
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

fn sid(v: &Value) -> u64 {
    v.as_str().expect("snowflakes are strings").parse().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invites_messages_reactions_friends_dms_and_presence() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let clem = account(&api, "clem").await;
    let alice = account(&api, "alice").await;

    let g = clem
        .rest
        .request_json(
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite", "channels": [] })),
        )
        .await
        .unwrap();
    let gid = sid(&g["id"]);
    let text = g["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == 0)
        .map(|c| sid(&c["id"]))
        .unwrap();

    let (_gc, mut ce) = gateway(&clem.token, &base);
    wait_for(&mut ce, "clem READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;
    let (ga, mut ae) = gateway(&alice.token, &base);
    wait_for(&mut ae, "alice READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;

    // Strangers cannot DM each other.
    assert!(
        alice
            .rest
            .create_dm(phoenix_api::models::Snowflake::new(clem.id))
            .await
            .is_err()
    );

    // Invite: the same request the app's "Invite people" sends.
    let inv = clem
        .rest
        .request_json(
            Method::POST,
            &format!("/channels/{text}/invites"),
            Some(json!({ "max_age": 604800, "max_uses": 0, "temporary": false })),
        )
        .await
        .unwrap();
    let code = inv["code"].as_str().unwrap().to_owned();
    assert_eq!(inv["uses"], 0);
    let preview = alice
        .rest
        .request_json(
            Method::GET,
            &format!("/invites/{code}?with_counts=true&with_expiration=true"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(preview["guild"]["name"], "Aragonite");
    assert_eq!(preview["approximate_member_count"], 1);
    assert_eq!(preview["inviter"]["username"], "clem@aragonite");
    assert!(
        alice
            .rest
            .request_json(Method::GET, "/invites/nope1234", None)
            .await
            .is_err()
    );

    alice
        .rest
        .request_json(
            Method::POST,
            &format!("/invites/{code}"),
            Some(json!({ "session_id": null })),
        )
        .await
        .unwrap();
    let GatewayEvent::GuildCreate(joined) = wait_for(&mut ae, "alice GUILD_CREATE", |e| {
        matches!(e, GatewayEvent::GuildCreate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(joined.id.get(), gid);
    let GatewayEvent::GuildMemberAdd(m) = wait_for(&mut ce, "GUILD_MEMBER_ADD", |e| {
        matches!(e, GatewayEvent::GuildMemberAdd(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(
        m.user.as_ref().map(|u| u.username.as_str()),
        Some("alice@aragonite")
    );
    let GatewayEvent::PresenceUpdate(p) = wait_for(&mut ce, "alice online", |e| {
        matches!(e, GatewayEvent::PresenceUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!((p.user.id.get(), p.status.as_str()), (alice.id, "online"));
    let GatewayEvent::MessageCreate(welcome) = wait_for(&mut ce, "join message", |e| {
        matches!(e, GatewayEvent::MessageCreate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(welcome.author.id.get(), alice.id);

    // Edit, react, delete.
    let ch = phoenix_api::models::Snowflake::new(text);
    let sent = alice
        .rest
        .send_message(ch, CreateMessage::text("Bonjour"))
        .await
        .unwrap();
    let edited = alice
        .rest
        .edit_message(ch, sent.id, "Bonjour à tous")
        .await
        .unwrap();
    assert_eq!(edited.content, "Bonjour à tous");
    assert!(edited.edited_timestamp.is_some());
    assert!(
        clem.rest.edit_message(ch, sent.id, "piraté").await.is_err(),
        "only the author edits"
    );
    let GatewayEvent::MessageUpdate(u) = wait_for(&mut ce, "MESSAGE_UPDATE", |e| {
        matches!(e, GatewayEvent::MessageUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(u["content"], "Bonjour à tous");

    let thumbs = ReactionEmoji::unicode("👍");
    clem.rest.add_reaction(ch, sent.id, &thumbs).await.unwrap();
    let GatewayEvent::MessageReactionAdd(r) = wait_for(&mut ae, "MESSAGE_REACTION_ADD", |e| {
        matches!(e, GatewayEvent::MessageReactionAdd(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(
        (r.user_id.get(), r.emoji.name.as_deref()),
        (clem.id, Some("👍"))
    );
    let seen = clem
        .rest
        .get_messages(ch, MessageQuery::latest(10))
        .await
        .unwrap();
    let msg = seen.iter().find(|m| m.id == sent.id).unwrap();
    assert_eq!((msg.reactions[0].count, msg.reactions[0].me), (1, true));
    let seen = alice
        .rest
        .get_messages(ch, MessageQuery::latest(10))
        .await
        .unwrap();
    assert!(!seen.iter().find(|m| m.id == sent.id).unwrap().reactions[0].me);
    let who = clem
        .rest
        .get_reactions(ch, sent.id, &thumbs, 25, false)
        .await
        .unwrap();
    assert_eq!(who.len(), 1);
    clem.rest
        .remove_own_reaction(ch, sent.id, &thumbs)
        .await
        .unwrap();
    wait_for(&mut ae, "MESSAGE_REACTION_REMOVE", |e| {
        matches!(e, GatewayEvent::MessageReactionRemove(_))
    })
    .await;

    clem.rest.delete_message(ch, sent.id).await.unwrap();
    let GatewayEvent::MessageDelete(d) = wait_for(&mut ae, "MESSAGE_DELETE", |e| {
        matches!(e, GatewayEvent::MessageDelete(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(d.id, sent.id);

    // Friends: request by handle, accept.
    alice
        .rest
        .request_json(
            Method::POST,
            "/users/@me/relationships",
            Some(json!({ "username": "clem@aragonite", "discriminator": null })),
        )
        .await
        .unwrap();
    let GatewayEvent::RelationshipAdd(r) = wait_for(&mut ce, "incoming request", |e| {
        matches!(e, GatewayEvent::RelationshipAdd(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(r.kind, RelationshipType::IncomingRequest);
    clem.rest
        .request_json(
            Method::PUT,
            &format!("/users/@me/relationships/{}", alice.id),
            Some(json!({})),
        )
        .await
        .unwrap();
    let GatewayEvent::RelationshipAdd(r) = wait_for(
        &mut ae,
        "accepted",
        |e| matches!(e, GatewayEvent::RelationshipAdd(r) if r.kind == RelationshipType::Friend),
    )
    .await
    else {
        unreachable!()
    };
    assert_eq!(r.id.get(), clem.id);
    assert_eq!(clem.rest.get_relationships().await.unwrap().len(), 1);
    let far = alice
        .rest
        .request_json(
            Method::POST,
            "/users/@me/relationships",
            Some(json!({ "username": "bob@ailleurs" })),
        )
        .await;
    assert!(far.is_err(), "other instances need federation");

    // DM: opening is silent for the other side until the first message.
    let dm = clem
        .rest
        .create_dm(phoenix_api::models::Snowflake::new(alice.id))
        .await
        .unwrap();
    assert_eq!(dm.kind, ChannelType::Dm);
    let again = clem
        .rest
        .create_dm(phoenix_api::models::Snowflake::new(alice.id))
        .await
        .unwrap();
    assert_eq!(again.id, dm.id, "one DM per pair");
    clem.rest
        .send_message(dm.id, CreateMessage::text("Coucou en privé"))
        .await
        .unwrap();
    let GatewayEvent::ChannelCreate(c) = wait_for(&mut ae, "DM CHANNEL_CREATE", |e| {
        matches!(e, GatewayEvent::ChannelCreate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(c.id, dm.id);
    let GatewayEvent::MessageCreate(m) = wait_for(&mut ae, "DM message", |e| {
        matches!(e, GatewayEvent::MessageCreate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(m.content, "Coucou en privé");
    assert_eq!(alice.rest.get_private_channels().await.unwrap().len(), 1);

    // A fresh READY carries the DM, the friend and the presence of the other.
    let (_g2, mut ce2) = gateway(&clem.token, &base);
    let GatewayEvent::Ready(ready) = wait_for(&mut ce2, "second READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(ready.private_channels.len(), 1);
    assert_eq!(ready.relationships.len(), 1);
    let GatewayEvent::ReadySupplemental(sup) = wait_for(&mut ce2, "READY_SUPPLEMENTAL", |e| {
        matches!(e, GatewayEvent::ReadySupplemental(_))
    })
    .await
    else {
        unreachable!()
    };
    let friends = sup.merged_presences.as_ref().unwrap()["friends"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(friends[0]["status"], "online");

    // Leaving, then going offline.
    alice
        .rest
        .request_json(
            Method::DELETE,
            &format!("/users/@me/guilds/{gid}"),
            Some(json!({ "lurking": false })),
        )
        .await
        .unwrap();
    wait_for(&mut ae, "GUILD_DELETE", |e| {
        matches!(e, GatewayEvent::GuildDelete(_))
    })
    .await;
    wait_for(&mut ce, "GUILD_MEMBER_REMOVE", |e| {
        matches!(e, GatewayEvent::GuildMemberRemove(_))
    })
    .await;
    assert!(
        clem.rest
            .request_json(Method::DELETE, &format!("/users/@me/guilds/{gid}"), None)
            .await
            .is_err(),
        "the owner stays"
    );

    drop(ga);
    drop(ae);
    let GatewayEvent::PresenceUpdate(p) = wait_for(
        &mut ce,
        "alice offline",
        |e| matches!(e, GatewayEvent::PresenceUpdate(p) if p.status == "offline"),
    )
    .await
    else {
        unreachable!()
    };
    assert_eq!(p.user.id.get(), alice.id);
}
