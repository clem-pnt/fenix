//! Files with the real client crates: avatar and profile edits, guild icon, attachment upload,
//! download and deletion, default avatars.

use std::time::Duration;

use base64::Engine;
use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::models::Snowflake;
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::{CreateMessage, FileUpload, MessageQuery, RestClient};
use reqwest::Method;
use serde_json::json;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const PNG: &[u8] = include_bytes!("../assets/default-avatar-3.png");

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

async fn get(url: &str) -> (u16, Vec<u8>) {
    let r = reqwest::get(url).await.unwrap();
    (r.status().as_u16(), r.bytes().await.unwrap().to_vec())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn avatars_icons_and_attachments() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let (token, clem) = account(&api, "clem").await;
    let (_, alice) = account(&api, "alice").await;

    let (status, bytes) = get(&format!("{base}/embed/avatars/2.png")).await;
    assert_eq!(status, 200);
    assert!(
        bytes.starts_with(b"\x89PNG"),
        "default avatars are Fenix PNGs"
    );

    let g = clem
        .request_json(
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite" })),
        )
        .await
        .unwrap();
    let gid = g["id"].as_str().unwrap().to_owned();
    let text: u64 = g["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == 0)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let inv = clem
        .request_json(
            Method::POST,
            &format!("/channels/{text}/invites"),
            Some(json!({})),
        )
        .await
        .unwrap();
    alice
        .request_json(
            Method::POST,
            &format!("/invites/{}", inv["code"].as_str().unwrap()),
            Some(json!({})),
        )
        .await
        .unwrap();

    let (_gw, mut ev) = Gateway::spawn({
        let mut cfg = GatewayConfig::new(&token);
        cfg.url = format!("{}/gateway", base.replacen("http://", "ws://", 1));
        cfg
    });
    wait_for(&mut ev, "READY", |e| matches!(e, GatewayEvent::Ready(_))).await;

    // Profile: avatar, display name, bio.
    let data = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(PNG)
    );
    let me = clem
        .request_json(
            Method::PATCH,
            "/users/@me",
            Some(json!({ "avatar": data, "global_name": "Clément", "bio": "Fondateur" })),
        )
        .await
        .unwrap();
    let hash = me["avatar"].as_str().expect("avatar hash").to_owned();
    assert_eq!(me["global_name"], "Clément");
    wait_for(&mut ev, "USER_UPDATE", |e| {
        matches!(e, GatewayEvent::UserUpdate(_))
    })
    .await;
    let id = me["id"].as_str().unwrap();
    let (status, bytes) = get(&format!("{base}/avatars/{id}/{hash}.png?size=128")).await;
    assert_eq!((status, bytes.as_slice()), (200, PNG));
    let profile = alice
        .request_json(
            Method::GET,
            &format!("/users/{id}/profile?with_mutual_guilds=true"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(profile["user_profile"]["bio"], "Fondateur");
    assert_eq!(profile["mutual_guilds"].as_array().unwrap().len(), 1);
    assert!(
        clem.request_json(
            Method::PATCH,
            "/users/@me",
            Some(json!({ "avatar": "data:image/png;base64,AAAA" }))
        )
        .await
        .is_err(),
        "not an image"
    );

    // Guild icon.
    let g2 = clem
        .request_json(
            Method::PATCH,
            &format!("/guilds/{gid}"),
            Some(json!({ "icon": data, "name": "Aragonite HQ" })),
        )
        .await
        .unwrap();
    assert_eq!(g2["name"], "Aragonite HQ");
    let GatewayEvent::GuildUpdate(gu) = wait_for(&mut ev, "GUILD_UPDATE", |e| {
        matches!(e, GatewayEvent::GuildUpdate(_))
    })
    .await
    else {
        unreachable!()
    };
    assert_eq!(gu.name(), "Aragonite HQ");
    let (status, _) = get(&format!(
        "{base}/icons/{gid}/{}.webp?size=96",
        g2["icon"].as_str().unwrap()
    ))
    .await;
    assert_eq!(status, 200);
    assert!(
        alice
            .request_json(
                Method::PATCH,
                &format!("/guilds/{gid}"),
                Some(json!({ "name": "Pris" }))
            )
            .await
            .is_err(),
        "only the owner edits"
    );

    // Attachment through the client's real upload flow (slot, PUT, message).
    let ch = Snowflake::new(text);
    let file = FileUpload {
        filename: "photo de vacances.png".into(),
        bytes: PNG.to_vec(),
        content_type: Some("image/png".into()),
        description: Some("un phénix".into()),
        spoiler: false,
        duration_secs: None,
        waveform: None,
    };
    let mut msg = CreateMessage::text("");
    let sent = clem
        .send_message_with_uploads_chunked(ch, &mut msg, vec![file], None, 64 * 1024)
        .await
        .unwrap();
    let a = &sent.attachments[0];
    assert_eq!(a.filename, "photo_de_vacances.png");
    assert_eq!(
        (a.width, a.height, a.size),
        (Some(256), Some(256), PNG.len() as u64)
    );
    assert_eq!(a.content_type.as_deref(), Some("image/png"));
    let (status, bytes) = get(&a.url).await;
    assert_eq!((status, bytes.as_slice()), (200, PNG));
    let (status, _) = get(&a.url.replace("?hm=", "?hm=x")).await;
    assert_eq!(status, 404, "attachment links need their key");
    let history = alice
        .get_messages(ch, MessageQuery::latest(5))
        .await
        .unwrap();
    assert_eq!(
        history
            .iter()
            .find(|m| m.id == sent.id)
            .unwrap()
            .attachments
            .len(),
        1
    );

    clem.delete_message(ch, sent.id).await.unwrap();
    let (status, _) = get(&a.url).await;
    assert_eq!(status, 404, "deleting the message deletes the file");

    // A slot cannot be reused, nor used by someone else.
    let slots = alice
        .request_json(
            Method::POST,
            &format!("/channels/{text}/attachments"),
            Some(json!({ "files": [{ "id": "1", "filename": "x.txt", "file_size": 3 }] })),
        )
        .await
        .unwrap();
    let up = slots["attachments"][0]["upload_filename"]
        .as_str()
        .unwrap()
        .to_owned();
    let stolen = clem.request_json(Method::POST, &format!("/channels/{text}/messages"), Some(json!({ "content": "", "attachments": [{ "id": "0", "filename": "x.txt", "uploaded_filename": up }] }))).await;
    assert!(stolen.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interface_assets_come_from_the_media_dir() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    let art = state.media.asset_path("wave.svg");
    std::fs::create_dir_all(art.parent().unwrap()).unwrap();
    std::fs::write(&art, b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fenix_server::http::router(state))
            .await
            .unwrap()
    });

    let r = reqwest::get(format!("{base}/assets/wave.svg")).await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert_eq!(
        r.headers()["content-type"].to_str().unwrap(),
        "image/svg+xml"
    );
    assert!(r.bytes().await.unwrap().starts_with(b"<svg"));

    let (status, _) = get(&format!("{base}/assets/missing.svg")).await;
    assert_eq!(status, 404);
    let (status, _) = get(&format!("{base}/assets/..%2Ffenix.db")).await;
    assert_eq!(status, 404);
    let (status, _) = get(&format!("{base}/assets/notes.txt")).await;
    assert_eq!(status, 404);
}
