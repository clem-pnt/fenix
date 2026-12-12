use std::collections::HashMap;

use gpui::{Context, SharedString};

pub use phoenix_modals_ui::reactions::*;

use super::Modal;
use crate::{
    actions::{ActionReply, ActionRequest, MANAGE_MESSAGES, has, with_modal},
    app::PhoenixApp,
    model::{Id, Reaction},
};

fn reactions(app: &PhoenixApp, ch: Id, msg: Id) -> Vec<Reaction> {
    app.messages
        .get(&ch)
        .and_then(|x| x.msgs.iter().find(|m| m.id == msg))
        .map(|m| m.reactions.clone())
        .unwrap_or_default()
}

impl ReactionsHost for PhoenixApp {
    fn message_reactions(&self, channel: Id, msg: Id) -> Vec<Reaction> {
        reactions(self, channel, msg)
    }

    fn can_manage_reactions(&self, guild: Option<Id>) -> bool {
        has(self, guild, crate::actions::ADMINISTRATOR) || has(self, guild, MANAGE_MESSAGES)
    }

    fn reaction_nick(&self, guild: Option<Id>, user: Id) -> Option<SharedString> {
        self.member_nick_in(guild, user)
    }

    fn reaction_tab_label(r: &Reaction) -> String {
        tab_label(r)
    }

    fn select_reaction_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        with_modal(|m| {
            if let Some(Modal::Reactions(r)) = m {
                r.selected = tab;
            }
        });
        self.load_reactors(cx);
        cx.notify();
    }

    fn open_reactor_profile(&mut self, user: Id, cx: &mut Context<Self>) {
        crate::actions::close_modal();
        self.open_profile_modal(user, cx);
    }

    fn remove_reactor(
        &mut self,
        channel: Id,
        msg: Id,
        emoji: &Reaction,
        user: Id,
        cx: &mut Context<Self>,
    ) {
        let em = crate::actions::exec::emoji(emoji);
        let w = crate::actions::guard::GuardedWrite::remove_user_reaction(
            channel.0, msg.0, &em, user.0,
        );
        self.blocked_write(w, cx);
    }
}

impl PhoenixApp {
    pub fn open_reactions(
        &mut self,
        channel: Id,
        msg: Id,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        crate::actions::open_modal(
            Modal::Reactions(Reactions {
                channel,
                msg,
                selected,
                users: HashMap::new(),
                loading: false,
            }),
            None,
        );
        self.load_reactors(cx);
    }

    fn load_reactors(&mut self, cx: &mut Context<Self>) {
        let want = with_modal(|m| match m {
            Some(Modal::Reactions(r)) => Some((
                r.channel,
                r.msg,
                r.selected,
                r.users.keys().copied().collect::<Vec<_>>(),
            )),
            _ => None,
        });
        let Some((ch, msg, sel, have)) = want else {
            return;
        };
        let list = reactions(self, ch, msg);
        let Some(i) = entries(&list).get(sel).copied() else {
            return;
        };
        if have.contains(&i) {
            return;
        }
        with_modal(|m| {
            if let Some(Modal::Reactions(r)) = m {
                r.loading = true;
            }
        });
        let Some(emoji) = list.get(i).cloned() else {
            return;
        };
        self.action(
            ActionRequest::Reactors {
                channel: ch,
                msg,
                emoji,
                burst: false,
            },
            cx,
            move |a, r, cx| {
                let ids = match r {
                    Ok(ActionReply::Users(us)) => {
                        let ids = us.iter().map(|u| u.id).collect();
                        for u in us {
                            a.users.entry(u.id).or_insert(u);
                        }
                        ids
                    }
                    Err(e) => {
                        a.parity_toast(e.0, cx);
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
                with_modal(|m| {
                    if let Some(Modal::Reactions(r)) = m {
                        r.loading = false;
                        r.users.insert(i, ids);
                    }
                });
            },
        );
    }
}

pub fn tab_label(r: &Reaction) -> String {
    if r.emoji_id.is_some() {
        return format!(":{}:", crate::ui::chat::state::reaction_name(&r.emoji));
    }
    match crate::ui::pickers::emoji::index_of(&r.emoji) {
        Some(ix) => format!(
            ":{}:",
            crate::ui::pickers::emoji::shortcode(ix).trim_matches(':')
        ),
        None => r.emoji.to_string(),
    }
}
