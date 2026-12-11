use phoenix_model::Id;

#[derive(Clone, Debug, PartialEq)]
pub struct Affinity {
    pub user: Id,
    pub communication_rank: u32,
    pub communication_probability: f64,
    pub vc_probability: f64,
}

pub fn personalization_consented(v: &serde_json::Value) -> bool {
    v.get("personalization")
        .and_then(|p| p.get("consented"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

pub fn parse_affinities(v: &serde_json::Value) -> Vec<Affinity> {
    let num =
        |e: &serde_json::Value, k: &str| e.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.);
    v.get("user_affinities")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let user = e.get("other_user_id")?.as_str()?.parse().ok().map(Id)?;
                    Some(Affinity {
                        user,
                        communication_rank: num(e, "communication_rank") as u32,
                        communication_probability: num(e, "communication_probability"),
                        vc_probability: num(e, "vc_probability"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
