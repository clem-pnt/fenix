use gpui::{App, Entity, SharedString};
use phoenix_backend::backend::Backend;
use phoenix_backend::types::collectibles::Kind;
use phoenix_i18n::t;
use phoenix_model::{ImageRef, User};
use phoenix_settings_ui::editor::EditorState;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::editor_view::{EditorHost, pick_image};

pub fn shown_me(me: &User, e: &EditorState) -> User {
    let mut u = me.clone();
    if e.avatar_cleared && e.scope.is_none() {
        u.avatar = ImageRef::Default(((me.id.0 >> 22) % 6) as u8);
    }
    u
}

pub fn shown_banner(e: &EditorState) -> Option<SharedString> {
    if e.banner_cleared {
        return None;
    }
    e.profile.as_ref().and_then(|p| p.banner.clone())
}

fn has_avatar(me: &User, e: &EditorState) -> bool {
    if e.avatar.is_some() {
        return true;
    }
    !e.avatar_cleared && e.scope.is_none() && matches!(me.avatar, ImageRef::Url(_))
}

fn has_collectible(e: &EditorState, kind: Kind) -> bool {
    match e.equipped.get(kind) {
        Some(s) => s.is_some(),
        None => e.profile.as_ref().is_some_and(|p| match kind {
            Kind::Decoration => p.decoration.is_some(),
            Kind::Effect => p.effect_sku.is_some(),
            Kind::Frame => p.frame_sku.is_some(),
            Kind::Nameplate => false,
        }),
    }
}

fn run<H: EditorHost>(
    e: &Entity<H>,
    label: SharedString,
    danger: bool,
    f: impl Fn(&mut H, &mut gpui::Context<H>) + 'static,
) -> MenuItem {
    let e = e.clone();
    let cb = move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
        e.update(cx, |a, cx| f(a, cx))
    };
    if danger {
        MenuItem::danger(label, None, cb)
    } else {
        MenuItem::action(label, None, cb)
    }
}

fn clear<H: EditorHost>(a: &mut H, cx: &mut gpui::Context<H>, f: impl FnOnce(&mut EditorState)) {
    if let Some(e) = a.editor_mut() {
        f(e);
    }
    cx.notify();
}

pub fn avatar_items<H: EditorHost>(app: &H, ent: &Entity<H>) -> Vec<MenuItem> {
    let Some(e) = app.editor() else {
        return Vec::new();
    };
    let scoped = e.scope.is_some();
    let can = app.backend().has_premium() || !scoped;
    let mut items = Vec::new();
    if can {
        items.push(run(ent, t!("pe.menu.change_avatar"), false, |_, cx| {
            pick_image(false, cx)
        }));
        items.push(run(ent, t!("pe.menu.change_decoration"), false, |a, cx| {
            a.open_collectibles(Kind::Decoration, cx)
        }));
    }
    if can && has_avatar(app.me(), e) {
        let key = if scoped && matches!(app.me().avatar, ImageRef::Url(_)) {
            "pe.menu.reset_avatar"
        } else {
            "pe.menu.remove_avatar"
        };
        items.push(run(ent, t!(key), true, |a, cx| {
            clear(a, cx, |e| {
                e.avatar = None;
                e.avatar_cleared = true;
            })
        }));
    }
    if can && has_collectible(e, Kind::Decoration) {
        let key = "pe.menu.remove_decoration";
        items.push(run(ent, t!(key), true, |a, cx| {
            clear(a, cx, |e| {
                *e.equipped.get_mut(Kind::Decoration) = Some(None)
            })
        }));
    }
    items
}

pub fn banner_items<H: EditorHost>(app: &H, ent: &Entity<H>) -> Vec<MenuItem> {
    let Some(e) = app.editor() else {
        return Vec::new();
    };
    let scoped = e.scope.is_some();
    let premium = app.backend().has_premium();
    let fx = premium || !scoped;
    let mut items = Vec::new();
    if premium {
        items.push(run(ent, t!("pe.menu.change_banner"), false, |_, cx| {
            pick_image(true, cx)
        }));
    }
    if fx {
        items.push(run(ent, t!("pe.menu.change_effect"), false, |a, cx| {
            a.open_collectibles(Kind::Effect, cx)
        }));
        items.push(run(ent, t!("pe.menu.change_frame"), false, |a, cx| {
            a.open_collectibles(Kind::Frame, cx)
        }));
    }
    if premium && (e.banner.is_some() || shown_banner(e).is_some()) {
        let key = "pe.menu.remove_banner";
        items.push(run(ent, t!(key), true, |a, cx| {
            clear(a, cx, |e| {
                e.banner = None;
                e.banner_cleared = true;
            })
        }));
    }
    if fx && has_collectible(e, Kind::Effect) {
        let key = "pe.menu.remove_effect";
        items.push(run(ent, t!(key), true, |a, cx| {
            clear(a, cx, |e| *e.equipped.get_mut(Kind::Effect) = Some(None))
        }));
    }
    if fx && has_collectible(e, Kind::Frame) {
        let key = "pe.menu.remove_frame";
        items.push(run(ent, t!(key), true, |a, cx| {
            clear(a, cx, |e| *e.equipped.get_mut(Kind::Frame) = Some(None))
        }));
    }
    items
}
