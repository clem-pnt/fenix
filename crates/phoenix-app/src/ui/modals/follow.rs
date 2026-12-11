use gpui::{Context, SharedString, Window};

pub use phoenix_modals_ui::follow::*;

use super::Modal;
use crate::{
    actions::{open_modal, with_modal},
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

const MANAGE_WEBHOOKS: u64 = 1 << 29;

impl FollowHost for PhoenixApp {
    fn with_follow(f: &mut dyn FnMut(&mut State)) {
        edit(f);
    }

    fn follow_destinations(&self) -> Vec<Destination> {
        destinations(self)
    }

    fn channel_nsfw(&self, channel: Id) -> bool {
        self.nav.extras.get(&channel).is_some_and(|e| e.nsfw)
    }

    fn submit_follow(&mut self, cx: &mut Context<Self>) {
        submit(self, cx);
    }
}

pub fn open(channel: Id, window: &mut Window) {
    let (guild, target) = last_destination().map_or((None, None), |(g, c)| (Some(g), Some(c)));
    open_modal(
        Modal::Follow(State {
            channel,
            guild,
            target,
            open: None,
            error: None,
            submitting: false,
        }),
        Some(window),
    );
}

fn destination_file() -> Option<std::path::PathBuf> {
    crate::paths::config_file("follow-destination.txt")
}

pub fn last_destination() -> Option<(Id, Id)> {
    parse_destination(&std::fs::read_to_string(destination_file()?).ok()?)
}

fn remember_destination(guild: Id, channel: Id) {
    if last_destination() == Some((guild, channel)) {
        return;
    }
    if let Some(p) = destination_file() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, format!("{} {}\n", guild.0, channel.0));
    }
}

pub fn can_webhook(app: &PhoenixApp, channel: &crate::model::Channel) -> bool {
    let perms = app
        .backend
        .channel_permissions(channel.id)
        .or_else(|| channel.guild.map(|g| app.backend.guild_permissions(g)))
        .unwrap_or(0);
    crate::ui::inbox::has_perm(perms, MANAGE_WEBHOOKS)
}

pub fn destinations(app: &PhoenixApp) -> Vec<Destination> {
    app.guilds
        .iter()
        .filter_map(|g| {
            let channels: Vec<(Id, SharedString)> = app
                .guild_channels
                .get(&g.id)
                .into_iter()
                .flatten()
                .filter_map(|id| app.channels.get(id))
                .filter(|ch| ch.kind == ChannelKind::Text && can_webhook(app, ch))
                .map(|ch| (ch.id, ch.name.clone()))
                .collect();
            (!channels.is_empty()).then(|| Destination {
                guild: g.id,
                name: g.name.clone(),
                icon: g.icon.clone(),
                channels,
            })
        })
        .collect()
}

fn edit(f: impl FnOnce(&mut State)) {
    with_modal(|m| {
        if let Some(Modal::Follow(s)) = m {
            f(s);
        }
    });
}

pub fn submit(a: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let mut call = None;
    edit(|s| {
        if let Some(t) = s.target {
            s.submitting = true;
            s.error = None;
            call = Some(follow_call(s.channel, t));
        }
    });
    let Some(call) = call else { return };
    let dest = with_modal(|m| match m {
        Some(Modal::Follow(s)) => s.guild.zip(s.target),
        _ => None,
    });
    a.admin(call, cx, move |_, r, cx| {
        match r {
            Ok(_) => {
                if let Some((g, c)) = dest {
                    remember_destination(g, c);
                }
                open_success();
            }
            Err(e) => edit(|s| {
                s.submitting = false;
                s.error = Some(if e.contains(TOO_MANY_WEBHOOKS) {
                    crate::t!("follow.too_many_webhooks")
                } else {
                    crate::t!("follow.failed")
                });
            }),
        }
        cx.notify();
    });
}

pub fn open_success() {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    super::simple(
        (seed % SUCCESS_LINES, (seed / SUCCESS_LINES) % 3),
        |_, (line, art), cx| success(*line, *art, cx),
    )
    .open(None);
}
