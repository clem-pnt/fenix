//! Routes the mobile app calls for search, notification settings, account settings, read states,
//! sign-out, leaving a group DM and guild cards, checked on the wire as the app parses them.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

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

struct Api {
    http: Client,
    base: String,
}

impl Api {
    async fn call(
        &self,
        token: Option<&str>,
        m: Method,
        path: &str,
        body: Option<Value>,
    ) -> (u16, Value) {
        let mut r = self.http.request(m, format!("{}/api/v9{path}", self.base));
        if let Some(t) = token {
            r = r.header("authorization", t);
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let resp = r.send().await.unwrap();
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn ok(&self, token: &str, m: Method, path: &str, body: Option<Value>) -> Value {
        let (st, v) = self.call(Some(token), m.clone(), path, body).await;
        assert!((200..300).contains(&st), "{m} {path}: {st} {v}");
        v
    }

    async fn account(&self, username: &str) -> (String, String) {
        let (st, v) = self
            .call(
                None,
                Method::POST,
                "/auth/register",
                Some(json!({ "username": username, "password": "motdepasse" })),
            )
            .await;
        assert_eq!(st, 200, "{v}");
        (
            v["token"].as_str().unwrap().to_owned(),
            v["user_id"].as_str().unwrap().to_owned(),
        )
    }
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Opens a gateway session the way the app does and returns it with the READY payload.
async fn gateway(base: &str, token: &str) -> (Ws, Value) {
    let url = format!("{}/gateway", base.replacen("http://", "ws://", 1));
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    ws.send(Message::Text(
        json!({ "op": 2, "d": { "token": token, "properties": {}, "presence": { "status": "unknown" } } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let ready = dispatch(&mut ws, "READY").await;
    (ws, ready)
}

async fn dispatch(ws: &mut Ws, name: &str) -> Value {
    loop {
        let msg = timeout(Duration::from_secs(10), ws.next())
            .await
            .unwrap_or_else(|_| panic!("timeout waiting for {name}"))
            .expect("gateway closed")
            .unwrap();
        let Message::Text(t) = msg else { continue };
        let v: Value = serde_json::from_str(&t).unwrap();
        if v["t"] == name {
            return v["d"].clone();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_settings_read_states_logout_and_groups() {
    let base = start().await;
    let api = Api {
        http: Client::new(),
        base: base.clone(),
    };
    let (clem, clem_id) = api.account("clem").await;
    let (alice, alice_id) = api.account("alice").await;
    let (bob, bob_id) = api.account("bob").await;

    let g = api
        .ok(
            &clem,
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite" })),
        )
        .await;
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
    let send = |content: &'static str| {
        let (api, clem, text) = (&api, &clem, &text);
        async move {
            api.ok(
                clem,
                Method::POST,
                &format!("/channels/{text}/messages"),
                Some(json!({ "content": content })),
            )
            .await["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let coffee = send("Le café est prêt").await;
    let link = send("Regarde https://example.org/page").await;
    let gone = send("Un café de trop").await;
    let edited = send("rien à voir").await;
    api.ok(
        &clem,
        Method::PATCH,
        &format!("/channels/{text}/messages/{edited}"),
        Some(json!({ "content": "finalement un cafe" })),
    )
    .await;
    api.ok(
        &clem,
        Method::DELETE,
        &format!("/channels/{text}/messages/{gone}"),
        None,
    )
    .await;

    // Search: accents folded, prefix of the last word, edits and deletions followed, newest first.
    let r = api
        .ok(
            &clem,
            Method::GET,
            &format!("/guilds/{gid}/messages/search?content=caf&channel_id={text}&offset=0"),
            None,
        )
        .await;
    assert_eq!(r["total_results"], 2, "{r}");
    let hits: Vec<&str> = r["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            assert_eq!(g[0]["hit"], true);
            g[0]["id"].as_str().unwrap()
        })
        .collect();
    assert_eq!(hits, vec![edited.as_str(), coffee.as_str()]);
    assert_eq!(r["messages"][0][0]["guild_id"], gid.as_str());
    let r = api
        .ok(
            &clem,
            Method::GET,
            &format!("/guilds/{gid}/messages/search?has=link"),
            None,
        )
        .await;
    assert_eq!(r["total_results"], 1);
    assert_eq!(r["messages"][0][0]["id"], link.as_str());
    let r = api
        .ok(
            &clem,
            Method::GET,
            &format!("/channels/{text}/messages/search?author_id={alice_id}"),
            None,
        )
        .await;
    assert_eq!(r["total_results"], 0);
    let r = api
        .ok(
            &clem,
            Method::GET,
            &format!("/channels/{text}/messages/search?content=%22OR%20NEAR(&sort_order=asc"),
            None,
        )
        .await;
    assert_eq!(
        r["total_results"], 0,
        "FTS syntax in user text is plain text"
    );
    // Not a member: nothing to see.
    let (st, _) = api
        .call(
            Some(&alice),
            Method::GET,
            &format!("/guilds/{gid}/messages/search?content=cafe"),
            None,
        )
        .await;
    assert_eq!(st, 403);
    let (st, _) = api
        .call(
            Some(&alice),
            Method::GET,
            &format!("/channels/{text}/messages/search?content=cafe"),
            None,
        )
        .await;
    assert_eq!(st, 403);

    // Guild card.
    let p = api
        .ok(&alice, Method::GET, &format!("/guilds/{gid}/profile"), None)
        .await;
    assert_eq!(p["name"], "Aragonite");
    assert_eq!(p["member_count"], 1);

    let (mut ws, ready) = gateway(&base, &clem).await;
    let entries = ready["user_guild_settings"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["guild_id"], gid.as_str());
    assert_eq!(entries[0]["muted"], false);
    assert_eq!(ready["user_settings_proto"], "");

    // Notification settings: guild level, then a channel override merged in.
    let v = api
        .ok(
            &clem,
            Method::PATCH,
            &format!("/users/@me/guilds/{gid}/settings"),
            Some(json!({ "muted": true, "mute_config": { "selected_time_window": -1, "end_time": null }, "message_notifications": 2 })),
        )
        .await;
    assert_eq!(v["muted"], true);
    let ev = dispatch(&mut ws, "USER_GUILD_SETTINGS_UPDATE").await;
    assert_eq!(ev["message_notifications"], 2);
    let v = api
        .ok(
            &clem,
            Method::PATCH,
            &format!("/users/@me/guilds/{gid}/settings"),
            Some(json!({ "channel_overrides": { text.clone(): { "muted": true, "mute_config": { "end_time": null, "selected_time_window": -1 }, "message_notifications": 0 } } })),
        )
        .await;
    assert_eq!(v["muted"], true, "guild fields kept");
    assert_eq!(v["channel_overrides"][0]["channel_id"], text.as_str());
    assert_eq!(v["channel_overrides"][0]["message_notifications"], 0);
    let (st, _) = api
        .call(
            Some(&clem),
            Method::PATCH,
            &format!("/users/@me/guilds/{gid}/settings"),
            Some(json!({ "channel_overrides": { "123": { "muted": true } } })),
        )
        .await;
    assert_eq!(st, 400, "a channel of another guild");
    let (st, _) = api
        .call(
            Some(&alice),
            Method::PATCH,
            &format!("/users/@me/guilds/{gid}/settings"),
            Some(json!({ "muted": true })),
        )
        .await;
    assert_eq!(st, 403);

    // Account settings (protobuf): status "dnd" in field 11, then a second field.
    use base64::Engine;
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let status = [0x5a, 0x07, 0x0a, 0x05, 0x0a, 0x03, b'd', b'n', b'd'];
    let v = api
        .ok(
            &clem,
            Method::PATCH,
            "/users/@me/settings-proto/1",
            Some(json!({ "settings": b64(&status) })),
        )
        .await;
    assert_eq!(v["settings"], b64(&status));
    let ev = dispatch(&mut ws, "USER_SETTINGS_PROTO_UPDATE").await;
    assert_eq!(ev["settings"]["type"], 1);
    assert_eq!(ev["settings"]["proto"], b64(&status));
    let theme = [0x6a, 0x02, 0x08, 0x02];
    let v = api
        .ok(
            &clem,
            Method::PATCH,
            "/users/@me/settings-proto/1",
            Some(json!({ "settings": b64(&theme) })),
        )
        .await;
    let both = [&status[..], &theme[..]].concat();
    assert_eq!(v["settings"], b64(&both));
    let v = api
        .ok(&clem, Method::GET, "/users/@me/settings-proto/1", None)
        .await;
    assert_eq!(v["settings"], b64(&both));
    let v = api
        .ok(&clem, Method::GET, "/users/@me/settings-proto/2", None)
        .await;
    assert_eq!(v["settings"], "");
    let (st, _) = api
        .call(
            Some(&clem),
            Method::PATCH,
            "/users/@me/settings-proto/1",
            Some(json!({ "settings": b64(&[0x5a, 0x09]) })),
        )
        .await;
    assert_eq!(st, 400, "truncated protobuf");

    // Mark as read in bulk; skipped entries for unknown channels.
    api.ok(
        &clem,
        Method::POST,
        "/read-states/ack-bulk",
        Some(json!({ "read_states": [
            { "channel_id": text, "message_id": edited, "read_state_type": 0 },
            { "channel_id": "42", "message_id": "43", "read_state_type": 0 },
        ] })),
    )
    .await;
    let ack = dispatch(&mut ws, "MESSAGE_ACK").await;
    assert_eq!(ack["channel_id"], text.as_str());
    drop(ws);

    // Everything above comes back in a fresh READY.
    let (_ws, ready) = gateway(&base, &clem).await;
    let e = &ready["user_guild_settings"]["entries"][0];
    assert_eq!(e["muted"], true);
    assert_eq!(e["message_notifications"], 2);
    assert_eq!(e["channel_overrides"][0]["muted"], true);
    assert_eq!(ready["user_settings_proto"], b64(&both));
    let rs = ready["read_state"]["entries"].as_array().unwrap();
    assert!(
        rs.iter()
            .any(|r| r["id"] == text.as_str() && r["last_message_id"] == edited.as_str()),
        "{rs:?}"
    );

    // Group DM: alice leaves, the others are told, she no longer sees it.
    for (other, other_id) in [(&alice, &alice_id), (&bob, &bob_id)] {
        api.ok(
            &clem,
            Method::PUT,
            &format!("/users/@me/relationships/{other_id}"),
            Some(json!({})),
        )
        .await;
        api.ok(
            other,
            Method::PUT,
            &format!("/users/@me/relationships/{clem_id}"),
            Some(json!({})),
        )
        .await;
    }
    let grp = api
        .ok(
            &clem,
            Method::POST,
            "/users/@me/channels",
            Some(json!({ "recipients": [alice_id, bob_id] })),
        )
        .await;
    let grp = grp["id"].as_str().unwrap().to_owned();
    let (mut bob_ws, _) = gateway(&base, &bob).await;
    let (st, _) = api
        .call(
            Some(&alice),
            Method::DELETE,
            &format!("/channels/{grp}/recipients/@me"),
            None,
        )
        .await;
    assert_eq!(st, 204);
    let ev = dispatch(&mut bob_ws, "CHANNEL_RECIPIENT_REMOVE").await;
    assert_eq!(ev["channel_id"], grp.as_str());
    assert_eq!(ev["user"]["id"], alice_id.as_str());
    let (st, _) = api
        .call(
            Some(&alice),
            Method::GET,
            &format!("/channels/{grp}/messages"),
            None,
        )
        .await;
    assert_eq!(st, 403);
    // The owner leaves: ownership passes on.
    api.ok(
        &clem,
        Method::DELETE,
        &format!("/channels/{grp}/recipients/@me"),
        None,
    )
    .await;
    let up = dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    assert_eq!(up["owner_id"], bob_id.as_str());

    // DM notification settings live under @me.
    let v = api
        .ok(
            &bob,
            Method::PATCH,
            "/users/@me/guilds/@me/settings",
            Some(json!({ "channel_overrides": { grp.clone(): { "muted": true } } })),
        )
        .await;
    assert_eq!(v["guild_id"], Value::Null);
    assert_eq!(v["channel_overrides"][0]["muted"], true);

    // Sign-out revokes the token.
    let (st, _) = api
        .call(
            Some(&clem),
            Method::POST,
            "/auth/logout",
            Some(json!({ "provider": null, "voip_provider": null })),
        )
        .await;
    assert_eq!(st, 204);
    let (st, _) = api.call(Some(&clem), Method::GET, "/users/@me", None).await;
    assert_eq!(st, 401);
    let (st, _) = api
        .call(Some(&clem), Method::POST, "/auth/logout", None)
        .await;
    assert_eq!(st, 401);
}
