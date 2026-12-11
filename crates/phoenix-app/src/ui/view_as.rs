use gpui::Context;

pub use phoenix_server_pages_ui::view_as::*;

use crate::{app::PhoenixApp, model::Id};

pub fn start(app: &mut PhoenixApp, guild: Id, role: Id, cx: &mut Context<PhoenixApp>) {
    let roles = if role == guild {
        Vec::new()
    } else {
        vec![role]
    };
    set(Some(ViewAs {
        guild,
        roles,
        picker: false,
    }));
    crate::actions::close_modal();
    if app.sel.guild != Some(guild) {
        app.select_guild(Some(guild), cx);
    }
    app.rebuild_sidebar();
    cx.notify();
}

impl ViewAsHost for PhoenixApp {
    fn view_as_roles(&self, guild: Id) -> &[crate::model::Role] {
        self.roles
            .get(&guild)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn roles_section() -> usize {
        crate::ui::modals::server_settings::section_index("menu.gs.roles")
    }

    fn notice_height() -> f32 {
        crate::streamer::NOTICE_H
    }
}
