use gpui::SharedString;
use phoenix_model::Id;

pub fn badge_url(guild: Id, badge: &str, size: u32) -> SharedString {
    format!(
        "{}/clan-badges/{}/{badge}.png?size={size}",
        phoenix_api::instance::base(),
        guild.0
    )
    .into()
}
