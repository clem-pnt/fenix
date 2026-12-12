//! Custom emojis with the real client crates: upload, listing, READY/GUILD_CREATE, the
//! GUILD_EMOJIS_UPDATE event, the image route, reactions and `<:name:id>` in messages, rename,
//! deletion and the permission checks.

use std::time::Duration;

use base64::Engine;
use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::RestClient;
use reqwest::Method;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const PNG: &[u8] = include_bytes!("../assets/default-avatar-3.png");
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";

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

async fn account(api: &str, username: &str) -> (String, RestClient) {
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
    (
        token.clone(),
        RestClient::with_base(Some(token), ClientProperties::default(), api),
    )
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

fn data_uri(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_emojis_end_to_end() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let (clem_token, clem) = account(&api, "clem").await;
    let (_, alice) = account(&api, "alice").await;
    let g = clem
        .request_json(Method::POST, "/guilds", Some(json!({ "name": "Aragonite" })))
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
        .request_json(Method::POST, &format!("/channels/{text}/invites"), Some(json!({})))
        .await
        .unwrap();
    let code = inv["code"].as_str().unwrap();
    alice
        .request_json(Method::POST, &format!("/invites/{code}"), Some(json!({})))
        .await
        .unwrap();
    let (_gc, mut ce) = gateway(&clem_token, &base);
    wait_for(&mut ce, "READY", |e| matches!(e, GatewayEvent::Ready(_))).await;

    // Upload: PNG is static, GIF animated; the creator comes back in REST answers.
    let party = clem
        .request_json(
            Method::POST,
            &format!("/guilds/{gid}/emojis"),
            Some(json!({ "name": "party", "image": data_uri("image/png", PNG) })),
        )
        .await
        .unwrap();
    let pid = party["id"].as_str().unwrap().to_owned();
    assert_eq!(party["name"], "party");
    assert_eq!(party["animated"], false);
    assert_eq!(party["user"]["username"], "clem@aragonite");
    let GatewayEvent::GuildEmojisUpdate(up) = wait_for(&mut ce, "GUILD_EMOJIS_UPDATE", |e| {
        matches!(e, GatewayEvent::GuildEmojisUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(up.guild_id.to_string(), gid);
    assert_eq!(up.emojis.len(), 1);
    assert_eq!(up.emojis[0].name.as_deref(), Some("party"));
    let dance = clem
        .request_json(
            Method::POST,
            &format!("/guilds/{gid}/emojis"),
            Some(json!({ "name": "dance", "image": data_uri("image/gif", GIF) })),
        )
        .await
        .unwrap();
    let did = dance["id"].as_str().unwrap().to_owned();
    assert_eq!(dance["animated"], true);

    // Bad input: name, duplicate, format, and no permission for a plain member.
    for body in [
        json!({ "name": "x", "image": data_uri("image/png", PNG) }),
        json!({ "name": "bad name", "image": data_uri("image/png", PNG) }),
        json!({ "name": "PARTY", "image": data_uri("image/png", PNG) }),
        json!({ "name": "jpeg", "image": data_uri("image/jpeg", &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10]) }),
        json!({ "name": "heavy", "image": data_uri("image/png", &vec![0u8; 300 << 10]) }),
    ] {
        assert!(
            clem.request_json(Method::POST, &format!("/guilds/{gid}/emojis"), Some(body.clone()))
                .await
                .is_err(),
            "{body}"
        );
    }
    assert!(
        alice
            .request_json(
                Method::POST,
                &format!("/guilds/{gid}/emojis"),
                Some(json!({ "name": "mine", "image": data_uri("image/png", PNG) })),
            )
            .await
            .is_err()
    );
    assert!(
        alice
            .request_json(Method::DELETE, &format!("/guilds/{gid}/emojis/{pid}"), None)
            .await
            .is_err()
    );

    // Members list and fetch them.
    let list = alice
        .request_json(Method::GET, &format!("/guilds/{gid}/emojis"), None)
        .await
        .unwrap();
    let names: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["party", "dance"]);
    let one = alice
        .request_json(Method::GET, &format!("/guilds/{gid}/emojis/{did}"), None)
        .await
        .unwrap();
    assert_eq!(one["animated"], true);

    // The image, whatever extension the client asks for.
    let http = reqwest::Client::new();
    for ext in ["png", "webp"] {
        let r = http
            .get(format!("{base}/emojis/{pid}.{ext}?size=48"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-type"], "image/png");
        assert_eq!(r.bytes().await.unwrap().as_ref(), PNG);
    }
    let r = http
        .get(format!("{base}/emojis/{did}.gif"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()["content-type"], "image/gif");

    // READY carries the emojis.
    let (_ag, mut ae) = gateway(&clem_token, &base);
    let GatewayEvent::Ready(ready) =
        wait_for(&mut ae, "READY", |e| matches!(e, GatewayEvent::Ready(_))).await
    else {
        unreachable!()
    };
    let guild = ready
        .guilds
        .iter()
        .find(|g| g.id.to_string() == gid)
        .unwrap();
    assert_eq!(guild.emojis.len(), 2);
    assert!(guild.emojis[1].animated);

    // A message using the emoji keeps `<:name:id>`; reactions resolve the name and `animated`.
    let msg = alice
        .request_json(
            Method::POST,
            &format!("/channels/{text}/messages"),
            Some(json!({ "content": format!("hello <:party:{pid}>") })),
        )
        .await
        .unwrap();
    let mid = msg["id"].as_str().unwrap().to_owned();
    assert_eq!(msg["content"], format!("hello <:party:{pid}>"));
    alice
        .request_json(
            Method::PUT,
            &format!("/channels/{text}/messages/{mid}/reactions/dance:{did}/@me"),
            None,
        )
        .await
        .unwrap();
    let GatewayEvent::MessageReactionAdd(add) = wait_for(&mut ce, "MESSAGE_REACTION_ADD", |e| {
        matches!(e, GatewayEvent::MessageReactionAdd(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(add.emoji.id.map(|i| i.to_string()).as_deref(), Some(did.as_str()));
    assert_eq!(add.emoji.name.as_deref(), Some("dance"));
    assert!(add.emoji.animated);
    // `_:id` works too and is the same reaction.
    clem.request_json(
        Method::PUT,
        &format!("/channels/{text}/messages/{mid}/reactions/_:{did}/@me"),
        None,
    )
    .await
    .unwrap();
    assert!(
        clem.request_json(
            Method::PUT,
            &format!("/channels/{text}/messages/{mid}/reactions/ghost:123456/@me"),
            None,
        )
        .await
        .is_err(),
        "unknown custom emoji"
    );
    let msgs = clem
        .request_json(Method::GET, &format!("/channels/{text}/messages?limit=5"), None)
        .await
        .unwrap();
    let r: &Value = &msgs[0]["reactions"][0];
    assert_eq!(r["emoji"]["id"], did.as_str());
    assert_eq!(r["emoji"]["name"], "dance");
    assert_eq!(r["emoji"]["animated"], true);
    assert_eq!(r["count"], 2);
    assert_eq!(r["me"], true);

    // The picker's ranking and the popout's source.
    let top = clem
        .request_json(Method::GET, &format!("/guilds/{gid}/top-emojis"), None)
        .await
        .unwrap();
    assert_eq!(top["items"][0]["emoji_id"], did.as_str());
    let src = alice
        .request_json(Method::GET, &format!("/emojis/{pid}/source"), None)
        .await
        .unwrap();
    assert_eq!(src["type"], "GUILD");
    assert_eq!(src["guild"]["id"], gid.as_str());
    assert_eq!(src["guild"]["emojis"].as_array().unwrap().len(), 2);

    // Rename, then delete: both broadcast the new list; the image goes away.
    let renamed = clem
        .request_json(
            Method::PATCH,
            &format!("/guilds/{gid}/emojis/{pid}"),
            Some(json!({ "name": "fete" })),
        )
        .await
        .unwrap();
    assert_eq!(renamed["name"], "fete");
    wait_for(&mut ce, "GUILD_EMOJIS_UPDATE after rename", |e| {
        matches!(e, GatewayEvent::GuildEmojisUpdate(u) if u.emojis.iter().any(|x| x.name.as_deref() == Some("fete")))
    })
    .await;
    clem.request_json(Method::DELETE, &format!("/guilds/{gid}/emojis/{pid}"), None)
        .await
        .unwrap();
    wait_for(&mut ce, "GUILD_EMOJIS_UPDATE after delete", |e| {
        matches!(e, GatewayEvent::GuildEmojisUpdate(u) if u.emojis.len() == 1)
    })
    .await;
    let r = http
        .get(format!("{base}/emojis/{pid}.png"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    assert!(
        alice
            .request_json(Method::GET, &format!("/guilds/{gid}/emojis/{pid}"), None)
            .await
            .is_err()
    );
}
