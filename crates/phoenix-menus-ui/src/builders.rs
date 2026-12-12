use crate::host::MenusHost;
use gpui::{App, Entity, SharedString};
use phoenix_model::Id;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::items::{act, copy, grouped, native_link_items};

pub fn image_items<H: MenusHost>(e: &Entity<H>, url: SharedString) -> Vec<MenuItem> {
    let (ci, si) = (url.clone(), url.clone());
    let (ec, es) = (e.clone(), e.clone());
    vec![
        MenuItem::action(
            phoenix_i18n::t!("msg.copy_image"),
            Some(icons::path("image")),
            move |_, _, cx: &mut App| {
                let u = ci.clone();
                ec.update(cx, |a, cx| a.copy_image(u, cx))
            },
        ),
        MenuItem::action(
            phoenix_i18n::t!("msg.save_image"),
            Some(icons::path("image")),
            move |_, _, cx: &mut App| {
                let u = si.clone();
                es.update(cx, |a, cx| a.save_image(u, cx))
            },
        ),
        MenuItem::Separator,
    ]
    .into_iter()
    .chain(native_link_items(e, url))
    .collect()
}

pub fn friend_row_items<H: MenusHost>(e: &Entity<H>, user: Id) -> Vec<MenuItem> {
    let rm = e.clone();
    vec![
        act(
            e,
            phoenix_i18n::t!("friends.start_video_call"),
            move |a, _, cx| a.open_call_ui(user, cx),
        ),
        act(
            e,
            phoenix_i18n::t!("friends.start_voice_call"),
            move |a, _, cx| a.open_call_ui(user, cx),
        ),
        MenuItem::danger(
            phoenix_i18n::t!("menu.remove_friend"),
            None,
            move |_, _, cx: &mut App| rm.update(cx, |a, cx| a.confirm_remove_friend(user, cx)),
        ),
    ]
}

pub fn insert_mention<H: MenusHost>(e: &Entity<H>, raw: String) -> MenuItem {
    act(e, phoenix_i18n::t!("menu.mention"), move |a, w, cx| {
        a.insert_mention(raw.clone(), w, cx)
    })
}

pub fn channel_mention_items<H: MenusHost>(host: &H, e: &Entity<H>, channel: Id) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if host.selected_channel().is_some() {
        items.push(insert_mention(e, format!("<#{}>", channel.0)));
        items.push(MenuItem::Separator);
    }
    let scope = host
        .channel_guild(channel)
        .map_or_else(|| "@me".to_owned(), |g| g.0.to_string());
    items.push(copy(
        phoenix_i18n::t!("menu.copy_link"),
        format!(
            "{}/channels/{scope}/{}",
            phoenix_api::instance::base(),
            channel.0
        ),
    ));
    if host.synced().developer_mode {
        items.push(copy(
            phoenix_i18n::t!("menu.copy_channel_id"),
            channel.0.to_string(),
        ));
    }
    items
}

pub fn role_mention_items<H: MenusHost>(
    host: &H,
    e: &Entity<H>,
    guild: Id,
    role: u64,
) -> Vec<MenuItem> {
    let mut groups: Vec<Vec<MenuItem>> = Vec::new();
    if host.selected_channel().is_some() {
        groups.push(vec![insert_mention(e, format!("<@&{role}>"))]);
    }
    if host.has_permission(Some(guild), 1 << 28) {
        groups.push(vec![act(
            e,
            phoenix_i18n::t!("menu.role_open_settings"),
            move |a, _, cx| a.open_role_settings(guild, role, cx),
        )]);
    }
    if host.synced().developer_mode {
        groups.push(vec![copy(
            phoenix_i18n::t!("gs.role.copy_id"),
            role.to_string(),
        )]);
    }
    grouped(groups)
}
