use gpui::{
    AnyElement, Context, HighlightStyle, InteractiveText, IntoElement, ParentElement, SharedString,
    Styled, StyledText, div, prelude::*,
};

use phoenix_backend::perms::{MANAGE_GUILD, MODERATE_MEMBERS};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, checkbox_option};

use crate::{
    card::{card_rich, close_action},
    host::ModalsHost,
    server_settings::{BAN_MEMBERS, KICK_MEMBERS},
    slot,
};

pub const RAID_TYPES: [&str; 5] = [
    "MESSAGE_SPAM",
    "DM_SPAM",
    "MENTION_SPAM",
    "SUSPICIOUS_USERS",
    "SETTINGS_SPAM",
];

const RAID_ARTICLE: &str = "10989121220631";

pub struct State {
    pub guild: Id,
    pub selected: Vec<&'static str>,
}

pub fn label(kind: &str) -> SharedString {
    match kind {
        "DM_SPAM" => phoenix_i18n::t!("raid.dm_spam"),
        "MENTION_SPAM" => phoenix_i18n::t!("raid.mention_spam"),
        "MESSAGE_SPAM" => phoenix_i18n::t!("raid.message_spam"),
        "SETTINGS_SPAM" => phoenix_i18n::t!("raid.settings_spam"),
        "SUSPICIOUS_USERS" => phoenix_i18n::t!("raid.suspicious_users"),
        _ => SharedString::default(),
    }
}

pub fn toggle(selected: &mut Vec<&'static str>, kind: &'static str) {
    if let Some(i) = selected.iter().position(|k| *k == kind) {
        selected.remove(i);
    } else {
        selected.push(kind);
    }
}

pub fn article_url() -> String {
    format!(
        "https://support.discord.com/hc/{}/articles/{RAID_ARTICLE}",
        phoenix_i18n::locale().to_lowercase()
    )
}

pub fn visible<H: ModalsHost>(app: &H, guild: Id) -> bool {
    let community = app.guild(guild).is_some_and(|g| g.community);
    community
        && app.has_permission(
            Some(guild),
            BAN_MEMBERS | KICK_MEMBERS | MODERATE_MEMBERS | MANAGE_GUILD,
        )
}

fn subtitle() -> AnyElement {
    let full = phoenix_i18n::t!("raid.subtitle").to_string();
    let link = phoenix_i18n::t!("raid.learn_more").to_string();
    let range = full.find(&link).map(|i| i..i + link.len());
    let mut styled = StyledText::new(SharedString::from(full));
    if let Some(r) = range.clone() {
        styled = styled.with_highlights([(
            r,
            HighlightStyle {
                color: Some(c(tok(idx::TEXT_LINK))),
                ..Default::default()
            },
        )]);
    }
    let text = InteractiveText::new("raid-subtitle", styled);
    match range {
        Some(r) => text
            .on_click(vec![r], |_, _, cx| cx.open_url(&article_url()))
            .into_any_element(),
        None => text.into_any_element(),
    }
}

pub fn render<H: ModalsHost>(s: &State, cx: &mut Context<H>) -> AnyElement {
    let mut group = div().flex().flex_col().gap(z(16.)).pt(z(8.)).pb(z(4.));
    for (i, kind) in RAID_TYPES.into_iter().enumerate() {
        let on = s.selected.contains(&kind);
        group = group.child(checkbox_option(("raid-type", i), label(kind), on).on_click(
            cx.listener(move |_, _, _, cx| {
                slot::with(|s: &mut State| toggle(&mut s.selected, kind));
                cx.notify();
            }),
        ));
    }
    let footer = div()
        .flex()
        .gap(z(8.))
        .child(
            button(
                "raid-cancel",
                phoenix_i18n::t!("common.cancel"),
                BtnKind::Secondary,
            )
            .on_click({
                let close = close_action(cx);
                move |_, w, cx| close(w, cx)
            }),
        )
        .child(
            button("raid-send", phoenix_i18n::t!("raid.send"), BtnKind::Primary).on_click(
                cx.listener(|a, _, _, cx| {
                    let guild = slot::with(|s: &mut State| s.guild);
                    a.close_modal(cx);
                    if let Some(g) = guild {
                        a.blocked_write(phoenix_backend::guard::GuardedWrite::report_raid(g.0), cx);
                    }
                }),
            ),
        );
    card_rich(
        480.,
        phoenix_i18n::t!("raid.title"),
        Some(subtitle()),
        group.into_any_element(),
        Some(footer.into_any_element()),
        close_action(cx),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raid_types_follow_the_client_order() {
        assert_eq!(
            RAID_TYPES,
            [
                "MESSAGE_SPAM",
                "DM_SPAM",
                "MENTION_SPAM",
                "SUSPICIOUS_USERS",
                "SETTINGS_SPAM"
            ]
        );
        assert!(RAID_TYPES.iter().all(|k| !label(k).is_empty()));
    }

    #[test]
    fn toggling_adds_then_removes() {
        let mut sel = Vec::new();
        toggle(&mut sel, "DM_SPAM");
        toggle(&mut sel, "MESSAGE_SPAM");
        assert_eq!(sel, ["DM_SPAM", "MESSAGE_SPAM"]);
        toggle(&mut sel, "DM_SPAM");
        assert_eq!(sel, ["MESSAGE_SPAM"]);
    }

    #[test]
    fn article_points_at_the_raid_help_page() {
        assert!(article_url().ends_with("/articles/10989121220631"));
    }
}
