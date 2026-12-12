use std::time::Instant;

use gpui::{Context, SharedString};

use crate::{
    app::PhoenixApp,
    model::Id,
    ui::rail_dnd::{self, RailDrop, RailNode},
};

pub use phoenix_nav_ui::rail::*;
pub use phoenix_nav_ui::rail_model::*;
pub use phoenix_nav_ui::rail_view::render;

impl RailSource for PhoenixApp {
    fn guild_channel_ids(&self, guild: Id) -> Option<&[Id]> {
        self.guild_channels.get(&guild).map(Vec::as_slice)
    }

    fn rail_dm_ids(&self) -> &[Id] {
        &self.dms
    }

    fn call_users(&self, dm: Id) -> &[Id] {
        self.parity
            .call_users
            .get(&dm)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

pub(crate) fn on_home_click(a: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let now = Instant::now();
    let (next, fire) = discodo_click(DISCODO.get(), now);
    DISCODO.set(next);
    if fire {
        let on = !a.prefs.local.flag(DISCODO_KEY, false);
        a.prefs.local.ui.insert(DISCODO_KEY.into(), u64::from(on));
        a.prefs.local.save();
        crate::sounds::play(if on { "reconnect" } else { "user_leave" }, 1.);
        DISCODO_SHOWN.set(Some(now));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DISCODO_LABEL).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    a.select_guild(None, cx);
}

pub(crate) fn home_label(app: &PhoenixApp) -> SharedString {
    match DISCODO_SHOWN.get() {
        Some(t) if t.elapsed() < DISCODO_LABEL => {
            if app.prefs.local.flag(DISCODO_KEY, false) {
                crate::t!("home.discodo_on")
            } else {
                crate::t!("home.discodo_off")
            }
        }
        _ => crate::t!("dm.title"),
    }
}

impl PhoenixApp {
    pub fn drop_on_rail(&mut self, src: RailNode, at: Option<RailDrop>, cx: &mut Context<Self>) {
        cx.notify();
        let Some(at) = at else { return };
        let all: Vec<Id> = self.guilds.iter().map(|g| g.id).collect();
        let mut entries = rail_dnd::normalize(&self.nav.folders, &all);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let id = rail_dnd::fresh_folder_id(&entries, seed);
        if !rail_dnd::apply_drop(&mut entries, src, at, id) {
            return;
        }
        let prev = std::mem::replace(&mut self.nav.folders, entries);
        let folders = crate::ui::inbox::folder_tree(self);
        self.action(
            crate::actions::ActionRequest::SaveFolders(folders),
            cx,
            move |a, r, cx| {
                if let Err(e) = r {
                    a.nav.folders = prev;
                    a.parity_toast(crate::t!("inbox.order_failed", e = e.0).to_string(), cx);
                    cx.notify();
                }
            },
        );
    }
}
