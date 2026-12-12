use gpui::{App, ClipboardItem, Entity, SharedString};
use phoenix_media::ViewerImage;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::{
    host::MenusHost,
    items::{act, copy},
    links::attachment_id,
};

pub const ACKNOWLEDGEMENTS_URL: &str = "https://github.com/clem-pnt/fenix";
pub const SUPPORT_URL: &str = "https://github.com/clem-pnt/fenix";
pub const PRIVACY_URL: &str = "https://github.com/clem-pnt/fenix";
pub const TERMS_URL: &str = "https://github.com/clem-pnt/fenix";

pub fn settings_more_items<H: MenusHost>(e: &Entity<H>) -> Vec<MenuItem> {
    let url = |label: SharedString, url: &'static str| {
        MenuItem::action(label, None, move |_, _, cx: &mut App| cx.open_url(url))
    };
    vec![
        act(
            e,
            phoenix_i18n::t!("settings.more.changelog"),
            |a, _, cx| a.open_changelog(cx),
        ),
        url(
            phoenix_i18n::t!("settings.more.acknowledgements"),
            ACKNOWLEDGEMENTS_URL,
        ),
        url(phoenix_i18n::t!("settings.more.support"), SUPPORT_URL),
    ]
}

pub fn dm_more_items<H: MenusHost>(e: &Entity<H>) -> Vec<MenuItem> {
    vec![act(e, phoenix_i18n::t!("gdm.cleanup.menu"), |a, _, cx| {
        a.open_gdm_cleanup(cx)
    })]
}

pub fn attachment_link_items(url: &SharedString, name: &SharedString) -> Vec<MenuItem> {
    vec![
        copy(phoenix_i18n::t!("viewer.copy_link"), url.to_string()),
        copy(phoenix_i18n::t!("msg.copy_text"), name.to_string()),
    ]
}

pub fn profile_role_items(role: u64) -> Vec<MenuItem> {
    let id = role.to_string();
    vec![MenuItem::action(
        phoenix_i18n::t!("gs.role.copy_id"),
        Some(icons::path("id")),
        move |_, _, cx: &mut App| cx.write_to_clipboard(ClipboardItem::new_string(id.clone())),
    )]
}

pub fn viewer_items<H: MenusHost>(e: &Entity<H>, v: &ViewerImage, dev: bool) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let (img, link) = (v.original.clone(), v.original.clone());
    let ei = e.clone();
    items.push(MenuItem::action(
        phoenix_i18n::t!("msg.copy_image"),
        Some(icons::path("chat/copy")),
        move |_, _, cx: &mut App| {
            let url = img.clone();
            ei.update(cx, |a, cx| a.copy_image(url, cx))
        },
    ));
    let el = e.clone();
    items.push(MenuItem::action(
        phoenix_i18n::t!("viewer.copy_link"),
        Some(icons::path("chat/link")),
        move |_, _, cx: &mut App| {
            cx.write_to_clipboard(ClipboardItem::new_string(link.to_string()));
            el.update(cx, |a, cx| {
                a.toast(phoenix_i18n::t!("viewer.link_copied"), cx)
            })
        },
    ));
    if let Some(att) = attachment_id(&v.original) {
        items.push(MenuItem::Separator);
        let mut details = vec![
            copy(phoenix_i18n::t!("viewer.file_name"), v.filename.to_string())
                .with_subtext(v.filename.clone()),
        ];
        if v.width > 0 && v.height > 0 {
            let dims = format!("{} x {}", v.width, v.height);
            details.push(copy(phoenix_i18n::t!("viewer.size"), dims.clone()).with_subtext(dims));
        }
        items.push(MenuItem::submenu(
            phoenix_i18n::t!("viewer.details"),
            details,
        ));
        if dev {
            items.push(MenuItem::Separator);
            items.push(
                copy(
                    phoenix_i18n::t!("viewer.copy_attachment_id"),
                    att.to_string(),
                )
                .with_icon("id"),
            );
        }
    }
    items
}
