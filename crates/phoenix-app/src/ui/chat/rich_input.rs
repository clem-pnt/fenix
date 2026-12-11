pub use phoenix_chat_ui::rich_input::*;

use gpui::{App, Context, Window};

use crate::app::PhoenixApp;

pub fn legacy(app: &PhoenixApp) -> bool {
    app.prefs.synced.flag("legacy-input")
}

pub fn enabled(app: &PhoenixApp) -> bool {
    app.prefs.synced.flag("md-preview") && !legacy(app)
}

fn wanted(app: &PhoenixApp, area: &Area, cx: &App) -> gpui_component::input::InputContent {
    let text = area.read(cx).value().to_string();
    let on = enabled(app);
    if !on {
        return gpui_component::input::InputContent::new(text);
    }
    match app.sel.channel {
        Some(ch) => wanted_content(text, on, &app.resolver_with_sounds(&[], ch)),
        None => wanted_content(text, on, &app.resolver()),
    }
}

fn wanted_rich(app: &PhoenixApp, area: &Area, cx: &App) -> std::rc::Rc<Rich> {
    let base = if enabled(app) {
        markdown_rich(area.read(cx).value().to_string())
    } else {
        empty_rich()
    };
    with_spell(base, &spell_decorations(app, area, cx))
}

fn spell_decorations(
    app: &PhoenixApp,
    area: &Area,
    cx: &App,
) -> std::rc::Rc<Vec<gpui_component::input::TextDecoration>> {
    if !crate::ui::extra_menus::spellcheck_on(app) || !crate::spell::has_dictionaries() {
        return std::rc::Rc::new(Vec::new());
    }
    let (text, caret) = {
        let st = area.read(cx);
        let sel = st.selected_range();
        (st.value().to_string(), sel.is_empty().then_some(sel.start))
    };
    spell_cached(text, caret, &crate::spell::generation, |t, k| {
        crate::spell::misspelled(t, k, cx)
    })
}

pub fn insert_mention(
    app: &mut PhoenixApp,
    raw: String,
    window: &mut Window,
    cx: &mut Context<PhoenixApp>,
) {
    let area = app.composer.clone();
    let text = insertion(app, raw);
    area.update(cx, |s, cx| {
        s.focus(window, cx);
        s.replace(text, window, cx);
    });
    sync_area(app, &area, cx);
}

pub fn insert_at_cursor(
    app: &mut PhoenixApp,
    area: &Area,
    text: String,
    window: &mut Window,
    cx: &mut Context<PhoenixApp>,
) {
    area.update(cx, |s, cx| s.insert(text, window, cx));
    sync_area(app, area, cx);
}

pub fn sync(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let composer = app.composer.clone();
    sync_area(app, &composer, cx);
    if let Some(edit) = app.chat.edit.as_ref().map(|e| e.input.clone()) {
        sync_area(app, &edit, cx);
    }
}

pub fn sync_area(app: &mut PhoenixApp, area: &Area, cx: &mut Context<PhoenixApp>) {
    let want = wanted(app, area, cx);
    let rich = wanted_rich(app, area, cx);
    apply_to_area(area, want, &rich, cx);
}

pub fn needs_sync(app: &PhoenixApp, cx: &App) -> bool {
    area_needs_sync(app, &app.composer, cx)
        || app
            .chat
            .edit
            .as_ref()
            .is_some_and(|e| area_needs_sync(app, &e.input, cx))
}

fn area_needs_sync(app: &PhoenixApp, area: &Area, cx: &App) -> bool {
    let want = wanted(app, area, cx);
    let rich = wanted_rich(app, area, cx);
    area_differs(area, &want, &rich, cx)
}

pub fn plain_text(k: &Kind, app: &PhoenixApp) -> Option<String> {
    Some(match k {
        Kind::User(id) => format!("@{}", app.users.get(&crate::model::Id(*id))?.name),
        Kind::Role(id) => format!(
            "@{}",
            app.roles.values().flatten().find(|r| r.id.0 == *id)?.name
        ),
        Kind::Channel(id) => format!("#{}", app.channels.get(&crate::model::Id(*id))?.name),
        Kind::Game(id) => format!("@{}", crate::ui::game_mention::name(*id)?),
        Kind::Emoji { name, .. } => format!(":{name}:"),
    })
}

pub fn insertion(app: &PhoenixApp, raw: String) -> String {
    insertion_with(enabled(app), raw, |k| plain_text(k, app))
}
