//! Télémétrie au format du client officiel (POST /science) : événements mis en file, envoyés par lots.
//! Format relevé dans le client web officiel : {token, events:[{type, properties:{client_track_timestamp,
//! client_heartbeat_session_id, event_sequence_number, …, client_send_timestamp}}]}.
//! Uniquement en mode Discord ; jamais avant READY (il faut l'analytics_token de la session).
use crate::Api;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State { token: Option<String>, fingerprint: Option<String>, queue: Vec<Value>, started: bool, seq: u64 }

#[derive(Clone)]
pub struct Science { api: Api, on: bool, st: Arc<Mutex<State>>, heartbeat_session: String }

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// Lot maximal et intervalle d'envoi (le client officiel regroupe ses événements de la même façon).
const BATCH: usize = 20;
const FLUSH_SECS: u64 = 15;

impl Science {
    pub fn new(api: Api, on: bool) -> Self {
        Science { api, on, st: Arc::new(Mutex::new(State::default())), heartbeat_session: crate::ident::uuid() }
    }
    pub fn set_fingerprint(&self, f: Option<String>) { self.st.lock().unwrap().fingerprint = f; }
    /// Jeton analytique fourni par READY ; démarre l'envoi périodique.
    pub fn set_token(&self, t: Option<String>) {
        if !self.on { return; }
        let start = { let mut s = self.st.lock().unwrap(); s.token = t; !std::mem::replace(&mut s.started, true) };
        if start {
            let me = self.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(FLUSH_SECS)).await;
                    me.flush().await;
                }
            });
        }
    }
    pub fn track(&self, event: &str, mut props: Value) {
        if !self.on { return; }
        if !props.is_object() { props = json!({}); }
        props["client_track_timestamp"] = json!(now_ms());
        props["client_heartbeat_session_id"] = json!(self.heartbeat_session);
        props["client_app_state"] = json!("active");
        let full = {
            let mut s = self.st.lock().unwrap();
            s.seq += 1;
            props["event_sequence_number"] = json!(s.seq);
            s.queue.push(json!({ "type": event, "properties": props }));
            s.queue.len() >= BATCH
        };
        if full { let me = self.clone(); tokio::spawn(async move { me.flush().await }); }
    }
    pub async fn flush(&self) {
        let (events, token, fp) = {
            let mut s = self.st.lock().unwrap();
            if s.queue.is_empty() || s.token.is_none() { return; }
            (std::mem::take(&mut s.queue), s.token.clone(), s.fingerprint.clone())
        };
        let send_ts = now_ms();
        let events: Vec<Value> = events.into_iter().map(|mut e| { e["properties"]["client_send_timestamp"] = json!(send_ts); e }).collect();
        let mut r = self.api.req("POST", "/science").json(&json!({ "token": token, "events": events }));
        if let Some(f) = fp { r = r.header("x-fingerprint", f); }
        // échec : on abandonne le lot (pas de renvoi en boucle)
        if let Ok(resp) = self.api.call(r, true).await { if !resp.ok() { log::warn!("science : {}", resp.status); } }
    }
}
