use gpui::{Context, Div, Pixels, Point, SharedString, Window};
use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
use serde_json::Value;

use crate::{
    app::PhoenixApp,
    commands::state::ModKind,
    model::{Id, Message},
};
pub use phoenix_moderation_ui::mod_view::*;
pub use phoenix_moderation_ui::view::*;

pub fn open(app: &mut PhoenixApp, guild: Id, user: Id, cx: &mut Context<PhoenixApp>) {
    app.people.close_overlays();
    let seq = install(guild, user);
    load(app, guild, user, seq, cx);
    cx.notify();
}

pub fn refresh(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let Some((guild, user, seq)) = begin_refresh() else {
        return;
    };
    load(app, guild, user, seq, cx);
    cx.notify();
}

fn load(app: &mut PhoenixApp, guild: Id, user: Id, seq: u64, cx: &mut Context<PhoenixApp>) {
    let (g, u) = (Snowflake(guild.0), Snowflake(user.0));
    if !app.people.profiles.contains_key(&user) {
        let fut = app.backend.user_profile(user, Some(guild));
        cx.spawn(async move |this, cx| {
            let Ok(p) = fut.await else { return };
            let _ = this.update(cx, |a, cx| {
                a.people.profiles.insert(user, p);
                cx.notify();
            });
        })
        .detach();
    }
    app.admin(
        AdminCall::Member { guild: g, user: u },
        cx,
        move |_, r, cx| {
            update(seq, |d| d.member = Some(r.ok().map(|v| parse_member(&v))));
            cx.notify();
        },
    );
    app.admin(AdminCall::Roles { guild: g }, cx, move |_, r, cx| {
        update(seq, |d| {
            d.roles = Some(r.map(|v| parse_roles(&v)).unwrap_or_default())
        });
        cx.notify();
    });
    app.admin(
        AdminCall::AuditLogTarget {
            guild: g,
            target: u,
            limit: 50,
        },
        cx,
        move |_, r, cx| {
            update(seq, |d| match r {
                Ok(v) => {
                    d.audit = Some(Ok(v
                        .get("audit_log_entries")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default()));
                    d.audit_users = v.get("users").cloned().unwrap_or(Value::Null);
                }
                Err(_) => d.audit = Some(Err(())),
            });
            refreshed();
            cx.notify();
        },
    );
    app.admin(
        AdminCall::MemberSupplemental {
            guild: g,
            users: vec![u],
        },
        cx,
        move |_, r, cx| {
            update(seq, |d| {
                d.join = Some(
                    r.ok()
                        .and_then(|v| parse_supplemental(&v, user))
                        .unwrap_or_default(),
                )
            });
            cx.notify();
        },
    );
    for (i, tab) in [Tab::Messages, Tab::Links, Tab::Media]
        .into_iter()
        .enumerate()
    {
        let fut = app
            .backend
            .search_messages(search_request(guild, user, tab));
        cx.spawn(async move |this, cx| {
            let r = fut.await;
            let _ = this.update(cx, |_, cx| {
                update(seq, |d| {
                    d.counts[i] = Some(r.as_ref().map(|p| p.total).unwrap_or(0));
                    d.recent[i] = Some(r.map(|p| p.messages).unwrap_or_default());
                });
                cx.notify();
            });
        })
        .detach();
    }
}

impl ModViewHost for PhoenixApp {
    fn mod_view_open_tag(
        &mut self,
        guild: Id,
        tag: SharedString,
        badge: Option<SharedString>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tag_popout(guild, tag, badge, at, window, cx);
    }

    fn mod_view_message(&mut self, user: Id, cx: &mut Context<Self>) {
        self.message_user(user, cx);
    }

    fn mod_view_moderate(
        &mut self,
        guild: Id,
        user: Id,
        action: ModAction,
        cx: &mut Context<Self>,
    ) {
        let kind = match action {
            ModAction::Kick => ModKind::Kick,
            ModAction::Ban => ModKind::Ban(crate::ui::inbox::BAN_DEFAULT_DELETE),
            ModAction::Timeout => ModKind::Timeout(crate::ui::inbox::TIMEOUTS[0].1),
            ModAction::RemoveTimeout => ModKind::Timeout(0),
        };
        self.open_moderation(guild, user, kind, cx);
    }

    fn mod_view_role_menu(user: Id, guild: Id, at: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(
            crate::ui::extra_menus::Target::ModViewRoles { user, guild },
            at,
            window,
        );
    }

    fn mod_view_refresh(&mut self, cx: &mut Context<Self>) {
        refresh(self, cx);
    }

    fn mod_view_profile_theme(&self, user: Id) -> Option<(u32, u32)> {
        self.people.profiles.get(&user).and_then(|p| p.theme)
    }

    fn mod_view_history(&self, messages: &[Message], cx: &mut Context<Self>) -> Div {
        crate::ui::search::grouped_results(self, messages, cx)
    }
}
