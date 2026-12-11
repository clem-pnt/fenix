use std::collections::HashMap;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};

pub use phoenix_modals_ui::reactions::*;

use super::Modal;
use crate::{
    actions::{ActionReply, ActionRequest, MANAGE_MESSAGES, has, with_modal},
    app::PhoenixApp,
    model::{Id, Reaction},
    theme::{c, generated::idx, tok, z},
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

    fn burst_tint(colors: &[SharedString], dark: bool) -> Option<Tint> {
        crate::ui::burst::palette(colors, dark).map(|p| Tint {
            on_bg: p.background_rgba(p.opacity),
            on_border: p.background_rgba(1.1 * p.opacity),
            off_bg: p.background_rgba(0.025),
            off_border: p.background_rgba(0.05),
            text: p.accent_rgba(1.),
        })
    }

    fn burst_header(&self, r: &Reactions, x: &Reaction) -> AnyElement {
        burst_header(r, x)
    }

    fn select_reaction_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        with_modal(|m| {
            if let Some(Modal::Reactions(r)) = m {
                r.selected = tab;
            }
        });
        self.load_reactors(cx);
        play_header(self, cx);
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
        burst: bool,
        user: Id,
        cx: &mut Context<Self>,
    ) {
        let em = crate::actions::exec::emoji(emoji);
        let w = if burst {
            crate::actions::guard::GuardedWrite::remove_user_burst_reaction(
                channel.0, msg.0, &em, user.0,
            )
        } else {
            crate::actions::guard::GuardedWrite::remove_user_reaction(channel.0, msg.0, &em, user.0)
        };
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
        play_header(self, cx);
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
        let Some(emoji) = list.get(i.index).cloned() else {
            return;
        };
        self.action(
            ActionRequest::Reactors {
                channel: ch,
                msg,
                emoji,
                burst: i.burst,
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

fn burst_header(r: &Reactions, x: &Reaction) -> AnyElement {
    let key = crate::ui::burst::Key::new(r.channel, r.msg, &x.emoji, x.emoji_id);
    let playing = crate::ui::burst::playing(&key);
    let hide = playing.is_some()
        || crate::ui::burst::pending(&key)
        || HEADER_WAIT.with(|w| w.borrow().contains(&key));
    div()
        .relative()
        .py(z(32.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(z(32.))
                .mb(z(8.))
                .children(playing.map(|(img, at)| crate::ui::burst::overlay(img, at, 32.)))
                .child(
                    div()
                        .when(hide, |d| d.opacity(0.))
                        .child(crate::media::emoji::emoji_element(&x.emoji, 32.)),
                ),
        )
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(tab_label(x)),
        )
        .into_any_element()
}

thread_local! {
    static HEADER_WAIT: std::cell::RefCell<std::collections::HashSet<crate::ui::burst::Key>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

pub fn play_header(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let want = with_modal(|m| match m {
        Some(Modal::Reactions(r)) => Some((r.channel, r.msg, r.selected)),
        _ => None,
    });
    let Some((ch, msg, sel)) = want else { return };
    let list = reactions(app, ch, msg);
    let Some(e) = entries(&list).get(sel).copied().filter(|e| e.burst) else {
        return;
    };
    let Some(x) = list.get(e.index).cloned() else {
        return;
    };
    let key = crate::ui::burst::Key::new(ch, msg, &x.emoji, x.emoji_id);
    HEADER_WAIT.with(|w| w.borrow_mut().insert(key.clone()));
    cx.spawn(async move |this, cx| {
        let (token, id) = (x.emoji.to_string(), x.emoji_id);
        let color = cx
            .background_executor()
            .spawn(async move { crate::ui::burst::emoji_color(&token, id) })
            .await;
        HEADER_WAIT.with(|w| w.borrow_mut().remove(&key));
        let _ = this.update(cx, |_, cx| {
            if let Some(accent) = color {
                crate::ui::burst::play(
                    crate::ui::burst::Play {
                        channel: ch,
                        msg,
                        token: &x.emoji,
                        emoji_id: x.emoji_id,
                        accent,
                        kind: crate::ui::burst::Kind::External,
                    },
                    cx,
                );
            }
            cx.notify();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_tooltips_use_the_emoji_name() {
        let custom = Reaction {
            emoji: "<:blob:42>".into(),
            count: 1,
            me: false,
            emoji_id: Some(Id(42)),
            ..Default::default()
        };
        assert_eq!(tab_label(&custom), ":blob:");
        let unicode = Reaction {
            emoji: "👍".into(),
            count: 2,
            me: false,
            emoji_id: None,
            ..Default::default()
        };
        assert!(tab_label(&unicode).starts_with(':'));
    }
}
