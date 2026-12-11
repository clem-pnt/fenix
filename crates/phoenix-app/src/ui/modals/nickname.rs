use gpui::{Context, SharedString};

pub use phoenix_modals_ui::nickname::*;

use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
    model::Id,
    ui::modals::Modal,
};

fn set_state(f: impl FnOnce(&mut Nickname)) {
    with_modal(|m| {
        if let Some(Modal::Nickname(s)) = m {
            f(s);
        }
    });
}

impl PhoenixApp {
    pub fn open_nickname(&mut self, guild: Id, user: Option<Id>, cx: &mut Context<Self>) {
        let who = user.unwrap_or(self.me.id);
        if who == self.me.id {
            self.open_server_profile(guild, cx);
            return;
        }
        let initial = self
            .members
            .get(&guild)
            .and_then(|m| m.iter().find(|m| m.user == who))
            .and_then(|m| m.nick.as_ref())
            .map(|n| n.to_string());
        let placeholder = self
            .users
            .get(&who)
            .map(|u| u.display_name.clone())
            .unwrap_or_default();
        let manage = crate::ui::inbox::has_perm(
            self.backend.guild_permissions(guild),
            crate::actions::MANAGE_NICKNAMES,
        );
        open_modal(
            Modal::Nickname(Nickname::new(
                Target::Member { guild, user: who },
                initial,
                placeholder,
                !manage,
            )),
            None,
        );
        cx.notify();
    }

    pub fn open_friend_nickname(&mut self, user: Id, cx: &mut Context<Self>) {
        let initial = self
            .nav
            .relationship(user)
            .and_then(|r| r.nickname.clone())
            .map(|s| s.to_string());
        let placeholder = self
            .users
            .get(&user)
            .map(|u| u.display_name.clone())
            .unwrap_or_default();
        open_modal(
            Modal::Nickname(Nickname::new(
                Target::Friend { user },
                initial,
                placeholder,
                false,
            )),
            None,
        );
        cx.notify();
    }

    pub fn save_nickname(&mut self, cx: &mut Context<Self>) {
        let Some((target, initial, value, saving, disabled)) = with_modal(|m| match m {
            Some(Modal::Nickname(s)) => Some((
                s.target,
                s.initial.clone(),
                s.input
                    .as_ref()
                    .map(|i| i.read(cx).value().to_string())
                    .unwrap_or_default(),
                s.saving,
                s.disabled,
            )),
            _ => None,
        }) else {
            return;
        };
        if saving {
            return;
        }
        let Some(req) = request(target, initial.as_deref(), &value).filter(|_| !disabled) else {
            close_modal();
            cx.notify();
            return;
        };
        set_state(|s| {
            s.saving = true;
            s.error = None;
        });
        self.action(req, cx, move |a, r, cx| {
            match r {
                Ok(_) => {
                    if let Target::Friend { user } = target
                        && let Some(r) = a.nav.relationships.iter_mut().find(|r| r.user == user)
                    {
                        r.nickname =
                            (!value.trim().is_empty()).then(|| value.trim().to_owned().into());
                    }
                    if let Target::Member { guild, user } = target
                        && let Some(m) = a
                            .members
                            .get_mut(&guild)
                            .and_then(|m| m.iter_mut().find(|m| m.user == user))
                    {
                        m.nick = (!value.trim().is_empty()).then(|| value.trim().to_owned().into());
                    }
                    close_modal();
                }
                Err(e) => match target {
                    Target::Member { .. } => set_state(|s| {
                        s.saving = false;
                        s.error = Some(if e.0.is_empty() {
                            phoenix_i18n::t!("nick.unknown_error")
                        } else {
                            SharedString::from(e.0.clone())
                        });
                    }),
                    Target::Friend { .. } => set_state(|s| s.saving = false),
                },
            }
            cx.notify();
        });
        cx.notify();
    }
}
