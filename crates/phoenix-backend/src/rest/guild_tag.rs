use gpui::SharedString;
use phoenix_model::Id;

pub fn badge_url(guild: Id, badge: &str, size: u32) -> SharedString {
    format!(
        "{}/clan-badges/{}/{badge}.png?size={size}",
        phoenix_api::models::CDN_BASE,
        guild.0
    )
    .into()
}
