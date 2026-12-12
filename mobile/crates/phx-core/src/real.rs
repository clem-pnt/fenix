//! Adaptation du format réel de l'API (client utilisateur) vers le modèle de l'appli.
//! Le READY réel dédoublonne les utilisateurs (`users` + `recipient_ids`/`user_id`), range les
//! infos des serveurs dans `properties`, et code les réglages en protobuf (`user_settings_proto`).
use serde_json::{json, Map, Value};
use std::collections::HashMap;

fn users_index(d: &Value) -> HashMap<String, Value> {
    let mut m = HashMap::new();
    if let Some(a) = d["users"].as_array() { for u in a { if let Some(id) = u["id"].as_str() { m.insert(id.to_string(), u.clone()); } } }
    if let Some(id) = d["user"]["id"].as_str() { m.insert(id.to_string(), d["user"].clone()); }
    m
}

/// GUILD_CREATE réel (capabilities utilisateur) : `properties` remontées, salons et fils rattachés au serveur,
/// comme pour les serveurs du READY. Sans effet sur le format du faux backend.
pub fn normalize_guild(mut g: Value) -> Value {
    let Some(obj) = g.as_object_mut() else { return g };
    if let Some(Value::Object(p)) = obj.remove("properties") { for (k, v) in p { obj.entry(k).or_insert(v); } }
    let gid = obj.get("id").cloned().unwrap_or(Value::Null);
    for k in ["channels", "threads"] { if let Some(Value::Array(cs)) = obj.get_mut(k) { for c in cs { c["guild_id"] = gid.clone(); } } }
    g
}

/// Ramène un READY réel à la forme attendue par `phx_model::Ready`. Sans effet sur le format du faux backend.
pub fn normalize_ready(mut d: Value) -> Value {
    if d.get("users").is_none() && d["read_state"].is_array() { return d; }
    let users = users_index(&d);
    let user_of = |id: &Value| id.as_str().and_then(|s| users.get(s)).cloned().unwrap_or_else(|| json!({"id": id, "username": ""}));
    // serveurs : properties remontées, membres fusionnés
    let merged = d["merged_members"].as_array().cloned().unwrap_or_default();
    let d_user = d["user"]["id"].as_str().map(|s| s.to_string());
    let (mut hidden, mut muets, mut muets_fils, mut exempts, mut sans_invit, mut evts): (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<String>) = Default::default();
    let mut gperms: Vec<Value> = Vec::new();
    if let Some(gs) = d["guilds"].as_array_mut() {
        for (i, g) in gs.iter_mut().enumerate() {
            let Some(obj) = g.as_object_mut() else { continue };
            if let Some(Value::Object(p)) = obj.remove("properties") { for (k, v) in p { obj.entry(k).or_insert(v); } }
            let mut mem: Vec<Value> = merged.get(i).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            for m in &mut mem { let u = user_of(&m["user_id"]); m["user"] = u; }
            obj.insert("members".into(), Value::Array(mem));
            let gid = obj.get("id").cloned().unwrap_or(Value::Null);
            if let Some(Value::Array(chs)) = obj.get_mut("channels") { for c in chs { c["guild_id"] = gid.clone(); } }
            // fils actifs (READY guilds[].threads) : même rattachement au serveur
            if let Some(Value::Array(ths)) = obj.get_mut("threads") { for c in ths { c["guild_id"] = gid.clone(); } }
            if let Some(me) = d_user.as_deref() { let q = permissions_full(g, me); hidden.extend(q.hidden); muets.extend(q.no_send); muets_fils.extend(q.no_thread); exempts.extend(q.exempt); sans_invit.extend(q.no_invite); if q.events { if let Some(id) = g["id"].as_str() { evts.push(id.to_string()); } } if let (Some(b), Some(id)) = (q.base, g["id"].as_str()) { gperms.push(json!([id, b])); } }
        }
    }
    for (k, v) in [("hidden_channels", hidden), ("no_send_channels", muets), ("no_thread_send_channels", muets_fils), ("slowmode_exempt_channels", exempts), ("no_invite_channels", sans_invit), ("event_guilds", evts)] {
        if !v.is_empty() { d[k] = Value::Array(v.into_iter().map(Value::String).collect()); }
    }
    if !gperms.is_empty() { d["guild_perms"] = Value::Array(gperms); }
    if let Some(pcs) = d["private_channels"].as_array_mut() {
        for c in pcs {
            if c.get("recipients").is_none() {
                let r: Vec<Value> = c["recipient_ids"].as_array().map(|a| a.iter().map(&user_of).collect()).unwrap_or_default();
                c["recipients"] = Value::Array(r);
            }
        }
    }
    if let Some(rels) = d["relationships"].as_array_mut() {
        for r in rels { if r.get("user").is_none() { let u = user_of(&r["user_id"]); r["user"] = u; } }
    }
    if let Some(e) = d["read_state"].get("entries").cloned() { d["read_state"] = e; }
    if let Some(s) = d["user_settings_proto"].as_str() {
        if let Some(buf) = b64(s) {
            let folders = guild_folders(&buf);
            if !folders.is_empty() { d["guild_folders"] = Value::Array(folders); }
        }
    }
    // réglages de notification : sourdines dont l'échéance est passée levées ici
    if let Some(e) = d["user_guild_settings"].get("entries").cloned() {
        let now = iso_now_utc();
        let resolve = |o: &mut Value| { let m = o["muted"].as_bool().unwrap_or(false) && still_muted(&o["mute_config"], &now); o["muted"] = Value::Bool(m); };
        let mut e = e;
        if let Some(a) = e.as_array_mut() { for g in a {
            resolve(g);
            if let Some(cs) = g["channel_overrides"].as_array_mut() { for c in cs { resolve(c); } }
        } }
        d["user_guild_settings"] = e;
    }
    // candidatures d'adhésion : forme API → JoinRequest normalisé (supposé : tableau `guild_join_requests`, ou `entries`)
    let reqs = d["guild_join_requests"].get("entries").cloned().unwrap_or_else(|| d["guild_join_requests"].clone());
    d["guild_join_requests"] = Value::Array(reqs.as_array().map(|a| a.iter().filter_map(phx_model::JoinRequest::depuis).filter_map(|r| serde_json::to_value(r).ok()).collect()).unwrap_or_default());
    let keep = ["v", "user", "guilds", "session_id", "private_channels", "relationships", "presences", "read_state", "guild_folders", "pinned_dms", "resume_gateway_url", "user_guild_settings", "hidden_channels", "no_send_channels", "no_thread_send_channels", "slowmode_exempt_channels", "no_invite_channels", "event_guilds", "guild_perms", "guild_join_requests"];
    if let Some(o) = d.as_object_mut() { o.retain(|k, _| keep.contains(&k.as_str())); }
    d
}

const VIEW_CHANNEL: u64 = 1 << 10;
const ADMINISTRATOR: u64 = 1 << 3;
fn perm(v: &Value) -> u64 { v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64()).unwrap_or(0) }

const SEND_MESSAGES: u64 = 1 << 11;
const SEND_MESSAGES_IN_THREADS: u64 = 1 << 38;
const CREATE_INSTANT_INVITE: u64 = 1;
const MANAGE_CHANNELS: u64 = 1 << 4;
const MANAGE_MESSAGES: u64 = 1 << 13;
const BYPASS_SLOWMODE: u64 = 1 << 52;
const MANAGE_EVENTS: u64 = 1 << 33;
const CREATE_EVENTS: u64 = 1 << 44;

/// Restrictions calculées pour un serveur (toutes en listes d'ids de salons).
#[derive(Default)]
pub(crate) struct Perms {
    pub(crate) hidden: Vec<String>, pub(crate) no_send: Vec<String>, pub(crate) no_thread: Vec<String>,
    /// Salons où le mode lent ne s'applique pas à moi.
    pub(crate) exempt: Vec<String>,
    /// Salons où je ne peux pas créer d'invitation.
    pub(crate) no_invite: Vec<String>,
    /// Je peux créer des événements dans ce serveur (CREATE_EVENTS, MANAGE_EVENTS, administrateur, propriétaire).
    pub(crate) events: bool,
    /// Permissions de base du serveur (rôles, sans surcharges de salon) ; `u64::MAX` pour propriétaire et administrateur ; `None` si inconnues.
    pub(crate) base: Option<u64>,
}

/// Permissions effectives d'un serveur pour moi (rôles + surcharges, algorithme officiel) :
/// (salons masqués, salons où je ne peux pas écrire, salons dont je ne peux pas écrire dans les fils).
/// Membre ou rôles inconnus : rien n'est restreint (le serveur refusera de toute façon).
#[cfg(test)]
fn permissions(g: &Value, me: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let p = permissions_full(g, me);
    (p.hidden, p.no_send, p.no_thread)
}

/// Comme `permissions`, avec en plus les salons exemptés du mode lent et ceux sans CREATE_INSTANT_INVITE.
/// Propriétaire, administrateur ou permissions inconnues : exempté partout (le serveur tranchera).
pub(crate) fn permissions_full(g: &Value, me: &str) -> Perms {
    let mut out = Perms::default();
    let gid = g["id"].as_str().unwrap_or("");
    let tous = |out: &mut Perms| { out.exempt = g["channels"].as_array().map(|a| a.iter().filter_map(|c| c["id"].as_str().map(String::from)).collect()).unwrap_or_default(); };
    if g["owner_id"].as_str() == Some(me) { tous(&mut out); out.events = true; out.base = Some(u64::MAX); return out; }
    let Some(member) = g["members"].as_array().and_then(|a| a.iter().find(|m| m["user_id"].as_str() == Some(me) || m["user"]["id"].as_str() == Some(me))) else { tous(&mut out); return out };
    let my_roles: Vec<&str> = member["roles"].as_array().map(|a| a.iter().filter_map(|r| r.as_str()).collect()).unwrap_or_default();
    let roles = g["roles"].as_array().cloned().unwrap_or_default();
    if roles.is_empty() { tous(&mut out); return out; }
    let mut base = 0u64;
    for r in &roles { let id = r["id"].as_str().unwrap_or(""); if id == gid || my_roles.contains(&id) { base |= perm(&r["permissions"]); } }
    out.events = base & (ADMINISTRATOR | MANAGE_EVENTS | CREATE_EVENTS) != 0;
    out.base = Some(if base & ADMINISTRATOR != 0 { u64::MAX } else { base });
    if base & ADMINISTRATOR != 0 { tous(&mut out); return out; }
    for c in g["channels"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let mut p = base;
        let ows = c["permission_overwrites"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
        if let Some(o) = ows.iter().find(|o| o["id"].as_str() == Some(gid)) { p &= !perm(&o["deny"]); p |= perm(&o["allow"]); }
        let (mut allow, mut deny) = (0u64, 0u64);
        for o in ows { let id = o["id"].as_str().unwrap_or(""); if id != gid && my_roles.contains(&id) && o["type"].as_u64().unwrap_or(0) == 0 { allow |= perm(&o["allow"]); deny |= perm(&o["deny"]); } }
        p &= !deny; p |= allow;
        if let Some(o) = ows.iter().find(|o| o["id"].as_str() == Some(me) && o["type"].as_u64() == Some(1)) { p &= !perm(&o["deny"]); p |= perm(&o["allow"]); }
        let Some(id) = c["id"].as_str() else { continue };
        if p & VIEW_CHANNEL == 0 { out.hidden.push(id.to_string()); continue; }
        if p & SEND_MESSAGES == 0 { out.no_send.push(id.to_string()); }
        if p & SEND_MESSAGES_IN_THREADS == 0 { out.no_thread.push(id.to_string()); }
        if p & (MANAGE_MESSAGES | MANAGE_CHANNELS | BYPASS_SLOWMODE) != 0 { out.exempt.push(id.to_string()); }
        if p & CREATE_INSTANT_INVITE == 0 { out.no_invite.push(id.to_string()); }
    }
    out
}
#[cfg(test)]
fn hidden_channels(g: &Value, me: &str) -> Vec<String> { permissions(g, me).0 }

/// Date UTC actuelle au format ISO (comparable lexicographiquement aux `end_time` de l'API).
fn iso_now_utc() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    // jours depuis 1970 -> date civile (algorithme de H. Hinnant)
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153; let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}
/// Sourdine encore active : sans échéance, ou échéance future.
fn still_muted(cfg: &Value, now: &str) -> bool {
    match cfg["end_time"].as_str() { Some(t) if t.len() >= 19 => &t[..19] > now, _ => true }
}

/// READY_SUPPLEMENTAL : présences fusionnées (amis + membres des serveurs) au format `Presence`.
pub fn supplemental_presences(d: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mut push = |p: &Value| {
        let mut p = p.clone();
        if let Some(id) = p.get("user_id").cloned() { p["user"] = json!({ "id": id }); }
        out.push(p);
    };
    if let Some(a) = d["merged_presences"]["friends"].as_array() { a.iter().for_each(&mut push); }
    if let Some(gs) = d["merged_presences"]["guilds"].as_array() { for g in gs { if let Some(a) = g.as_array() { a.iter().for_each(&mut push); } } }
    out
}

pub fn b64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> { Some(match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None } as u32) };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in s.as_bytes() { if c == b'=' { break; } let v = val(c)?; acc = (acc << 6) | v; bits += 6; if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; } }
    Some(out)
}

/// Lecteur protobuf minimal : (numéro de champ, type, valeur entière ou tranche).
struct Pb<'a> { b: &'a [u8], i: usize }
enum F<'a> { V(u64), B(&'a [u8]), F64(u64), F32(#[allow(dead_code)] u32) }
impl<'a> Pb<'a> {
    fn new(b: &'a [u8]) -> Self { Pb { b, i: 0 } }
    fn varint(&mut self) -> Option<u64> {
        let mut r = 0u64; let mut s = 0;
        loop { let x = *self.b.get(self.i)?; self.i += 1; r |= ((x & 0x7f) as u64) << s; if x & 0x80 == 0 { return Some(r); } s += 7; if s > 63 { return None; } }
    }
}
impl<'a> Iterator for Pb<'a> {
    type Item = (u32, F<'a>);
    fn next(&mut self) -> Option<Self::Item> {
        if self.i >= self.b.len() { return None; }
        let k = self.varint()?; let (n, t) = ((k >> 3) as u32, k & 7);
        let f = match t {
            0 => F::V(self.varint()?),
            1 => { let s = self.b.get(self.i..self.i + 8)?; self.i += 8; F::F64(u64::from_le_bytes(s.try_into().ok()?)) }
            2 => { let l = self.varint()? as usize; let s = self.b.get(self.i..self.i + l)?; self.i += l; F::B(s) }
            5 => { let s = self.b.get(self.i..self.i + 4)?; self.i += 4; F::F32(u32::from_le_bytes(s.try_into().ok()?)) }
            _ => return None,
        };
        Some((n, f))
    }
}
fn wrapped_u64(b: &[u8]) -> Option<u64> { Pb::new(b).find_map(|(n, f)| match (n, f) { (1, F::V(v)) => Some(v), _ => None }) }
fn wrapped_str(b: &[u8]) -> Option<String> { Pb::new(b).find_map(|(n, f)| match (n, f) { (1, F::B(s)) => Some(String::from_utf8_lossy(s).into_owned()), _ => None }) }

/// PreloadedUserSettings.guild_folders (champ 14) → [{id, name, color, guild_ids}] ; ordre du rail.
pub fn guild_folders(buf: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    for (n, f) in Pb::new(buf) {
        let (14, F::B(gf)) = (n, f) else { continue };
        for (n, f) in Pb::new(gf) {
            let (1, F::B(folder)) = (n, f) else { continue };
            let mut o = Map::new();
            let mut ids = Vec::new();
            for (n, f) in Pb::new(folder) {
                match (n, f) {
                    (1, F::B(packed)) => for ch in packed.as_chunks::<8>().0 { ids.push(Value::String(u64::from_le_bytes(*ch).to_string())); },
                    (1, F::F64(v)) => ids.push(Value::String(v.to_string())),
                    (2, F::B(w)) => if let Some(v) = wrapped_u64(w) { o.insert("id".into(), json!(v as i64)); },
                    (3, F::B(w)) => if let Some(s) = wrapped_str(w) { o.insert("name".into(), json!(s)); },
                    (4, F::B(w)) => if let Some(v) = wrapped_u64(w) { o.insert("color".into(), json!(v as u32)); },
                    _ => {}
                }
            }
            o.insert("guild_ids".into(), Value::Array(ids));
            out.push(Value::Object(o));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guild_create_reel() {
        let g = normalize_guild(json!({ "id": "7", "properties": { "name": "S", "icon": null }, "channels": [{ "id": "8", "type": 0 }], "members": [] }));
        assert_eq!(g["name"], "S"); assert_eq!(g["channels"][0]["guild_id"], "7");
        assert!(serde_json::from_value::<phx_model::Guild>(g).is_ok());
    }
    #[test]
    fn permissions_et_sourdine() {
        let g = json!({ "id": "1", "owner_id": "9", "roles": [{ "id": "1", "permissions": "1024" }, { "id": "5", "permissions": "0" }],
            "members": [{ "user_id": "2", "roles": ["5"] }],
            "channels": [{ "id": "10" }, { "id": "11", "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1024" }] },
                { "id": "12", "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1024" }, { "id": "5", "type": 0, "allow": "1024", "deny": "0" }] },
                { "id": "13", "permission_overwrites": [{ "id": "2", "type": 1, "allow": "0", "deny": "1024" }] }] });
        assert_eq!(hidden_channels(&g, "2"), vec!["11".to_string(), "13".to_string()]);
        assert!(hidden_channels(&g, "9").is_empty(), "propriétaire : tout visible");
        // rôle @everyone : lecture seule (VIEW sans SEND) ; salon 10 : écriture refusée, fils autorisés
        let mut g2 = g.clone();
        g2["roles"][0]["permissions"] = json!((1u64 << 10 | 1u64 << 38).to_string());
        let (_, muets, fils) = permissions(&g2, "2");
        assert!(muets.contains(&"10".to_string()) && !fils.contains(&"10".to_string()));
        g2["channels"][0]["permission_overwrites"] = json!([{ "id": "5", "type": 0, "allow": "2048", "deny": "0" }]);
        assert!(!permissions(&g2, "2").1.contains(&"10".to_string()), "surcharge de rôle : écriture permise");
        let now = iso_now_utc();
        assert!(still_muted(&json!(null), &now));
        assert!(!still_muted(&json!({ "end_time": "2001-01-01T00:00:00.000000+00:00" }), &now));
        assert!(still_muted(&json!({ "end_time": "2999-01-01T00:00:00.000000+00:00" }), &now));
    }
    #[test]
    fn exemption_mode_lent_et_invitation() {
        // @everyone : VIEW + SEND + CREATE_INSTANT_INVITE ; rôle 5 : MANAGE_MESSAGES sur le salon 11 seulement (surcharge)
        let g = json!({ "id": "1", "owner_id": "9", "roles": [{ "id": "1", "permissions": (1u64 | 1 << 10 | 1 << 11).to_string() }, { "id": "5", "permissions": "0" }],
            "members": [{ "user_id": "2", "roles": ["5"] }],
            "channels": [{ "id": "10" },
                { "id": "11", "permission_overwrites": [{ "id": "5", "type": 0, "allow": (1u64 << 13).to_string(), "deny": "0" }] },
                { "id": "12", "permission_overwrites": [{ "id": "5", "type": 0, "allow": (1u64 << 4).to_string(), "deny": "0" }] },
                { "id": "13", "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1" }] }] });
        let p = permissions_full(&g, "2");
        assert_eq!(p.exempt, vec!["11".to_string(), "12".to_string()]);
        assert_eq!(p.no_invite, vec!["13".to_string()]);
        // propriétaire : exempté partout, jamais privé d'invitation
        let o = permissions_full(&g, "9");
        assert_eq!(o.exempt.len(), 4); assert!(o.no_invite.is_empty());
        assert!(o.events && !p.events, "propriétaire oui, simple membre non");
        let mut ev = g.clone(); ev["roles"][1]["permissions"] = json!((1u64 << 44).to_string());
        assert!(permissions_full(&ev, "2").events, "CREATE_EVENTS");
        ev["roles"][1]["permissions"] = json!((1u64 << 33).to_string());
        assert!(permissions_full(&ev, "2").events, "MANAGE_EVENTS");
        // administrateur
        let mut a = g.clone(); a["roles"][1]["permissions"] = json!((1u64 << 3).to_string());
        assert_eq!(permissions_full(&a, "2").exempt.len(), 4);
    }
    /// Utilise le READY capturé sur le compte de test s'il est présent (jamais versionné).
    #[test]
    fn ready_reel() {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suivi/reel/ready.json");
        let Ok(s) = std::fs::read_to_string(p) else { return };
        let d = normalize_ready(serde_json::from_str(&s).unwrap());
        let r: phx_model::Ready = serde_json::from_value(d).expect("READY normalisé lisible");
        assert!(!r.guilds.is_empty());
        assert!(r.private_channels.iter().all(|c| !c.recipients.is_empty()));
        eprintln!("salons masqués {}, réglages {}", r.hidden_channels.len(), r.user_guild_settings.len());
        eprintln!("serveurs {:?}", r.guilds.iter().map(|g| (&g.name, g.channels.len())).collect::<Vec<_>>());
        eprintln!("dossiers {:?}", r.guild_folders);
        eprintln!("MP {:?}", r.private_channels.iter().map(|c| c.recipients.iter().map(|u| u.username.clone()).collect::<Vec<_>>()).collect::<Vec<_>>());
    }
}

/// Encodage base64 standard (réglages protobuf).
pub fn b64_encode(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= ch.len() { s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char); } else { s.push('='); } }
    }
    s
}

#[cfg(test)]
mod proto_tests {
    #[test]
    fn base64() {
        assert_eq!(super::b64_encode(b"Man"), "TWFu");
        assert_eq!(super::b64_encode(b"Ma"), "TWE=");
    }
}
