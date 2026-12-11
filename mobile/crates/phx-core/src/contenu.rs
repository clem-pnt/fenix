//! Requêtes des écrans de contenu : messages épinglés, recherche, saut à un message, forums,
//! sondages et composants d'appli. Chaque commande produit au plus un événement.
use crate::{diag, Api, Command, Event, SearchOutcome};
use phx_model::*;
use serde_json::{json, Value};

/// Lecture tolérante d'une liste de messages (un message illisible est ignoré et signalé).
fn messages_of(list: Vec<Value>) -> Vec<Message> {
    list.into_iter().filter_map(|v| match serde_json::from_value::<Message>(v.clone()) {
        Ok(m) => Some(m),
        Err(e) => { diag::report("message illisible", &format!("{e}\n{}", v.to_string().chars().take(1500).collect::<String>())); None }
    }).collect()
}

/// Paramètre d'URL encodé (recherche).
pub fn query_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Nonce snowflake, comme le client officiel.
fn nonce() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    (((ms - DISCORD_EPOCH_MS) << 22) | (ms & 0x3f_ffff)).to_string()
}

/// Liste des épinglés : format 2025 `{items:[{pinned_at, message}], has_more}` ou ancien tableau de messages.
pub fn parse_pins(v: Value) -> Vec<Message> {
    match v {
        Value::Array(a) => messages_of(a),
        Value::Object(o) => messages_of(o.get("items").and_then(|i| i.as_array()).map(|a| a.iter().map(|it| it["message"].clone()).collect()).unwrap_or_default()),
        _ => vec![],
    }
}

/// Résultat de recherche : `{total_results, messages:[[msg]]}` (le message trouvé est le premier de chaque groupe).
pub fn parse_search(v: &Value) -> (u32, Vec<Message>) {
    let total = v["total_results"].as_u64().unwrap_or(0) as u32;
    let list: Vec<Value> = v["messages"].as_array().map(|a| a.iter().filter_map(|g| match g {
        Value::Array(x) => x.iter().find(|m| m["hit"].as_bool() == Some(true)).or_else(|| x.first()).cloned(),
        m @ Value::Object(_) => Some(m.clone()),
        _ => None,
    }).collect()).unwrap_or_default();
    (total, messages_of(list))
}

/// Corps de `POST /channels/{id}/messages` pour un sondage (`poll`, durée en heures, `layout_type` 1 = par défaut).
pub fn corps_sondage(question: &str, answers: &[(String, Option<String>)], duration: u32, multi: bool, nonce: &str) -> Value {
    let reponses: Vec<Value> = answers.iter().map(|(t, e)| {
        let mut m = json!({ "text": t });
        if let Some(e) = e { m["emoji"] = json!({ "name": e }); }
        json!({ "poll_media": m })
    }).collect();
    json!({ "content": "", "nonce": nonce, "tts": false, "flags": 0,
        "poll": { "question": { "text": question }, "answers": reponses, "duration": duration, "allow_multiselect": multi, "layout_type": 1 } })
}

/// Corps de `POST /channels/{id}/threads` : type 11 (fil public) ou 12 (fil privé), archivage après 24 h (supposé comme le client).
pub fn corps_fil(name: &str, private: bool) -> Value {
    json!({ "name": name, "type": if private { 12 } else { 11 }, "auto_archive_duration": 1440 })
}

pub async fn run(api: &Api, c: Command) -> Option<Event> {
    match c {
        Command::FetchMessagesAt { channel, around, after } => {
            let mut path = format!("/channels/{}/messages?limit=50", channel.0);
            if let Some(m) = around { path += &format!("&around={}", m.0); }
            if let Some(m) = after { path += &format!("&after={}", m.0); }
            let messages = match api.call(api.req("GET", &path), false).await {
                Ok(r) if r.ok() => messages_of(r.json::<Vec<Value>>().unwrap_or_default()),
                Ok(r) => { diag::report("saut à un message", &format!("HTTP {}", r.status)); vec![] }
                Err(e) => { diag::report("saut à un message", &e); vec![] }
            };
            Some(Event::MessagesAt { channel, around, after, messages })
        }
        Command::FetchPins { channel } => {
            let r = api.call(api.req("GET", &format!("/channels/{}/messages/pins?limit=50", channel.0)), false).await;
            let r = match r {
                Ok(r) if r.status == 404 || r.status == 405 => api.call(api.req("GET", &format!("/channels/{}/pins", channel.0)), false).await,
                r => r,
            };
            let messages = match r { Ok(r) if r.ok() => r.json::<Value>().ok().map(parse_pins), _ => None };
            Some(Event::Pins { channel, messages })
        }
        Command::Pin { channel, message, pin } => {
            let m = if pin { "PUT" } else { "DELETE" };
            let r = api.call(api.req(m, &format!("/channels/{}/messages/pins/{}", channel.0, message.0)), true).await;
            if matches!(&r, Ok(x) if x.status == 404 || x.status == 405) {
                let _ = api.call(api.req(m, &format!("/channels/{}/pins/{}", channel.0, message.0)), true).await;
            }
            // la liste se met à jour par MESSAGE_UPDATE / CHANNEL_PINS_UPDATE ; on la recharge pour l'écran ouvert
            let r = api.call(api.req("GET", &format!("/channels/{}/messages/pins?limit=50", channel.0)), false).await;
            let messages = match r { Ok(r) if r.ok() => r.json::<Value>().ok().map(parse_pins), _ => None };
            messages.map(|m| Event::Pins { channel, messages: Some(m) })
        }
        Command::Search { channel, guild, query, offset } => {
            let q = query_encode(&query);
            let path = match guild {
                Some(g) => format!("/guilds/{}/messages/search?content={q}&channel_id={}&offset={offset}", g.0, channel.0),
                None => format!("/channels/{}/messages/search?content={q}&offset={offset}", channel.0),
            };
            // 202 : index en cours ; jusqu'à trois nouvelles tentatives espacées (retry_after)
            for attempt in 0..4 {
                let outcome = match api.call(api.req("GET", &path), false).await {
                    Ok(r) if r.status == 202 => {
                        if attempt < 3 {
                            let wait = r.json::<Value>().ok().and_then(|v| v["retry_after"].as_f64()).unwrap_or(2.0).clamp(0.5, 10.0);
                            tokio::time::sleep(std::time::Duration::from_secs_f64(wait)).await;
                            continue;
                        }
                        SearchOutcome::Indexing
                    }
                    Ok(r) if r.ok() => match r.json::<Value>() {
                        Ok(v) => { let (total, messages) = parse_search(&v); SearchOutcome::Results { total, messages } }
                        Err(e) => SearchOutcome::Error(format!("Réponse illisible : {e}")),
                    },
                    Ok(r) => SearchOutcome::Error(format!("Échec de la recherche ({})", r.status)),
                    Err(e) => SearchOutcome::Error(format!("Réseau : {e}")),
                };
                return Some(Event::Search { channel, query, offset, outcome });
            }
            None
        }
        Command::FetchForum { channel } => {
            let path = format!("/channels/{}/threads/search?archived=false&sort_by=last_message_time&sort_order=desc&limit=25&tag_setting=match_some&offset=0", channel.0);
            let (threads, first_messages) = match api.call(api.req("GET", &path), false).await {
                Ok(r) if r.ok() => {
                    let v: Value = r.json().unwrap_or_default();
                    let threads = v["threads"].as_array().map(|a| a.iter().filter_map(|t| serde_json::from_value::<Channel>(t.clone()).ok()).collect()).unwrap_or_default();
                    (threads, messages_of(v["first_messages"].as_array().cloned().unwrap_or_default()))
                }
                Ok(r) => { diag::report("forum", &format!("HTTP {}", r.status)); (vec![], vec![]) }
                Err(e) => { diag::report("forum", &e); (vec![], vec![]) }
            };
            Some(Event::Forum { channel, threads, first_messages })
        }
        Command::PollVote { channel, message, answers } => {
            let ids: Vec<String> = answers.iter().map(|a| a.to_string()).collect();
            let r = api.req("PUT", &format!("/channels/{}/polls/{}/answers/@me", channel.0, message.0)).json(&json!({ "answer_ids": ids }));
            let _ = api.call(r, true).await;
            None
        }
        Command::SendPoll { channel, question, answers, duration, multi } => {
            let r = api.req("POST", &format!("/channels/{}/messages", channel.0)).json(&corps_sondage(&question, &answers, duration, multi, &nonce()));
            Some(Event::PollSent(match api.call(r, true).await {
                Ok(r) if r.ok() => r.json::<Message>().map(Box::new).map_err(|e| format!("Réponse illisible : {e}")),
                Ok(r) => Err(format!("Échec de l’envoi du sondage ({})", r.status)),
                Err(e) => Err(format!("Réseau : {e}")),
            }))
        }
        Command::CreateThread { channel, name, private, content } => {
            // 1. le fil ; 2. son premier message (les deux appels sont des écritures réelles)
            let r = api.req("POST", &format!("/channels/{}/threads", channel.0)).json(&corps_fil(&name, private));
            let fil = match api.call(r, true).await {
                Ok(r) if r.ok() => r.json::<Channel>().map_err(|e| format!("Réponse illisible : {e}")),
                Ok(r) => Err(format!("Échec de la création du fil ({})", r.status)),
                Err(e) => Err(format!("Réseau : {e}")),
            };
            Some(Event::ThreadCreated(match fil {
                Err(e) => Err(e),
                Ok(f) => {
                    let msg = if content.trim().is_empty() { None } else {
                        let r = api.req("POST", &format!("/channels/{}/messages", f.id.0)).json(&json!({ "content": content, "nonce": nonce(), "tts": false, "flags": 0 }));
                        api.call(r, true).await.ok().filter(|r| r.ok()).and_then(|r| r.json::<Message>().ok()).map(Box::new)
                    };
                    Ok((Box::new(f), msg))
                }
            }))
        }
        Command::IndexCommandes { guild } => {
            let prefixe = guild.map(|g| format!("/guilds/{}", g.0)).unwrap_or_else(|| "/users/@me".into());
            let req = api.req("GET", &format!("{prefixe}/application-command-index"));
            let index = api.call(req, false).await.ok().filter(|r| r.ok()).and_then(|r| r.json().ok());
            Some(Event::IndexCommandes { guild, index })
        }
        Command::CommandeSlash { mut body } => {
            if body["nonce"].is_null() { body["nonce"] = json!(nonce()); }
            match api.call(api.req("POST", "/interactions").json(&body), true).await {
                Ok(r) if !r.ok() => diag::report("commande slash", &format!("HTTP {}", r.status)),
                Err(e) => diag::report("commande slash", &e),
                _ => {}
            }
            None
        }
        Command::CommandeSlashFichiers { mut body, channel, files } => {
            if body["nonce"].is_null() { body["nonce"] = json!(nonce()); }
            match crate::upload::check(&files) {
                Err(e) => diag::report("commande slash", &e),
                Ok(()) => match crate::upload::deposer(api, channel, files).await {
                    Err((e, _)) => diag::report("commande slash", &e),
                    Ok(refs) => {
                        crate::upload::joindre_a_interaction(&mut body, refs);
                        match api.call(api.req("POST", "/interactions").json(&body), true).await {
                            Ok(r) if !r.ok() => diag::report("commande slash", &format!("HTTP {}", r.status)),
                            Err(e) => diag::report("commande slash", &e),
                            _ => {}
                        }
                    }
                },
            }
            None
        }
        Command::Interact { guild, channel, message, message_flags, application_id, session_id, component_type, custom_id, values } => {
            let mut data = json!({ "component_type": component_type, "custom_id": custom_id });
            if component_type != 2 { data["values"] = json!(values); data["type"] = json!(component_type); }
            let body = json!({ "type": 3, "nonce": nonce(), "guild_id": guild.map(|g| g.0.to_string()), "channel_id": channel.0.to_string(),
                "message_flags": message_flags, "message_id": message.0.to_string(), "application_id": application_id.0.to_string(),
                "session_id": session_id, "data": data });
            match api.call(api.req("POST", "/interactions").json(&body), true).await {
                Ok(r) if !r.ok() => diag::report("interaction", &format!("HTTP {}", r.status)),
                Err(e) => diag::report("interaction", &e),
                _ => {}
            }
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let m = json!({ "id": "5", "channel_id": "1", "author": { "id": "2", "username": "a" }, "content": "x", "timestamp": "" });
        assert_eq!(parse_pins(json!({ "items": [{ "pinned_at": "", "message": m }], "has_more": false })).len(), 1);
        assert_eq!(parse_pins(json!([m])).len(), 1);
        let (t, l) = parse_search(&json!({ "total_results": 7, "messages": [[m], [m]] }));
        assert_eq!((t, l.len()), (7, 2));
        assert_eq!(query_encode("é a"), "%C3%A9%20a");
    }
    #[test]
    fn corps_ecritures() {
        let p = corps_sondage("Q ?", &[("A".into(), Some("😀".into())), ("B".into(), None)], 24, true, "1");
        assert_eq!(p["poll"]["question"]["text"], "Q ?");
        assert_eq!(p["poll"]["answers"][0]["poll_media"]["emoji"]["name"], "😀");
        assert!(p["poll"]["answers"][1]["poll_media"].get("emoji").is_none());
        assert_eq!((p["poll"]["duration"].as_u64(), p["poll"]["allow_multiselect"].as_bool(), p["poll"]["layout_type"].as_u64()), (Some(24), Some(true), Some(1)));
        assert_eq!(corps_fil("x", false)["type"], 11);
        assert_eq!(corps_fil("x", true)["type"], 12);
    }
}
