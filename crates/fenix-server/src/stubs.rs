//! Discord endpoints the client calls that make no sense on a Fenix instance (billing, Nitro,
//! quests, linked accounts...). They answer with an empty result instead of a 404: besides being
//! correct, a burst of 404s from one client looks like a scan to intrusion detectors (CrowdSec
//! banned a user's IP for it).

use axum::Router;
use axum::http::header;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::{Json, extract::State as Ext};
use serde_json::{Value, json};

use crate::Shared;
use crate::api::Me;

pub fn api_routes() -> Router<Shared> {
    Router::new()
        .route("/auth/sessions", get(sessions))
        .route("/safety-hub/@me", get(standing))
        .route("/oauth2/tokens", get(list))
        .route("/users/@me/connections", get(list))
        .route("/users/@me/affinities/guilds", get(guild_affinities))
        .route("/users/@me/billing/subscriptions", get(list))
        .route("/users/@me/billing/payment-sources", get(list))
        .route("/users/@me/billing/history", get(list))
        .route("/users/@me/billing/country-code", get(country_code))
        .route("/users/@me/premium-group/membership", get(object))
        .route("/users/@me/applications/{id}/entitlements", get(list))
        .route("/users/@me/virtual-currency/balance", get(balance))
        .route("/quests/@me", get(quests))
        .route("/quests/@me/claimed", get(quests))
        .route("/quests/decision", get(object))
        .route("/quests/get-decisions", get(decisions))
}

/// `/` and `/favicon.ico`: a short page naming the instance.
pub fn site_routes() -> Router<Shared> {
    Router::new()
        .route("/", get(home))
        .route("/favicon.ico", get(favicon))
}

async fn list(_: Me) -> Json<Value> {
    Json(json!([]))
}

async fn object(_: Me) -> Json<Value> {
    Json(json!({}))
}

async fn sessions(_: Me) -> Json<Value> {
    Json(json!({ "user_sessions": [] }))
}

async fn standing(_: Me) -> Json<Value> {
    Json(json!({ "account_standing": { "state": 100 } }))
}

async fn guild_affinities(_: Me) -> Json<Value> {
    Json(json!({ "guild_affinities": [] }))
}

async fn country_code(_: Me) -> Json<Value> {
    Json(json!({ "country_code": "FR" }))
}

async fn balance(_: Me) -> Json<Value> {
    Json(json!({ "balance": 0 }))
}

async fn quests(_: Me) -> Json<Value> {
    Json(json!({ "quests": [] }))
}

async fn decisions(_: Me) -> Json<Value> {
    Json(json!({ "decisions": [] }))
}

async fn home(Ext(s): Ext<Shared>) -> Html<String> {
    let name = s.id.name.replace(['<', '>', '&', '"'], "");
    Html(format!(
        "<!doctype html><meta charset=utf-8><title>Fenix · {name}</title>\
         <body style=\"font:16px system-ui;background:#111;color:#ddd;text-align:center;padding:4em\">\
         <h1>Fenix</h1><p>Instance <b>{name}</b>. Connect with the Fenix app using this address.</p>"
    ))
}

async fn favicon() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")],
        include_bytes!("../assets/favicon.png").as_slice(),
    )
}
