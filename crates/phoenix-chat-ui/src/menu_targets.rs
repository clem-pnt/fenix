use std::cell::RefCell;

use gpui::SharedString;
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::{icons::ChatIcon, panels::MenuItemTarget};

type Slot<T> = RefCell<(Option<T>, Option<T>)>;

thread_local! {
    static MENU_MEDIA: Slot<SharedString> = const { RefCell::new((None, None)) };
    static MENU_LINK: Slot<SharedString> = const { RefCell::new((None, None)) };
    static MENU_ITEM: Slot<MenuItemTarget> = const { RefCell::new((None, None)) };
}

pub fn set_menu_media(url: SharedString) {
    MENU_MEDIA.with(|m| m.borrow_mut().0 = Some(url));
}

pub fn set_menu_link(url: SharedString) {
    MENU_LINK.with(|m| m.borrow_mut().0 = Some(url));
}

pub fn set_menu_item(t: MenuItemTarget) {
    MENU_ITEM.with(|m| m.borrow_mut().0 = Some(t));
}

pub fn arm_menu_media() {
    for slot in [&MENU_MEDIA, &MENU_LINK] {
        slot.with(|m| {
            let mut m = m.borrow_mut();
            m.1 = m.0.take();
        });
    }
    MENU_ITEM.with(|m| {
        let mut m = m.borrow_mut();
        m.1 = m.0.take();
    });
}

pub fn armed_item() -> Option<MenuItemTarget> {
    MENU_ITEM.with(|m| m.borrow().1.clone())
}

pub fn details_items(t: &MenuItemTarget, msg: Id) -> Vec<MenuItem> {
    let item = t.id;
    let mut out = vec![
        MenuItem::action(
            t!("msg.copy_id"),
            Some(icons::path("id")),
            move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(msg.0.to_string()))
            },
        ),
        MenuItem::action(
            t!(if t.sticker {
                "msg.copy_sticker_id"
            } else {
                "msg.copy_emoji_id"
            }),
            Some(icons::path("id")),
            move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(item.to_string()))
            },
        ),
    ];
    if let Some(url) = t.image.clone() {
        let u = url.clone();
        out.push(MenuItem::action(
            t!(if t.sticker {
                "msg.copy_sticker_link"
            } else {
                "msg.copy_emoji_link"
            }),
            Some(icons::path("link")),
            move |_, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(u.to_string())),
        ));
        out.push(MenuItem::action(
            t!(if t.sticker {
                "msg.open_sticker_link"
            } else {
                "msg.open_emoji_link"
            }),
            Some(icons::path("golive/window")),
            move |_, _, cx| cx.open_url(&url),
        ));
    }
    out
}

pub struct TailItems<M, L> {
    pub developer_mode: bool,
    pub msg: Id,
    pub target: Option<MenuItemTarget>,
    pub favorite: Option<MenuItem>,
    pub voice: Option<MenuItem>,
    pub media: M,
    pub link: L,
}

pub fn tail_items<M, L>(p: TailItems<M, L>) -> Vec<MenuItem>
where
    M: FnOnce(SharedString) -> Vec<MenuItem>,
    L: FnOnce(SharedString) -> Vec<MenuItem>,
{
    let id = p.msg;
    let mut items = Vec::new();
    let details = p.target.filter(|t| t.id != 0 && p.developer_mode);
    if p.developer_mode {
        items.push(MenuItem::Separator);
        match &details {
            Some(t) => items.push(MenuItem::submenu_with_icon(
                t!("msg.details"),
                "info",
                details_items(t, id),
            )),
            None => items.push(MenuItem::action(
                t!("msg.copy_id"),
                Some(ChatIcon::IdBadge.path()),
                move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.0.to_string()))
                },
            )),
        }
    }
    if let Some(fav) = p.favorite {
        items.push(MenuItem::Separator);
        items.push(fav);
    }
    if let Some(voice) = p.voice {
        items.push(MenuItem::Separator);
        items.push(voice);
    }
    if let Some(url) = MENU_MEDIA.with(|m| m.borrow().1.clone()) {
        items.push(MenuItem::Separator);
        items.extend((p.media)(url));
    }
    if details.is_none()
        && let Some(url) = MENU_LINK.with(|m| m.borrow().1.clone())
    {
        items.push(MenuItem::Separator);
        items.extend((p.link)(url));
    }
    items
}
