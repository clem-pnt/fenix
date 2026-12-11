//! État des interactions envoyées par l'utilisateur (commandes slash, autocomplétion, modales).
//! Évènements gateway utilisateur (format d'après docs.discord.food, connu sauf mention « supposé ») :
//! - INTERACTION_CREATE `{id, nonce}` : l'interaction est enregistrée ;
//! - INTERACTION_SUCCESS `{id, nonce}` : l'application a accusé réception dans le délai ;
//! - INTERACTION_FAILURE `{id, nonce, reason_code}` : pas de réponse à temps (« L'application ne répond plus ») ;
//! - INTERACTION_MODAL_CREATE `{id, application, channel_id, title, custom_id, components}` : la réponse est une modale ;
//! - APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE `{nonce, choices}` (nom de l'évènement supposé).
use crate::store::Store;
use phx_model::*;
use serde_json::Value;

/// Délai local (ms) sans nouvelle de la gateway avant d'annoncer l'échec (supposé : l'officiel reçoit INTERACTION_FAILURE à ~3 s).
pub const DELAI_ECHEC_MS: i64 = 15_000;
pub const MSG_ECHEC: &str = "L'application ne répond plus";

/// Une commande envoyée dont la réponse n'est pas encore arrivée.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InteractionEnCours {
    pub nonce: String,
    pub id: Option<Id>,
    pub channel: Id,
    pub app_nom: String,
    /// « /commande sous-commande ».
    pub libelle: String,
    pub envoye_ms: i64,
    pub reconnu: bool,
    pub echec: Option<String>,
}

fn id_de(v: &Value) -> Option<Id> { v.as_str().and_then(|s| s.parse().ok()).map(Id) }

impl Store {
    pub fn interaction_envoyee(&mut self, i: InteractionEnCours) {
        self.interactions.retain(|x| x.nonce != i.nonce);
        self.interactions.push(i);
        self.version += 1;
    }

    /// Passe en échec les interactions sans réponse depuis trop longtemps ; vrai si quelque chose a changé.
    pub fn interactions_expirees(&mut self, now_ms: i64) -> bool {
        let mut change = false;
        for i in self.interactions.iter_mut().filter(|i| i.echec.is_none() && now_ms - i.envoye_ms > DELAI_ECHEC_MS) {
            i.echec = Some(MSG_ECHEC.into());
            change = true;
        }
        if change { self.version += 1; }
        change
    }

    pub fn interaction_ignorer(&mut self, nonce: &str) { self.interactions.retain(|i| i.nonce != nonce); self.version += 1; }

    /// Un message de réponse arrive : l'interaction correspondante est terminée.
    pub fn interaction_repondue(&mut self, m: &Message) {
        let Some(src) = m.commande().and_then(|c| c.id) else { return };
        let avant = self.interactions.len();
        self.interactions.retain(|i| i.id != Some(src));
        if self.interactions.len() != avant { self.version += 1; }
    }

    /// Évènements INTERACTION_* ; vrai si le nom est géré.
    pub fn apply_interaction(&mut self, t: &str, d: &Value) -> bool {
        let nonce = d["nonce"].as_str().unwrap_or_default();
        match t {
            "INTERACTION_CREATE" | "INTERACTION_SUCCESS" => {
                if let Some(i) = self.interactions.iter_mut().find(|i| i.nonce == nonce) {
                    i.id = id_de(&d["id"]).or(i.id);
                    if t == "INTERACTION_SUCCESS" { i.reconnu = true; }
                }
            }
            "INTERACTION_FAILURE" => {
                if let Some(i) = self.interactions.iter_mut().find(|i| i.nonce == nonce || (i.id.is_some() && i.id == id_de(&d["id"]))) {
                    i.echec = Some(MSG_ECHEC.into());
                }
            }
            "INTERACTION_MODAL_CREATE" => {
                // la modale remplace l'attente de la commande qui l'a ouverte
                let src = id_de(&d["id"]);
                self.interactions.retain(|i| i.nonce != nonce && (src.is_none() || i.id != src));
                self.modale = Some(d.clone());
            }
            "APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE" => {
                let choix = d["choices"].as_array().cloned().unwrap_or_default();
                self.autocompletion = Some((nonce.to_string(), choix));
            }
            _ => return false,
        }
        self.version += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn attente(nonce: &str) -> InteractionEnCours {
        InteractionEnCours { nonce: nonce.into(), channel: Id(5), app_nom: "Atlas".into(), libelle: "/aide".into(), envoye_ms: 1000, ..Default::default() }
    }

    #[test]
    fn cycle_succes_puis_reponse() {
        let mut s = Store::default();
        s.interaction_envoyee(attente("n1"));
        assert!(s.apply_interaction("INTERACTION_CREATE", &json!({"id":"77","nonce":"n1"})));
        assert_eq!(s.interactions[0].id, Some(Id(77)));
        s.apply_interaction("INTERACTION_SUCCESS", &json!({"id":"77","nonce":"n1"}));
        assert!(s.interactions[0].reconnu && s.interactions[0].echec.is_none());
        let m: Message = serde_json::from_value(json!({"id":"9","channel_id":"5","author":{"id":"2","username":"a"},"content":"","timestamp":"",
            "interaction":{"id":"77","type":2,"name":"aide","user":{"id":"1","username":"moi"}}})).unwrap();
        s.interaction_repondue(&m);
        assert!(s.interactions.is_empty());
    }

    #[test]
    fn echec_gateway_et_delai_local() {
        let mut s = Store::default();
        s.interaction_envoyee(attente("n1"));
        s.interaction_envoyee(attente("n2"));
        s.apply_interaction("INTERACTION_FAILURE", &json!({"nonce":"n2","reason_code":1}));
        assert_eq!(s.interactions[1].echec.as_deref(), Some(MSG_ECHEC));
        assert!(s.interactions[0].echec.is_none());
        assert!(!s.interactions_expirees(1000 + DELAI_ECHEC_MS));
        assert!(s.interactions_expirees(1001 + DELAI_ECHEC_MS));
        s.interaction_ignorer("n1");
        assert_eq!(s.interactions.len(), 1);
    }

    #[test]
    fn modale_et_autocompletion() {
        let mut s = Store::default();
        s.interaction_envoyee(attente("n1"));
        s.apply_interaction("INTERACTION_MODAL_CREATE", &json!({"id":"8","nonce":"n1","title":"T","custom_id":"c","components":[]}));
        assert!(s.interactions.is_empty() && s.modale.is_some());
        s.apply_interaction("APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE", &json!({"nonce":"a","choices":[{"name":"x","value":"y"}]}));
        assert_eq!(s.autocompletion.as_ref().map(|a| a.1.len()), Some(1));
        assert!(!s.apply_interaction("AUTRE", &json!({})));
    }

    #[test]
    fn message_avec_interaction_et_metadonnees() {
        let m: Message = serde_json::from_value(json!({"id":"9","channel_id":"5","author":{"id":"2","username":"a"},"content":"","timestamp":"","flags":64,
            "interaction":{"id":"1","type":2,"name":"aide"},"interaction_metadata":{"id":"1","type":2,"user":{"id":"3","username":"toi"}}})).unwrap();
        let c = m.commande().unwrap();
        assert_eq!((c.name.as_str(), c.user.map(|u| u.username)), ("aide", Some("toi".to_string())));
        assert!(m.flags & msg_flags::EPHEMERAL != 0);
    }
}
