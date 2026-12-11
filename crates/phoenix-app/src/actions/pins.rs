use std::{cell::RefCell, collections::BTreeSet};

use crate::{
    app::{PhoenixApp, SidebarRow},
    model::Id,
};

pub use phoenix_backend::reducers::pins::Pins;

fn path() -> Option<std::path::PathBuf> {
    crate::ui::home::data::prefs_path().map(|p| p.with_file_name("menu-pins.txt"))
}

thread_local! {
    static PINS: RefCell<Option<Pins>> = const { RefCell::new(None) };
}

pub fn with<R>(f: impl FnOnce(&mut Pins) -> R) -> R {
    PINS.with(|p| {
        let mut p = p.borrow_mut();
        let pins = p.get_or_insert_with(|| {
            if cfg!(test) {
                return Pins::default();
            }
            path()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|s| Pins::parse(&s))
                .unwrap_or_default()
        });
        f(pins)
    })
}

fn save() {
    if cfg!(test) {
        return;
    }
    let s = with(|p| p.serialize());
    if let Some(path) = path() {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(path, s);
    }
}

pub fn is_pinned(id: Id) -> bool {
    with(|p| p.pinned.contains(&id.0))
}

pub fn shows_all(guild: Id) -> bool {
    with(|p| p.show_all.contains(&guild.0))
}

fn toggle(set: impl FnOnce(&mut Pins) -> &mut BTreeSet<u64>, id: Id) {
    with(|p| {
        let s = set(p);
        if !s.remove(&id.0) {
            s.insert(id.0);
        }
    });
    save();
}

pub fn toggle_pin(id: Id) {
    toggle(|p| &mut p.pinned, id)
}

pub fn toggle_show_all(guild: Id) {
    toggle(|p| &mut p.show_all, guild)
}

pub fn apply(rows: &mut Vec<SidebarRow>) {
    let pinned = |r: &SidebarRow| matches!(r, SidebarRow::Channel(id) if is_pinned(*id));
    if !rows.iter().any(pinned) {
        return;
    }
    let (mut top, mut rest) = (Vec::new(), Vec::new());
    let mut lifting = false;
    for r in rows.drain(..) {
        match r {
            SidebarRow::Thread(_) | SidebarRow::VoiceUser { .. } | SidebarRow::StageAudience(_) => {
            }
            _ => lifting = pinned(&r),
        }
        if lifting { top.push(r) } else { rest.push(r) }
    }
    top.extend(rest);
    *rows = top;
}

impl PhoenixApp {
    pub fn toggle_channel_pin(&mut self, id: Id, cx: &mut gpui::Context<Self>) {
        toggle_pin(id);
        self.rebuild_sidebar();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_rows_first() {
        toggle_pin(Id(3));
        let mut rows = vec![
            SidebarRow::Channel(Id(1)),
            SidebarRow::Category(Id(9)),
            SidebarRow::Channel(Id(3)),
        ];
        apply(&mut rows);
        assert!(matches!(rows[0], SidebarRow::Channel(Id(3))));
        assert_eq!(rows.len(), 3);
        toggle_pin(Id(3));
    }
}
