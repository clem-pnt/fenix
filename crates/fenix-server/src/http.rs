use axum::extract::State as Ext;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::Shared;

pub fn router(state: Shared) -> Router {
    crate::voice::spawn(&state);
    Router::new()
        .route("/.well-known/fenix", get(well_known))
        .route("/api/v9/gateway", get(gateway))
        .route("/gateway", get(crate::gateway::upgrade))
        .route("/gateway/", get(crate::gateway::upgrade))
        .route("/voice", get(crate::voice::upgrade))
        .route("/voice/", get(crate::voice::upgrade))
        .nest(
            "/api/v9",
            crate::api::routes().layer(axum::extract::DefaultBodyLimit::max(12 << 20)),
        )
        .merge(crate::media::file_routes())
        .merge(crate::stubs::site_routes())
        .fallback(unknown)
        .with_state(state)
}

/// Routes the server does not implement: logged (debug) so missing client features show up.
async fn unknown(method: axum::http::Method, uri: axum::http::Uri) -> axum::response::Response {
    use axum::response::IntoResponse;
    tracing::debug!(%method, %uri, "unknown route");
    (
        axum::http::StatusCode::NOT_FOUND,
        Json(json!({ "message": "404: Not Found", "code": 0 })),
    )
        .into_response()
}

/// Public identity of the instance: what another instance or the directory needs to trust it.
async fn well_known(Ext(s): Ext<Shared>) -> Json<Value> {
    Json(json!({
        "name": s.id.name,
        "public_key": s.id.public_key_b64(),
        "fingerprint": s.id.fingerprint(),
        "software": "fenix-server",
        "version": env!("CARGO_PKG_VERSION"),
        "api": format!("{}/api/v9", s.cfg.public_url.trim_end_matches('/')),
    }))
}

async fn gateway(Ext(s): Ext<Shared>) -> Json<Value> {
    Json(json!({ "url": gateway_url(&s.cfg.public_url) }))
}

pub fn gateway_url(public_url: &str) -> String {
    let base = public_url.trim_end_matches('/');
    let ws = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    format!("{ws}/gateway")
}

#[cfg(test)]
mod tests {
    #[test]
    fn gateway_url_follows_the_scheme() {
        assert_eq!(
            super::gateway_url("https://fenix.example.org/"),
            "wss://fenix.example.org/gateway"
        );
        assert_eq!(
            super::gateway_url("http://127.0.0.1:8080"),
            "ws://127.0.0.1:8080/gateway"
        );
    }
}
