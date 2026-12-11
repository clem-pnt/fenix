//! Routes the mobile client relies on beyond the desktop one: mentions and mutual friends.

use phoenix_api::props::ClientProperties;
use phoenix_api::rest::RestClient;
use reqwest::Method;
use serde_json::json;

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
        rest: RestClient::with_base(Some(token), ClientProperties::default(), api),
        id: reg["user_id"].as_str().unwrap().to_owned(),
    }
}

async fn befriend(a: &Account, b: &Account, b_handle: &str) {
    a.rest
        .request_json(
            Method::POST,
            "/users/@me/relationships",
            Some(json!({ "username": b_handle, "discriminator": null })),
        )
        .await
        .unwrap();
    b.rest
        .request_json(
            Method::PUT,
            &format!("/users/@me/relationships/{}", a.id),
            Some(json!({})),
        )
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mentions_and_mutual_friends() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let clem = account(&api, "clem").await;
    let alice = account(&api, "alice").await;
    let bob = account(&api, "bob").await;
    let g = clem
        .rest
        .request_json(
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite" })),
        )
        .await
        .unwrap();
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
    alice
        .rest
        .request_json(
            Method::POST,
            &format!("/invites/{}", inv["code"].as_str().unwrap()),
            Some(json!({})),
        )
        .await
        .unwrap();
    let post = |who: &Account, content: String| {
        let rest = who.rest.clone();
        let path = format!("/channels/{text}/messages");
        async move {
            rest.request_json(Method::POST, &path, Some(json!({ "content": content })))
                .await
                .unwrap()
        }
    };
    post(&alice, "rien pour toi".into()).await;
    let m = post(&alice, format!("coucou <@{}>", clem.id)).await;
    post(&alice, "@everyone réunion".into()).await;
    post(&clem, format!("je me cite <@{}>", clem.id)).await;

    let all = clem
        .rest
        .request_json(
            Method::GET,
            "/users/@me/mentions?limit=25&roles=true&everyone=true",
            None,
        )
        .await
        .unwrap();
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[1]["id"], m["id"]);
    assert_eq!(all[0]["guild_id"], g["id"]);
    let direct = clem
        .rest
        .request_json(Method::GET, "/users/@me/mentions?everyone=false", None)
        .await
        .unwrap();
    assert_eq!(direct.as_array().unwrap().len(), 1);
    // Bob is not in the guild: nothing for him.
    let none = bob
        .rest
        .request_json(Method::GET, "/users/@me/mentions", None)
        .await
        .unwrap();
    assert!(none.as_array().unwrap().is_empty());

    befriend(&clem, &bob, "bob@aragonite").await;
    befriend(&alice, &bob, "bob@aragonite").await;
    let mutual = clem
        .rest
        .request_json(
            Method::GET,
            &format!("/users/{}/relationships", alice.id),
            None,
        )
        .await
        .unwrap();
    let mutual = mutual.as_array().unwrap();
    assert_eq!(mutual.len(), 1);
    assert_eq!(mutual[0]["id"].as_str(), Some(bob.id.as_str()));
}

/// Every Discord-only route the desktop client called on a real instance answers without a 404
/// (a burst of 404s got a user's IP banned by CrowdSec).
#[tokio::test]
async fn discord_only_routes_do_not_404() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let a = account(&api, "sansquatre").await;
    for path in [
        "/auth/sessions",
        "/safety-hub/@me",
        "/oauth2/tokens",
        "/users/@me/connections",
        "/users/@me/affinities/guilds",
        "/users/@me/billing/subscriptions",
        "/users/@me/billing/payment-sources",
        "/users/@me/billing/history?limit=30",
        "/users/@me/billing/country-code",
        "/users/@me/premium-group/membership",
        "/users/@me/applications/521842831262875670/entitlements?exclude_consumed=true",
        "/users/@me/virtual-currency/balance",
        "/quests/@me",
        "/quests/decision?placement=1",
        "/quests/get-decisions?placement=3&num_decisions_requested=1",
    ] {
        a.rest
            .request_json(Method::GET, path, None)
            .await
            .unwrap_or_else(|e| panic!("{path}: {e}"));
    }
    for path in ["/", "/favicon.ico"] {
        let r = reqwest::get(format!("{base}{path}")).await.unwrap();
        assert!(r.status().is_success(), "{path}: {}", r.status());
    }
}
