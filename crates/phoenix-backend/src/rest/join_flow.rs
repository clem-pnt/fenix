use serde_json::{Value, json};

pub fn onboarding_response_body(
    option_ids: &[String],
    prompt_ids: &[String],
    now_secs: u64,
) -> Value {
    let mut responses_seen = serde_json::Map::new();
    for id in option_ids {
        responses_seen.insert(id.clone(), json!(now_secs));
    }
    let mut prompts_seen = serde_json::Map::new();
    for id in prompt_ids {
        prompts_seen.insert(id.clone(), json!(now_secs));
    }
    json!({
        "onboarding_responses": option_ids,
        "onboarding_prompts_seen": prompts_seen,
        "onboarding_responses_seen": responses_seen,
    })
}

pub fn member_verification_submit_body(version: &str, rules: &[String]) -> Value {
    json!({
        "version": version,
        "form_fields": [
            {
                "field_type": "TERMS",
                "label": "Read and agree to the server rules",
                "required": true,
                "values": rules,
                "response": true,
            }
        ]
    })
}
