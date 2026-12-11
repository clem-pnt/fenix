//! Envoi de fichiers, comme le client officiel : (a) demande d'emplacements d'upload
//! (POST /channels/{id}/attachments), (b) PUT des octets sur le stockage externe (sans jeton),
//! (c) création du message qui référence les fichiers déposés.
use crate::net::HttpReq;
use crate::{ident, Api, Event};
use phx_model::*;
use serde_json::{json, Value};

/// Taille maximale d'un fichier sans Nitro (10 Mio).
pub const MAX_FILE: u64 = 10 * 1024 * 1024;

/// Fichier à envoyer : (nom, type MIME, octets).
pub type File = (String, String, Vec<u8>);

/// Taille lisible à la française : « 1,4 Mo », « 820 Ko ».
pub fn human_size(n: u64) -> String {
    if n >= 1024 * 1024 { format!("{:.1} Mo", n as f64 / (1024.0 * 1024.0)).replace('.', ",") }
    else if n >= 1024 { format!("{} Ko", n / 1024) }
    else { format!("{n} octets") }
}

/// Vérifie les fichiers avant tout appel réseau.
pub fn check(files: &[File]) -> Result<(), String> {
    if files.is_empty() { return Err("Aucun fichier à envoyer.".into()); }
    if files.len() > 10 { return Err("10 fichiers au maximum par message.".into()); }
    for (name, _, b) in files {
        if b.len() as u64 > MAX_FILE {
            return Err(format!("« {name} » est trop volumineux ({}) : 10 Mo maximum sans Nitro.", human_size(b.len() as u64)));
        }
    }
    Ok(())
}

/// Message d'erreur lisible d'une réponse Discord.
fn api_error(status: u16, body: &[u8], what: &str) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    if status == 413 || v["code"].as_u64() == Some(40005) { return "Fichier trop volumineux pour Discord (10 Mo maximum sans Nitro).".into(); }
    match v["message"].as_str() {
        Some(m) => format!("{what} : {m} (HTTP {status})"),
        None => format!("{what} : HTTP {status}"),
    }
}

/// Étapes (a) et (b) : réserve les emplacements puis dépose les octets ; renvoie les références
/// `{id, filename, uploaded_filename}` à joindre au message ou à l'interaction.
pub async fn deposer(api: &Api, channel: Id, files: Vec<File>) -> Result<Vec<Value>, (String, Option<Value>)> {
    check(&files).map_err(|e| (e, None))?;
    // (a) emplacements d'upload
    let list: Vec<Value> = files.iter().enumerate().map(|(i, (name, _, b))| json!({
        "filename": name, "file_size": b.len(), "id": i.to_string(), "is_clip": false })).collect();
    let r = api.call(api.req("POST", &format!("/channels/{}/attachments", channel.0)).json(&json!({ "files": list })), true).await
        .map_err(|e| (format!("Réseau : {e}"), None))?;
    if !r.ok() { return Err((api_error(r.status, &r.body, "Préparation de l'envoi"), None)); }
    let v: Value = r.json().map_err(|e| (format!("Réponse illisible : {e}"), None))?;
    let slots = v["attachments"].as_array().cloned().unwrap_or_default();
    let mut refs = vec![];
    // (b) dépôt des octets : stockage externe, ni jeton ni en-têtes Discord
    let ua = if api.official { ident::UA } else { "DiscordPhoenix/0.1" };
    for (i, (name, mime, bytes)) in files.into_iter().enumerate() {
        let slot = slots.iter().find(|s| s["id"].as_str() == Some(&i.to_string()) || s["id"].as_u64() == Some(i as u64))
            .or_else(|| slots.get(i)).ok_or_else(|| (format!("Pas d'emplacement d'envoi pour « {name} »."), None))?;
        let (Some(url), Some(up)) = (slot["upload_url"].as_str(), slot["upload_filename"].as_str()) else {
            return Err((format!("Emplacement d'envoi invalide pour « {name} »."), None));
        };
        let ct = if mime.is_empty() { "application/octet-stream".to_string() } else { mime };
        let mut put = HttpReq::new("PUT", url).header("user-agent", ua).header("content-type", ct);
        put.body = Some(bytes);
        let r = api.t.http(put).await.map_err(|e| (format!("Envoi de « {name} » : {e}"), None))?;
        if !r.ok() { return Err((api_error(r.status, &r.body, &format!("Envoi de « {name} »")), None)); }
        refs.push(json!({ "id": i.to_string(), "filename": name, "uploaded_filename": up }));
    }
    Ok(refs)
}

/// Déroule les trois étapes. `cap` : en-têtes de captcha à joindre à la création du message.
/// Renvoie `Err(Some(réponse))` si Discord demande un captcha (réponse JSON à interpréter).
pub async fn send(api: &Api, channel: Id, content: String, nonce: String, files: Vec<File>, reply_to: Option<Id>, no_ping: bool,
                  cap: impl Fn(HttpReq) -> HttpReq) -> Result<Message, (String, Option<Value>)> {
    let refs = deposer(api, channel, files).await?;
    // (c) message
    let mut body = json!({ "content": content, "nonce": nonce, "channel_id": channel.0.to_string(), "type": 0,
        "sticker_ids": [], "attachments": refs });
    if let Some(m) = reply_to { body["message_reference"] = json!({ "message_id": m.0.to_string(), "channel_id": channel.0.to_string() }); }
    if let Some(a) = phx_model::allowed_mentions(no_ping) { body["allowed_mentions"] = a; }
    let r = api.call(cap(api.req("POST", &format!("/channels/{}/messages", channel.0))).json(&body), true).await
        .map_err(|e| (format!("Réseau : {e}"), None))?;
    if r.ok() { return r.json::<Message>().map_err(|e| (format!("Message envoyé mais illisible : {e}"), None)); }
    let v: Value = r.json().unwrap_or_default();
    let err = api_error(r.status, &r.body, "Envoi du message");
    Err((err, if v.get("captcha_key").is_some() { Some(v) } else { None }))
}

/// Place les fichiers déposés dans `data.attachments` d'une interaction (les options de type 11 portent l'`id` correspondant).
pub fn joindre_a_interaction(corps: &mut Value, refs: Vec<Value>) { corps["data"]["attachments"] = Value::Array(refs); }

/// Événement final d'un envoi.
pub fn outcome(nonce: String, r: Result<Message, (String, Option<Value>)>, retry: crate::Command) -> Event {
    match r {
        Ok(m) => Event::MessageSent { nonce, message: Box::new(m) },
        Err((_, Some(v))) => crate::captcha_of(&v, retry).unwrap_or(Event::SendError { nonce, error: "Vérification requise.".into() }),
        Err((error, None)) => Event::SendError { nonce, error },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn taille_et_limite() {
        assert_eq!(human_size(1536 * 1024), "1,5 Mo");
        assert_eq!(human_size(2048), "2 Ko");
        assert!(check(&[("a.png".into(), "image/png".into(), vec![0; 10])]).is_ok());
        let e = check(&[("gros.mp4".into(), "video/mp4".into(), vec![0; (MAX_FILE + 1) as usize])]).unwrap_err();
        assert!(e.contains("10 Mo") && e.contains("gros.mp4"), "{e}");
        assert!(check(&[]).is_err());
    }
    #[test]
    fn corps_interaction_avec_fichiers() {
        let refs = vec![json!({"id":"0","filename":"a.png","uploaded_filename":"x/a.png"})];
        let mut corps = json!({"type":2,"data":{"options":[{"type":11,"name":"image","value":"0"}],"attachments":[]}});
        joindre_a_interaction(&mut corps, refs);
        assert_eq!(corps["data"]["attachments"][0]["uploaded_filename"], "x/a.png");
        assert_eq!(corps["data"]["options"][0]["value"], "0");
    }
}
