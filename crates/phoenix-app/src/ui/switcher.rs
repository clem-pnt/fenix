use std::collections::HashMap;

use gpui::{AppContext as _, Context, IntoElement, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

use crate::{app::PhoenixApp, model::Id};

pub use phoenix_nav_ui::switcher::*;

pub struct Switcher {
    pub input: gpui::Entity<InputState>,
    pub results: Vec<Row>,
    pub selected: usize,
    pub _sub: Subscription,
}

pub fn visit(app: &mut PhoenixApp, id: Id) {
    let h = &mut app.nav.switcher_history;
    h.retain(|x| *x != id);
    h.insert(0, id);
    h.truncate(HISTORY);
}

pub use phoenix_nav_ui::switcher_rank::{Boost, SwitcherSource, compute_with};

impl SwitcherSource for PhoenixApp {
    fn me(&self) -> Id {
        self.me.id
    }
    fn users(&self) -> &HashMap<Id, crate::model::User> {
        &self.users
    }
    fn guilds(&self) -> &[crate::model::Guild] {
        &self.guilds
    }
    fn channels(&self) -> &HashMap<Id, crate::model::Channel> {
        &self.channels
    }
    fn guild_channels(&self) -> &HashMap<Id, Vec<Id>> {
        &self.guild_channels
    }
    fn dms(&self) -> &[Id] {
        &self.dms
    }
    fn members(&self) -> &HashMap<Id, Vec<crate::model::Member>> {
        &self.members
    }
    fn nav(&self) -> &crate::ui::home::data::NavState {
        &self.nav
    }
    fn sel_guild(&self) -> Option<Id> {
        self.sel.guild
    }
    fn sel_channel(&self) -> Option<Id> {
        self.sel.channel
    }
    fn recent_authors(&self, channel: Id) -> Box<dyn Iterator<Item = Id> + '_> {
        Box::new(
            self.messages
                .get(&channel)
                .into_iter()
                .flat_map(|m| m.msgs.iter().rev().map(|m| m.author)),
        )
    }
}

pub fn places(cx: &gpui::App) -> HashMap<u64, i64> {
    cx.try_global::<crate::ui::pickers::Pickers>()
        .and_then(|p| p.frecency.as_ref())
        .map(|f| f.places.clone())
        .unwrap_or_default()
}

pub fn compute(app: &PhoenixApp, places: HashMap<u64, i64>, raw: &str) -> Vec<Row> {
    compute_with(app, &Boost::new(app, places), raw)
}

pub fn open(app: &mut PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    if app.screen != crate::app::Screen::Main {
        return;
    }
    crate::ui::pickers::load_frecency(app, cx);
    let input =
        cx.new(|cx| InputState::new(window, cx).placeholder(crate::t!("switcher.placeholder")));
    let sub = cx.subscribe_in(
        &input,
        window,
        |app, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => update(app, cx),
            InputEvent::PressEnter { .. } => {
                if let Some(t) = app
                    .switcher
                    .as_ref()
                    .and_then(|s| s.results.get(s.selected).and_then(Row::target))
                {
                    activate(app, t, window, cx);
                }
            }
            _ => {}
        },
    );
    input.update(cx, |s, cx| s.focus(window, cx));
    app.switcher = Some(Switcher {
        input,
        results: Vec::new(),
        selected: 0,
        _sub: sub,
    });
    update(app, cx);
}

pub fn update(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let Some(sw) = &app.switcher else { return };
    let q = sw.input.read(cx).value().to_string();
    let res = compute(app, places(cx), &q);
    if let Some(sw) = &mut app.switcher {
        sw.selected = step(&res, None, true);
        sw.results = res;
    }
    cx.notify();
}

pub fn activate(
    app: &mut PhoenixApp,
    t: Target,
    window: &mut Window,
    cx: &mut Context<PhoenixApp>,
) {
    app.close_switcher(window, cx);
    match t {
        Target::Channel(id) | Target::Dm(id) => app.select_channel(id, cx),
        Target::Guild(id) => app.select_guild(Some(id), cx),
        Target::User(user) => app.open_dm_with(user, cx),
    }
}

pub fn on_key(
    app: &mut PhoenixApp,
    key: &str,
    _window: &mut Window,
    cx: &mut Context<PhoenixApp>,
) -> bool {
    let Some(sw) = app.switcher.as_mut() else {
        return false;
    };
    match key {
        "up" | "down" => {
            if sw.results.iter().any(|r| matches!(r, Row::Hit(_))) {
                sw.selected = step(&sw.results, Some(sw.selected), key == "down");
                cx.notify();
            }
            true
        }
        "tab" => true,
        _ => false,
    }
}

impl phoenix_nav_ui::switcher_view::SwitcherHost for PhoenixApp {
    fn hover_switcher_row(&mut self, ix: usize) -> bool {
        let Some(sw) = self.switcher.as_mut().filter(|sw| sw.selected != ix) else {
            return false;
        };
        sw.selected = ix;
        true
    }
    fn activate_switcher(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        activate(self, target, window, cx)
    }
    fn close_switcher_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_switcher(window, cx)
    }
}

pub fn render(app: &PhoenixApp, sw: &Switcher, cx: &mut Context<PhoenixApp>) -> impl IntoElement {
    phoenix_nav_ui::switcher_view::render(app, &sw.input, &sw.results, sw.selected, cx)
}
