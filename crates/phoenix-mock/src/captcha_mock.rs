use phoenix_api::{captcha, error::ApiErrorBody, rest::CaptchaSolution};

pub const TEST_SITEKEY: &str = "10000000-ffff-ffff-ffff-000000000001";

pub fn wants(content: &str) -> bool {
    content
        .split_whitespace()
        .any(|w| w.eq_ignore_ascii_case("!captcha"))
}

pub fn challenge() -> ApiErrorBody {
    serde_json::from_value(serde_json::json!({
        "captcha_key": ["captcha-required"],
        "captcha_sitekey": TEST_SITEKEY,
        "captcha_service": "hcaptcha",
        "captcha_rqtoken": "mock-rqtoken",
        "captcha_session_id": "mock-session",
    }))
    .unwrap_or_default()
}

pub async fn solve() -> Option<CaptchaSolution> {
    let solver = captcha::global()?;
    crate::demo_media::runtime()
        .spawn(async move { solver(challenge()).await })
        .await
        .ok()
        .flatten()
}
