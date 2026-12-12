use gpui::{ClipboardItem, Context};
use phoenix_backend::state::lists::SidebarRow;
use phoenix_backend::state::side::SideState;
use phoenix_model::{Channel, ChannelKind, Id};

use crate::deeplink::route::DeepLinkHost;
use crate::keymap;
use crate::shortcuts::{cycle, rail_order, seek};

pub trait ShortcutNavHost: DeepLinkHost {
    fn nav_channel(&self, id: Id) -> Option<&Channel>;
    fn nav_dms(&self) -> &[Id];
    fn nav_guild_ids(&self) -> Vec<Id>;
    fn nav_folders(&self) -> Vec<Vec<Id>>;
    fn nav_guild_channels(&self, guild: Id) -> &[Id];
    fn nav_sidebar_rows(&self) -> &[SidebarRow] {
        &self.sidebar_lists().sidebar_rows
    }
    fn nav_side(&self) -> &SideState;
    fn nav_side_mut(&mut self) -> &mut SideState;
    fn nav_rebuild_sidebar(&mut self);
    fn nav_save_prefs(&mut self);
}

fn texty(kind: ChannelKind) -> bool {
    !matches!(
        kind,
        ChannelKind::Voice | ChannelKind::Stage | ChannelKind::Category
    )
}

pub fn channels<H: ShortcutNavHost>(app: &H) -> Vec<Id> {
    let Some(g) = app.sel().guild else {
        return app.nav_dms().to_vec();
    };
    let ok = |id: &Id| {
        app.nav_channel(*id).is_some_and(|c| {
            c.guild == Some(g) && (texty(c.kind) || app.vc().voice_channel == Some(*id))
        })
    };
    let rows: Vec<Id> = app
        .nav_sidebar_rows()
        .iter()
        .filter_map(|r| match r {
            SidebarRow::Channel(id) | SidebarRow::Thread(id) => Some(*id),
            _ => None,
        })
        .filter(ok)
        .collect();
    if rows.is_empty() {
        app.nav_guild_channels(g)
            .iter()
            .copied()
            .filter(ok)
            .collect()
    } else {
        rows
    }
}

pub fn rail<H: ShortcutNavHost>(app: &H) -> Vec<Option<Id>> {
    rail_order(&app.nav_guild_ids(), &app.nav_folders())
}

pub fn all_channels<H: ShortcutNavHost>(app: &H) -> Vec<Id> {
    let mut out = Vec::new();
    for g in rail(app) {
        match g {
            _ if g == app.sel().guild => out.extend(channels(app)),
            None => out.extend(app.nav_dms().iter().copied()),
            Some(g) => out.extend(
                app.nav_guild_channels(g)
                    .iter()
                    .copied()
                    .filter(|id| app.nav_channel(*id).is_some_and(|c| texty(c.kind))),
            ),
        }
    }
    out
}

pub fn goto_channel<H: ShortcutNavHost>(app: &mut H, id: Id, cx: &mut Context<H>) {
    app.open_channel_chat(id, cx);
    cx.notify();
}

pub fn step_channel<H: ShortcutNavHost>(app: &mut H, step: i32, cx: &mut Context<H>) {
    if let Some(id) = cycle(&channels(app), app.sel().channel, step) {
        goto_channel(app, id, cx);
    }
}

pub fn step_unread<H: ShortcutNavHost>(
    app: &mut H,
    step: i32,
    mentions_only: bool,
    cx: &mut Context<H>,
) {
    let list = all_channels(app);
    let pred = |id: Id| {
        app.nav_channel(id).is_some_and(|c| {
            if mentions_only {
                c.mentions > 0
            } else {
                (c.unread && !c.muted) || c.mentions > 0
            }
        })
    };
    if let Some(id) = seek(&list, app.sel().channel, step, pred) {
        goto_channel(app, id, cx);
    }
}

pub fn step_guild<H: ShortcutNavHost>(app: &mut H, step: i32, cx: &mut Context<H>) {
    if let Some(g) = cycle(&rail(app), Some(app.sel().guild), step) {
        app.select_guild(g, cx);
    }
}

pub fn toggle_last_guild<H: ShortcutNavHost>(app: &mut H, cx: &mut Context<H>) {
    let target = match app.sel().guild {
        Some(g) => {
            keymap::set_last_guild(g);
            None
        }
        None => match keymap::last_guild() {
            Some(g) => Some(g),
            None => return,
        },
    };
    app.select_guild(target, cx);
}

pub fn history_step<H: ShortcutNavHost>(app: &mut H, back: bool, cx: &mut Context<H>) {
    let to = keymap::history_step(back);
    if let Some(id) = to.filter(|id| app.has_channel(*id)) {
        goto_channel(app, id, cx);
    }
}

pub fn copy_channel_link<H: ShortcutNavHost>(app: &H, cx: &mut Context<H>) {
    let Some(ch) = app.sel().channel else { return };
    let guild = app
        .nav_channel(ch)
        .and_then(|c| c.guild)
        .map_or("@me".to_string(), |g| g.0.to_string());
    cx.write_to_clipboard(ClipboardItem::new_string(format!(
        "{}/channels/{guild}/{}",
        phoenix_api::instance::base(),
        ch.0
    )));
}

pub fn toggle_all_categories<H: ShortcutNavHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(g) = app.sel().guild else { return };
    let cats: Vec<Id> = app
        .nav_guild_channels(g)
        .iter()
        .copied()
        .filter(|c| {
            app.nav_channel(*c)
                .is_some_and(|c| c.kind == ChannelKind::Category)
        })
        .collect();
    if crate::shortcuts::collapse_all_target(&cats, &app.nav_side().collapsed) {
        app.nav_side_mut().collapsed.extend(cats);
    } else {
        for c in &cats {
            app.nav_side_mut().collapsed.remove(c);
        }
    }
    app.nav_rebuild_sidebar();
    app.nav_save_prefs();
    cx.notify();
}

pub fn jump_to_voice_guild<H: ShortcutNavHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(v) = app.vc().voice_channel else {
        return;
    };
    let guild = app.nav_channel(v).and_then(|c| c.guild);
    if app.sel().guild != guild || app.nav_side().favorites_view {
        app.select_guild(guild, cx);
    }
    if let Some(ix) = app
        .nav_sidebar_rows()
        .iter()
        .position(|r| matches!(r, SidebarRow::Channel(id) if *id == v))
    {
        app.sidebar_lists()
            .sidebar_list
            .scroll_to_reveal_item(ix + 1);
    }
    cx.notify();
}
