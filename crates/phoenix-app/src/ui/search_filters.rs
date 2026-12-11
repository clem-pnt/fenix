use gpui::{AnyElement, Context, SharedString, Window};

use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

pub use phoenix_search_ui::filters::{
    CalSpec, ChannelCandidate, DateOp, FilterProps, Filters, FiltersModal, OnMonth, UserCandidate,
    add_date, close, close_popover, is_open, show_list,
};

pub type OnDay = phoenix_search_ui::filters::OnDay<PhoenixApp>;

fn users(app: &PhoenixApp) -> Vec<UserCandidate> {
    let mut ids: Vec<Id> = vec![app.me.id];
    if let Some(msgs) = app.sel.channel.and_then(|c| app.messages.get(&c)) {
        ids.extend(msgs.msgs.iter().rev().take(200).map(|m| m.author));
    }
    let nick = |u: Id| {
        app.sel
            .guild
            .and_then(|g| app.members.get(&g))
            .and_then(|ms| ms.iter().find(|m| m.user == u))
            .and_then(|m| m.nick.clone())
    };
    if let Some(g) = app.sel.guild {
        ids.extend(app.members.get(&g).into_iter().flatten().map(|m| m.user));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            continue;
        }
        let Some(u) = (if id == app.me.id {
            Some(&app.me)
        } else {
            app.users.get(&id)
        }) else {
            continue;
        };
        let shown = nick(id).unwrap_or_else(|| {
            if u.display_name.is_empty() {
                u.name.clone()
            } else {
                u.display_name.clone()
            }
        });
        out.push(UserCandidate {
            id,
            name: u.name.to_string(),
            shown,
        });
    }
    out
}

fn channels(app: &PhoenixApp) -> Vec<ChannelCandidate> {
    let Some(g) = app.sel.guild else {
        return Vec::new();
    };
    app.guild_channels
        .get(&g)
        .into_iter()
        .flatten()
        .filter_map(|id| app.channels.get(id))
        .map(|ch| ChannelCandidate {
            kind: ch.kind,
            name: ch.name.clone(),
            icon: crate::ui::sidebar::channel_icon(ch.kind).path(),
            current: Some(ch.id) == app.sel.channel,
        })
        .collect()
}

pub fn props(app: &PhoenixApp) -> FilterProps {
    FilterProps {
        me_name: app.me.name.clone(),
        channel_name: app
            .sel
            .channel
            .and_then(|c| app.channels.get(&c))
            .map(|c| c.name.to_string())
            .unwrap_or_default(),
        users: users(app),
        channels: channels(app),
    }
}

pub(crate) fn user_options(app: &PhoenixApp, q: &str) -> Vec<(Id, String, SharedString)> {
    phoenix_search_ui::filters::user_options(&users(app), q)
}

pub(crate) fn channel_options(app: &PhoenixApp, q: &str) -> Vec<(ChannelKind, SharedString)> {
    phoenix_search_ui::filters::channel_options(&channels(app), q)
        .into_iter()
        .map(|ch| (ch.kind, ch.name))
        .collect()
}

pub fn open(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    phoenix_search_ui::filters::open(&props(app), window, cx);
}

pub fn render(
    app: &PhoenixApp,
    window: &Window,
    cx: &mut Context<PhoenixApp>,
) -> Option<AnyElement> {
    if !is_open(cx) {
        return None;
    }
    let on_apply: phoenix_search_ui::filters::OnApply<PhoenixApp> = std::rc::Rc::new(
        |a: &mut PhoenixApp, t: &str, w: &mut Window, cx: &mut Context<PhoenixApp>| {
            crate::ui::search::append_and_submit(a, t, w, cx)
        },
    );
    phoenix_search_ui::filters::render(app, &props(app), on_apply, window, cx)
}
