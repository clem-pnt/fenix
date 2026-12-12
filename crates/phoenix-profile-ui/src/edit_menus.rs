use gpui::{App, Entity, SharedString};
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
    let mut items = vec![run(ent, t!("pe.menu.change_avatar"), false, |_, cx| {
        pick_image(false, cx)
    })];
    if has_avatar(app.me(), e) {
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
    items
}

pub fn banner_items<H: EditorHost>(app: &H, ent: &Entity<H>) -> Vec<MenuItem> {
    let Some(e) = app.editor() else {
        return Vec::new();
    };
    let mut items = vec![run(ent, t!("pe.menu.change_banner"), false, |_, cx| {
        pick_image(true, cx)
    })];
    if e.banner.is_some() || shown_banner(e).is_some() {
        items.push(run(ent, t!("pe.menu.remove_banner"), true, |a, cx| {
            clear(a, cx, |e| {
                e.banner = None;
                e.banner_cleared = true;
            })
        }));
    }
    items
}
