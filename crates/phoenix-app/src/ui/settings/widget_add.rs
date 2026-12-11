use gpui::Context;

use crate::app::PhoenixApp;

pub use phoenix_settings_ui::widget_add::*;

pub fn add_draft(
    a: &mut PhoenixApp,
    kind: &'static str,
    key: &'static str,
    cx: &mut Context<PhoenixApp>,
) {
    close();
    let Some(e) = a.settings.as_mut().and_then(|s| s.profile.as_mut()) else {
        return;
    };
    e.game_drafts
        .insert(0, super::game_draft::GameDraft::new(kind, key));
    let ids =
        super::game_draft::suggestion_ids(&e.recent.iter().map(|g| g.app_id).collect::<Vec<_>>());
    super::game_draft::load_suggestions(a, ids, cx);
    a.parity_toast(crate::t!("pe.widget_added"), cx);
}
