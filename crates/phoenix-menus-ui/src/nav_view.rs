use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{App, Context, Entity, Pixels, Point, SharedString, Window};
use phoenix_backend::backend::Backend;
use phoenix_backend::types::home::NavRequest;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id};
use phoenix_ui_kit::context_menu::MenuItem;

use crate::nav::{DURATIONS, FORUM_POSTS};

pub trait NavMenusHost: AppHost + phoenix_home_ui::host::FriendsHost {
    fn set_nav_mute(
        &mut self,
        guild: Option<Id>,
        channel: Option<Id>,
        muted: bool,
        secs: Option<u32>,
        cx: &mut Context<Self>,
    );
    fn nav_notify_level(
        &mut self,
        guild: Option<Id>,
        channel: Option<Id>,
        level: u8,
        cx: &mut Context<Self>,
    ) {
        self.nav_request(
            NavRequest::NotifyLevel {
                guild,
                channel,
                level,
            },
            cx,
            |_, _, _| {},
        )
    }
    fn nav_guild_notify(&mut self, guild: Id, fields: serde_json::Value, cx: &mut Context<Self>) {
        self.nav_request(NavRequest::GuildNotify { guild, fields }, cx, |_, _, _| {})
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Channel(Id),
    ChannelBell(Id),
    InboxBell(Id),
    Thread(Id),
    Guild(Id),
    Folder(u64),
    Favorites,
    FavoritesAdd,
    RtcChannel(Id),
    ChannelHeader(Id),
    SidebarBlank(Id),
}

type Scope = (Option<Id>, Option<Id>);

thread_local! {
    static OPEN: RefCell<Option<(Target, Point<Pixels>)>> = const { RefCell::new(None) };
    static MUTED_GUILDS: RefCell<HashMap<Id, bool>> = RefCell::new(HashMap::new());
    static LEVELS: RefCell<HashMap<Scope, u8>> = RefCell::new(HashMap::new());
    static GUILD_FLAGS: RefCell<HashMap<(Id, usize), bool>> = RefCell::new(HashMap::new());
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn open(target: Target, pos: Point<Pixels>, window: &mut Window) {
    OPEN.with(|o| *o.borrow_mut() = Some((target, pos)));
    window.refresh();
}

pub fn toggle_bell(channel: Id, pos: Point<Pixels>, window: &mut Window) {
    toggle(Target::ChannelBell(channel), pos, window);
}

pub fn toggle_inbox_bell(channel: Id, pos: Point<Pixels>, window: &mut Window) {
    toggle(Target::InboxBell(channel), pos, window);
}

fn toggle(target: Target, pos: Point<Pixels>, window: &mut Window) {
    OPEN.with(|o| {
        let mut cur = o.borrow_mut();
        if cur.is_some_and(|(t, _)| t == target) {
            *cur = None;
        } else {
            *cur = Some((target, pos));
        }
    });
    window.refresh();
}

pub fn is_inbox_bell_open(channel: Id) -> bool {
    OPEN.with(|o| matches!(*o.borrow(), Some((Target::InboxBell(c), _)) if c == channel))
}

pub fn any_inbox_bell_open() -> bool {
    OPEN.with(|o| matches!(*o.borrow(), Some((Target::InboxBell(_), _))))
}

pub fn close_bell() -> bool {
    OPEN.with(|o| {
        let mut cur = o.borrow_mut();
        if matches!(
            *cur,
            Some((Target::ChannelBell(_) | Target::InboxBell(_), _))
        ) {
            *cur = None;
            true
        } else {
            false
        }
    })
}

pub fn is_bell_open() -> bool {
    OPEN.with(|o| matches!(*o.borrow(), Some((Target::ChannelBell(_), _))))
}

fn mute_end<H: NavMenusHost>(app: &H, guild: Option<Id>, channel: Option<Id>) -> Option<i64> {
    let p = app.backend().notify_prefs()?;
    let g = p.guilds.get(&guild.map_or(0, |g| g.0))?;
    let until = match channel {
        Some(ch) => g.channels.get(&ch.0)?.until,
        None => g.until,
    }?;
    (until > chrono::Utc::now().timestamp_millis()).then_some(until)
}

pub fn mute_item<H: NavMenusHost>(
    app: &H,
    e: &Entity<H>,
    label: SharedString,
    unmute: SharedString,
    muted: bool,
    guild: Option<Id>,
    channel: Option<Id>,
) -> MenuItem {
    if muted {
        let e = e.clone();
        let item = MenuItem::action(unmute, None, move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| a.set_nav_mute(guild, channel, false, None, cx))
        });
        return match mute_end(app, guild, channel)
            .and_then(phoenix_forum_ui::thread_menu::muted_until)
        {
            Some(sub) => item.with_subtext(sub),
            None => item,
        };
    }
    let items = DURATIONS
        .iter()
        .map(|&(l, secs)| {
            let e = e.clone();
            MenuItem::action(t!(l), None, move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| a.set_nav_mute(guild, channel, true, secs, cx))
            })
        })
        .collect();
    let mut item = MenuItem::submenu(label, items);
    if let MenuItem::Submenu { on_click, .. } = &mut item {
        let e = e.clone();
        *on_click = Some(Rc::new(move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| a.set_nav_mute(guild, channel, true, None, cx))
        }));
    }
    item
}

fn level_code(l: phoenix_backend::types::notify_prefs::Level) -> u8 {
    use phoenix_backend::types::notify_prefs::Level::*;
    match l {
        All => 0,
        Mentions => 1,
        Nothing => 2,
        Inherit => 3,
    }
}

fn stored_level<H: NavMenusHost>(app: &H, guild: Option<Id>, channel: Option<Id>) -> Option<u8> {
    let p = app.backend().notify_prefs()?;
    let g = guild.map(|g| g.0);
    Some(match channel {
        Some(ch) => p
            .guilds
            .get(&g.unwrap_or(0))?
            .channels
            .get(&ch.0)
            .map_or(3, |c| level_code(c.level)),
        None => level_code(p.guild(g).level),
    })
}

pub fn forget_local_guild_mute(g: Id) {
    MUTED_GUILDS.with(|m| m.borrow_mut().remove(&g));
}

pub fn guild_muted<H: NavMenusHost>(app: &H, g: Id) -> bool {
    MUTED_GUILDS
        .with(|m| m.borrow().get(&g).copied())
        .unwrap_or_else(|| {
            app.backend()
                .notify_prefs()
                .is_some_and(|p| p.is_guild_muted(Some(g.0)))
        })
}

pub fn notify_radios<H: NavMenusHost>(
    app: &H,
    e: &Entity<H>,
    guild: Option<Id>,
    channel: Option<Id>,
) -> Vec<MenuItem> {
    let default = if channel.is_some() { 3 } else { 0 };
    let cur = LEVELS
        .with(|l| l.borrow().get(&(guild, channel)).copied())
        .or_else(|| stored_level(app, guild, channel))
        .unwrap_or(default);
    let stage = channel
        .and_then(|c| app.channel(c))
        .is_some_and(|c| c.kind == ChannelKind::Stage);
    let mut opts: Vec<(&str, u8)> = if stage {
        vec![("menu.notify.stage_all", 1), ("menu.notify.nothing", 2)]
    } else {
        vec![
            ("menu.notify.all", 0),
            ("menu.notify.mentions", 1),
            ("menu.notify.nothing", 2),
        ]
    };
    if let Some(ch) = channel {
        let in_category = app.channel(ch).and_then(|c| c.parent).is_some();
        opts.insert(
            0,
            (
                if in_category {
                    "menu.notify.default_category"
                } else {
                    "menu.notify.default"
                },
                3,
            ),
        );
    }
    let parent = channel.and_then(|c| app.channel(c)).and_then(|c| c.parent);
    let inherited = level_label(app, guild, parent);
    opts.into_iter()
        .map(|(l, lv)| {
            let e = e.clone();
            let item = MenuItem::radio(t!(l), cur == lv, move |_, _, cx: &mut App| {
                LEVELS.with(|m| m.borrow_mut().insert((guild, channel), lv));
                e.update(cx, |a, cx| a.nav_notify_level(guild, channel, lv, cx))
            });
            if lv == 3 {
                item.with_subtext(inherited.clone())
            } else {
                item
            }
        })
        .collect()
}

pub fn level_label<H: NavMenusHost>(
    app: &H,
    guild: Option<Id>,
    channel: Option<Id>,
) -> SharedString {
    let level = |c: Option<Id>| {
        LEVELS
            .with(|l| l.borrow().get(&(guild, c)).copied())
            .or_else(|| stored_level(app, guild, c))
    };
    let parent = channel.and_then(|c| app.channel(c)).and_then(|c| c.parent);
    let lv = [channel, parent]
        .into_iter()
        .flatten()
        .map(|c| level(Some(c)))
        .find_map(|l| l.filter(|l| *l != 3))
        .or_else(|| level(None))
        .unwrap_or(0);
    t!(match lv {
        0 => "menu.notify.all",
        2 => "menu.notify.nothing",
        _ => "menu.notify.mentions",
    })
}

pub fn forum_posts_item<H: NavMenusHost>(app: &H, e: &Entity<H>, g: Id, ch: Id) -> MenuItem {
    let parent = app.channel(ch).and_then(|c| c.parent).map(|p| p.0);
    let prefs = app.backend().notify_prefs();
    let flags = prefs
        .as_ref()
        .and_then(|p| p.guilds.get(&g.0))
        .and_then(|gp| gp.channels.get(&ch.0))
        .map_or(0, |c| c.flags);
    let stored = prefs
        .as_ref()
        .is_some_and(|p| p.new_forum_threads_created(Some(g.0), ch.0, parent));
    let on = GUILD_FLAGS
        .with(|f| f.borrow().get(&(ch, FORUM_POSTS)).copied())
        .unwrap_or(stored);
    let e = e.clone();
    MenuItem::check(
        t!("menu.notify.new_posts"),
        on,
        move |_, _, cx: &mut App| {
            use phoenix_backend::types::notify_prefs::{
                NEW_FORUM_THREADS_OFF, NEW_FORUM_THREADS_ON,
            };
            let (set, clear) = if on {
                (NEW_FORUM_THREADS_OFF, NEW_FORUM_THREADS_ON)
            } else {
                (NEW_FORUM_THREADS_ON, NEW_FORUM_THREADS_OFF)
            };
            GUILD_FLAGS.with(|f| f.borrow_mut().insert((ch, FORUM_POSTS), !on));
            let fields = serde_json::json!({ "channel_overrides": { ch.0.to_string(): { "flags": (flags & !clear) | set } } });
            e.update(cx, |a, cx| a.nav_guild_notify(g, fields, cx))
        },
    )
}

fn guild_flag_item<H: NavMenusHost>(e: &Entity<H>, g: Id, i: usize, on: bool) -> MenuItem {
    let on = GUILD_FLAGS
        .with(|f| f.borrow().get(&(g, i)).copied())
        .unwrap_or(on);
    let e = e.clone();
    MenuItem::check(
        t!(phoenix_modals_ui::guild_notify::FLAGS[i].0),
        on,
        move |_, _, cx: &mut App| {
            let Some(fields) = phoenix_modals_ui::guild_notify::flag_fields(i, !on) else {
                return;
            };
            GUILD_FLAGS.with(|f| f.borrow_mut().insert((g, i), !on));
            e.update(cx, |a, cx| a.nav_guild_notify(g, fields, cx))
        },
    )
}

pub fn guild_notify_items<H: NavMenusHost>(app: &H, e: &Entity<H>, g: Id) -> Vec<MenuItem> {
    let p = app
        .backend()
        .notify_prefs()
        .map(|p| p.guild(Some(g.0)))
        .unwrap_or_default();
    let mut items = notify_radios(app, e, Some(g), None);
    items.push(MenuItem::Separator);
    for (i, on) in [
        (2, p.suppress_everyone),
        (3, p.suppress_roles),
        (4, p.highlights_off),
        (5, p.mute_events),
    ] {
        items.push(guild_flag_item(e, g, i, on));
    }
    items.push(MenuItem::Separator);
    items.push(guild_flag_item(e, g, 6, p.mobile_push));
    items
}

pub fn opened() -> Option<(Target, Point<Pixels>)> {
    OPEN.with(|o| *o.borrow())
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
}

pub fn remember_guild_mute(g: Id, muted: bool) {
    MUTED_GUILDS.with(|m| m.borrow_mut().insert(g, muted));
}
