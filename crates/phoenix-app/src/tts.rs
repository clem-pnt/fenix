use std::sync::Mutex;

use gpui::Context;

use crate::{
    app::PhoenixApp,
    model::{Id, Message},
};

pub use phoenix_desktop::tts::*;

fn author_name(app: &PhoenixApp, m: &Message, guild: Option<Id>) -> String {
    m.author_nick
        .clone()
        .or_else(|| app.member_nick_in(guild, m.author))
        .or_else(|| app.users.get(&m.author).map(|u| u.display_name.clone()))
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn reply_name(app: &PhoenixApp, m: &Message, guild: Option<Id>) -> Option<String> {
    let (uid, nick, _) = m.reply_preview.as_ref()?;
    nick.clone()
        .or_else(|| app.member_nick_in(guild, *uid))
        .or_else(|| app.users.get(uid).map(|u| u.display_name.clone()))
        .map(|s| s.to_string())
}

fn in_view(app: &PhoenixApp, channel: Id) -> bool {
    app.sel.channel == Some(channel)
        || app
            .chat
            .thread
            .as_ref()
            .is_some_and(|t| t.thread.id == channel)
}

pub fn on_message(app: &PhoenixApp, m: &Message) {
    if crate::ui::chat::pending::is_local(m) {
        return;
    }
    let ch = m.channel;
    let Some(guild) = app
        .channels
        .get(&ch)
        .or_else(|| app.nav.find_thread(ch))
        .map(|c| c.guild)
    else {
        return;
    };
    let gate = Gate {
        enable_tts: app.prefs.synced.flag("tts"),
        read_all: app.prefs.local.pick("read-all", 2),
        in_view: in_view(app, ch),
        own: m.author == app.me.id,
        tts_flag: m.tts,
        self_deaf: app.vc.deafened,
        blocked: app.nav.is_blocked(m.author) || app.nav.is_ignored(m.author),
        muted: false,
    };
    if !should_speak(gate) {
        return;
    }
    if guild.is_some()
        && app
            .backend
            .notify_prefs()
            .is_some_and(|p| p.is_channel_muted(guild.map(|g| g.0), ch.0))
    {
        return;
    }
    if seen(m.id) {
        return;
    }
    let r = app.resolver_with_sounds(&[], ch);
    let text = utterance(
        &m.content,
        &author_name(app, m, guild),
        reply_name(app, m, guild).as_deref(),
        &r,
    );
    speak(shorten(&text, Some(MAX_INCOMING)), false, Some((ch, m.id)));
}

pub fn speak_message(app: &PhoenixApp, channel: Id, msg: Id) {
    let Some(m) = app
        .messages
        .get(&channel)
        .and_then(|e| e.index_of(msg).map(|i| e.msgs[i].clone()))
    else {
        return;
    };
    let guild = app
        .channels
        .get(&channel)
        .or_else(|| app.nav.find_thread(channel))
        .and_then(|c| c.guild);
    let r = app.resolver_with_sounds(&[], channel);
    let text = utterance(
        &m.content,
        &author_name(app, &m, guild),
        reply_name(app, &m, guild).as_deref(),
        &r,
    );
    speak(shorten(&text, None), true, Some((channel, msg)));
}

pub fn toggle_message(app: &mut PhoenixApp, channel: Id, msg: Id, cx: &mut Context<PhoenixApp>) {
    if speaking(channel, msg) {
        stop();
    } else {
        speak_message(app, channel, msg);
    }
    cx.notify();
}

static DEAF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static VIEW: Mutex<Option<Option<Id>>> = Mutex::new(None);

pub fn sync(app: &PhoenixApp) {
    let deaf = app.vc.deafened;
    if DEAF.swap(deaf, std::sync::atomic::Ordering::Relaxed) != deaf && deaf {
        stop();
    }
    let view = app.sel.channel;
    let changed = VIEW
        .lock()
        .is_ok_and(|mut v| v.replace(view).is_some_and(|old| old != view));
    if changed {
        on_channel_select(view);
    }
}

pub fn can_use_command(app: &PhoenixApp, channel: Id) -> bool {
    let guild = app
        .channels
        .get(&channel)
        .or_else(|| app.nav.find_thread(channel))
        .and_then(|c| c.guild);
    guild.is_some()
        && app.prefs.synced.flag("tts")
        && crate::actions::has(app, guild, SEND_TTS_MESSAGES)
}
