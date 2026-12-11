use gpui::{Context, Pixels, Point, Window};
use phoenix_profile_ui::roles::RolesHost;

use crate::{app::PhoenixApp, model::Id};

impl RolesHost for PhoenixApp {
    fn ui_font() -> &'static str {
        crate::theme::FONT_UI()
    }

    fn role_removable(&self, guild: Id, target: Id, role: &crate::model::Role) -> bool {
        crate::ui::profile::role_removable(self, guild, target, role)
    }

    fn can_manage_roles(&self, guild: Id) -> bool {
        crate::ui::profile::can_manage_roles(self, guild)
    }

    fn member_role_ids(&self, guild: Id, user: Id) -> Vec<Id> {
        crate::ui::profile::member_role_ids(self, guild, user)
    }

    fn guild_roles(&self, guild: Id) -> Option<&[crate::model::Role]> {
        self.roles.get(&guild).map(Vec::as_slice)
    }

    fn add_profile_role(
        &mut self,
        guild: Id,
        user: Id,
        role: &crate::model::Role,
        cx: &mut Context<Self>,
    ) {
        PhoenixApp::add_profile_role(self, guild, user, role, cx)
    }

    fn remove_profile_role(
        &mut self,
        guild: Id,
        user: Id,
        role: &crate::model::Role,
        cx: &mut Context<Self>,
    ) {
        PhoenixApp::remove_profile_role(self, guild, user, role, cx)
    }

    fn open_role_menu(role: Id, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(
            crate::ui::extra_menus::Target::ProfileRole(role),
            pos,
            window,
        )
    }
}
