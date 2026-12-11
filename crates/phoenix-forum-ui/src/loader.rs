use std::collections::HashMap;

use gpui::{Context, Entity, Window, prelude::*, px};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use phoenix_backend::{
    backend::{Backend as _, BackendError},
    file_types::{IMAGES, accepts},
    types::commands::{ForumSettings, ParityReply, ParityRequest, PostFile},
};
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{Id, ThreadRef};

use crate::{
    cards::open_forum,
    state::{ForumCompose, ForumSort, ForumView},
    view::{ForumViewHost, list_scroll, search_input, set_search_input},
};

const FORUM_AUTO_RETRIES: u32 = 3;
pub const MAX_POST_FILES: usize = 10;

fn parity<H: AppHost>(
    app: &mut H,
    req: ParityRequest,
    cx: &mut Context<H>,
    done: impl FnOnce(&mut H, Result<ParityReply, BackendError>, &mut Context<H>) + 'static,
) {
    let fut = app.backend().parity(req);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            done(this, res, cx);
            cx.notify();
        });
    })
    .detach();
}

pub fn apply_defaults(v: &mut ForumView, d: &ForumSettings) {
    v.sort = if d.sort_created {
        ForumSort::Created
    } else {
        ForumSort::Recent
    };
    v.gallery = d.gallery;
    v.match_all = d.match_all;
}

pub fn after_resync(forums: &mut HashMap<Id, ForumView>) {
    for v in forums.values_mut() {
        v.generation += 1;
        v.loading = false;
        v.loaded = false;
        v.archived_loading = false;
        v.archived_loaded = false;
        v.archived_more = false;
        v.error = None;
        v.failures = 0;
    }
}

pub fn add_files(files: &mut Vec<PostFile>, picked: Vec<std::path::PathBuf>) {
    for p in picked {
        if files.len() >= MAX_POST_FILES {
            break;
        }
        if !files.iter().any(|f| f.path == p) {
            files.push(PostFile::new(p));
        }
    }
}

fn compose_body<H: ForumViewHost>(app: &H, forum: Id) -> Option<Entity<TextareaState>> {
    app.forums()
        .get(&forum)?
        .compose
        .as_ref()
        .map(|c| c.body.clone())
}

pub fn focus_compose_body<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    if let Some(b) = compose_body(app, forum) {
        b.update(cx, |s, cx| s.focus(window, cx));
    }
}

pub fn insert_compose_body<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    text: String,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    if let Some(b) = compose_body(app, forum) {
        b.update(cx, |s, cx| s.insert(text, window, cx));
    }
    cx.notify();
}

pub fn is_op<H: ForumViewHost>(app: &H, channel: Id, author: Id) -> bool {
    let Some(forum) = app
        .channel(channel)
        .and_then(|ch| ch.parent)
        .or_else(|| app.thread_parent(channel))
        .or_else(|| open_forum(app))
    else {
        return false;
    };
    app.forums()
        .get(&forum)
        .and_then(|v| {
            v.posts
                .iter()
                .chain(v.archived.iter())
                .find(|p| p.thread == channel)
        })
        .is_some_and(|p| p.owner == Some(author))
}

pub fn open_by_id<H: ForumViewHost>(app: &mut H, thread: Id, cx: &mut Context<H>) {
    if app.channel(thread).is_some() {
        app.forum_select_channel(thread, cx);
        return;
    }
    if app.thread_parent_known(thread) {
        app.forum_select_thread(thread, cx);
        return;
    }
    parity(
        app,
        ParityRequest::FetchThread { id: thread },
        cx,
        move |a, r, cx| {
            if let Ok(ParityReply::Thread(ch)) = r {
                a.cache_channel(thread, ch);
                a.forum_select_channel(thread, cx);
            }
        },
    );
}

pub fn load_forum<H: ForumViewHost>(app: &mut H, forum: Id, fresh: bool, cx: &mut Context<H>) {
    let defaults = app.backend().forum_settings(forum);
    let v = app.forums_mut().entry(forum).or_default();
    if !v.defaults_applied {
        v.defaults_applied = true;
        if let Some(d) = defaults {
            apply_defaults(v, &d);
        }
    }
    if v.loading {
        return;
    }
    v.loading = true;
    v.error = None;
    if fresh {
        v.posts.clear();
        v.archived.clear();
        v.archived_more = false;
        v.archived_loaded = false;
    }
    let generation = v.generation;
    let req = ParityRequest::ForumPosts {
        forum,
        tags: v.tags.clone(),
        offset: v.posts.len() as u32,
        by_creation: v.sort == ForumSort::Created,
        archived: false,
        match_all: v.match_all,
    };
    parity(app, req, cx, move |a, res, cx| {
        let waiting_for_session = a.session_pending();
        let v = a.forums_mut().entry(forum).or_default();
        if v.generation != generation {
            return;
        }
        if res.is_err() && waiting_for_session {
            return;
        }
        v.loading = false;
        v.loaded = true;
        match res {
            Ok(ParityReply::ForumPosts { posts, has_more }) => {
                v.failures = 0;
                let got = !posts.is_empty();
                v.posts.extend(posts);
                v.has_more = has_more;
                if has_more && got {
                    a.load_forum(forum, false, cx);
                } else {
                    a.load_archived(forum, cx);
                }
            }
            Ok(_) => {}
            Err(e) => {
                v.failures += 1;
                v.error = Some(t!("forum.load_failed", e = e.0.clone()).to_string().into());
                let n = v.failures;
                a.toast(t!("forum.load_failed", e = e.0).to_string().into(), cx);
                if n <= FORUM_AUTO_RETRIES {
                    let delay = std::time::Duration::from_secs(1 << n);
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(delay).await;
                        let _ = this.update(cx, |a, cx| {
                            let still = a
                                .forums()
                                .get(&forum)
                                .is_some_and(|v| v.error.is_some() && !v.loading);
                            if still && a.selected_channel() == Some(forum) {
                                a.load_forum(forum, true, cx);
                            }
                        });
                    })
                    .detach();
                }
            }
        }
    });
}

pub fn load_archived<H: ForumViewHost>(app: &mut H, forum: Id, cx: &mut Context<H>) {
    let v = app.forums_mut().entry(forum).or_default();
    if v.archived_loading || (v.archived_loaded && !v.archived_more) {
        return;
    }
    v.archived_loading = true;
    let generation = v.generation;
    let req = ParityRequest::ForumPosts {
        forum,
        tags: v.tags.clone(),
        offset: v.archived.len() as u32,
        by_creation: v.sort == ForumSort::Created,
        archived: true,
        match_all: v.match_all,
    };
    parity(app, req, cx, move |a, res, cx| {
        let v = a.forums_mut().entry(forum).or_default();
        if v.generation != generation {
            return;
        }
        v.archived_loading = false;
        v.archived_loaded = true;
        if let Ok(ParityReply::ForumPosts { posts, has_more }) = res {
            v.archived_more = has_more && !posts.is_empty();
            v.archived.extend(posts);
        }
        cx.notify();
    });
}

pub fn toggle_forum_tag<H: ForumViewHost>(app: &mut H, forum: Id, tag: Id, cx: &mut Context<H>) {
    let v = app.forums_mut().entry(forum).or_default();
    if let Some(i) = v.tags.iter().position(|t| *t == tag) {
        v.tags.remove(i);
    } else {
        v.tags.push(tag);
    }
    app.load_forum(forum, true, cx);
    cx.notify();
}

pub fn set_forum_sort<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    sort: ForumSort,
    cx: &mut Context<H>,
) {
    let v = app.forums_mut().entry(forum).or_default();
    v.sort = sort;
    v.sort_menu = false;
    app.load_forum(forum, true, cx);
    cx.notify();
}

pub fn set_forum_layout<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    gallery: bool,
    cx: &mut Context<H>,
) {
    let v = app.forums_mut().entry(forum).or_default();
    v.gallery = gallery;
    v.sort_menu = false;
    cx.notify();
}

pub fn set_forum_match<H: ForumViewHost>(app: &mut H, forum: Id, all: bool, cx: &mut Context<H>) {
    let v = app.forums_mut().entry(forum).or_default();
    v.sort_menu = false;
    if v.match_all == all {
        cx.notify();
        return;
    }
    v.match_all = all;
    let reload = !v.tags.is_empty();
    if reload {
        app.load_forum(forum, true, cx);
    }
    cx.notify();
}

pub fn reset_forum_view<H: ForumViewHost>(app: &mut H, forum: Id, cx: &mut Context<H>) {
    let d = app.backend().forum_settings(forum).unwrap_or_default();
    let v = app.forums_mut().entry(forum).or_default();
    let (sort, all) = (v.sort, v.match_all);
    apply_defaults(v, &d);
    v.sort_menu = false;
    if v.sort != sort || (v.match_all != all && !v.tags.is_empty()) {
        app.load_forum(forum, true, cx);
    }
    cx.notify();
}

pub fn clear_forum_tags<H: ForumViewHost>(app: &mut H, forum: Id, cx: &mut Context<H>) {
    let v = app.forums_mut().entry(forum).or_default();
    v.tags_popout = false;
    if v.tags.is_empty() {
        cx.notify();
        return;
    }
    v.tags.clear();
    app.load_forum(forum, true, cx);
    cx.notify();
}

pub fn pick_compose_files<H: ForumViewHost>(_app: &mut H, forum: Id, cx: &mut Context<H>) {
    let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: None,
    });
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(paths))) = rx.await {
            let _ = this.update(cx, |a, cx| {
                if let Some(cmp) = a
                    .forums_mut()
                    .get_mut(&forum)
                    .and_then(|v| v.compose.as_mut())
                {
                    add_files(&mut cmp.files, paths);
                }
                cx.notify();
            });
        }
    })
    .detach();
}

pub fn toggle_compose_tag_menu<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let Some(comp) = app
        .forums_mut()
        .get_mut(&forum)
        .and_then(|v| v.compose.as_mut())
    else {
        return;
    };
    if comp.tag_menu.take().is_none() {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("forum.find_tag")));
        input.update(cx, |s, cx| s.focus(window, cx));
        let sub = cx.subscribe(&input, |_: &mut H, _, ev: &InputEvent, cx| {
            if let InputEvent::Change = ev {
                cx.notify();
            }
        });
        comp.tag_menu = Some((input, sub));
    }
    cx.notify();
}

pub fn toggle_post_spoiler<H: ForumViewHost>(
    app: &mut H,
    forum: Id,
    ix: usize,
    cx: &mut Context<H>,
) {
    let Some(cmp) = app
        .forums_mut()
        .get_mut(&forum)
        .and_then(|v| v.compose.as_mut())
    else {
        return;
    };
    let Some(f) = cmp.files.get_mut(ix) else {
        return;
    };
    f.spoiler = !f.spoiler;
    let path = f.path.clone();
    if f.spoiler && !cmp.blurred.contains_key(&path) && accepts(&path, &IMAGES) {
        let read = path.clone();
        let task = cx.background_spawn(async move {
            std::fs::read(&read)
                .ok()
                .and_then(|b| phoenix_chat_ui::spoiler::blurred_image(&b))
        });
        cx.spawn(async move |this, cx| {
            let Some(img) = task.await else { return };
            let _ = this.update(cx, |a, cx| {
                if let Some(cmp) = a
                    .forums_mut()
                    .get_mut(&forum)
                    .and_then(|v| v.compose.as_mut())
                {
                    cmp.blurred.insert(path, img);
                }
                cx.notify();
            });
        })
        .detach();
    }
    cx.notify();
}

pub fn submit_post<H: ForumViewHost>(app: &mut H, forum: Id, cx: &mut Context<H>) {
    let Some(comp) = app
        .forums_mut()
        .get_mut(&forum)
        .and_then(|v| v.compose.as_mut())
    else {
        return;
    };
    let title = comp.title.read(cx).value().trim().to_owned();
    let content = comp.body.read(cx).value().trim().to_owned();
    let files = comp.files.clone();
    if title.is_empty() || (content.is_empty() && files.is_empty()) {
        comp.error = Some(t!("forum.needs_title"));
        cx.notify();
        return;
    }
    let tags = comp.tags.clone();
    if !app
        .backend()
        .forum_settings(forum)
        .unwrap_or_default()
        .can_post(&tags)
    {
        if let Some(comp) = app
            .forums_mut()
            .get_mut(&forum)
            .and_then(|v| v.compose.as_mut())
        {
            comp.error = Some(t!("forum.needs_tag"));
        }
        cx.notify();
        return;
    }
    let Some(comp) = app
        .forums_mut()
        .get_mut(&forum)
        .and_then(|v| v.compose.as_mut())
    else {
        return;
    };
    comp.sending = true;
    parity(
        app,
        ParityRequest::CreatePost {
            forum,
            title: title.clone(),
            content,
            tags,
            files,
        },
        cx,
        move |a, res, cx| match res {
            Ok(ParityReply::Channel(t)) => {
                phoenix_chat_ui::composer::note_sent(forum);
                if let Some(v) = a.forums_mut().get_mut(&forum) {
                    v.compose = None;
                }
                a.load_forum(forum, true, cx);
                *a.forum_open_thread_slot() = Some(ThreadRef {
                    id: t,
                    name: title.into(),
                    message_count: 0,
                });
            }
            Ok(_) => {}
            Err(e) => {
                if let Some(comp) = a
                    .forums_mut()
                    .get_mut(&forum)
                    .and_then(|v| v.compose.as_mut())
                {
                    comp.sending = false;
                    comp.error = Some(e.0.into());
                }
            }
        },
    );
    cx.notify();
}

pub fn prepare<H: ForumViewHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if let Some(t) = app.forum_open_thread_slot().take() {
        app.open_thread(t, window, cx);
    }
    let Some(forum) = open_forum(app) else { return };
    if search_input(forum).is_none() {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("forum.search")));
        cx.subscribe(&input, move |a: &mut H, _, ev: &InputEvent, cx| match ev {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { shift: true, .. } => {
                *a.forum_compose_slot() = Some(forum);
                cx.notify();
            }
            _ => {}
        })
        .detach();
        set_search_input(forum, input);
    }
    if let Some(i) = search_input(forum) {
        phoenix_chat_ui::locale_inputs::keep_placeholder(&i, "forum.search", window, cx);
    }
    let v = app.forums_mut().entry(forum).or_default();
    if !v.loaded && !v.loading {
        app.load_forum(forum, true, cx);
    }
    let (off, max) = {
        let h = list_scroll();
        (h.offset().y, h.max_offset().y)
    };
    let v = app.forums_mut().entry(forum).or_default();
    if v.archived_more && !v.archived_loading && max > px(0.) && -off > max - px(600.) {
        app.load_archived(forum, cx);
    }
    if *app.forum_compose_slot() == Some(forum) {
        *app.forum_compose_slot() = None;
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(t!("forum.post_title")));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .placeholder(t!("forum.type_message"))
        });
        let query = search_input(forum)
            .map(|i| i.read(cx).value().to_string())
            .unwrap_or_default();
        title.update(cx, |s, cx| {
            if !query.trim().is_empty() {
                s.set_value(query.trim().to_string(), window, cx);
            }
            s.focus(window, cx)
        });
        let v = app.forums_mut().entry(forum).or_default();
        v.compose = Some(ForumCompose {
            title,
            body,
            tags: Vec::new(),
            files: Vec::new(),
            blurred: Default::default(),
            media_hover: false,
            sending: false,
            previewing: false,
            tag_menu: None,
            error: None,
        });
        if !v.guidelines_seen {
            v.guidelines_seen = true;
            v.guidelines_open = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::*;
    use crate::forum_kit::*;
    use phoenix_backend::file_types::is_gif;
    use phoenix_model::AttachmentKind;

    #[test]
    fn tag_row_keeps_the_first_line_and_flags_the_rest() {
        let p = (100., 50., 0., false);
        let p = tag_row_step(p, 54., 180., 24.);
        let p = tag_row_step(p, 54., 260., 24.);
        assert_eq!(p, (100., 50., 160., false));
        let p = tag_row_step(p, 82., 150., 24.);
        assert_eq!(p, (100., 50., 160., true));
    }

    #[test]
    fn tag_search_is_a_subsequence_match() {
        assert!(fuzzy_match("", "annonces"));
        assert!(fuzzy_match("ane", "annonces"));
        assert!(!fuzzy_match("zz", "annonces"));
    }

    #[test]
    fn relative_times() {
        assert_eq!(ago(1000, 1000), phoenix_i18n::t!("time.now").to_string());
        assert_eq!(
            ago(4000, 400),
            phoenix_i18n::t!("time.hours_ago_short", n = 1).to_string()
        );
        assert_eq!(
            ago(200_000, 0),
            phoenix_i18n::t!("time.days_ago_short", n = 2).to_string()
        );
    }

    #[test]
    fn preview_strips_block_markdown() {
        assert_eq!(
            preview_text("-# oui je vais\n> en cours"),
            "oui je vais en cours"
        );
    }

    #[test]
    fn snowflake_seconds() {
        assert_eq!(snowflake_time(Id(175928847299117063)), 1462015105);
    }

    #[test]
    fn edit_tags_toggles_up_to_five() {
        assert_eq!(toggle_tag(&[Id(1), Id(2)], Id(1)), vec![Id(2)]);
        assert_eq!(toggle_tag(&[Id(1)], Id(3)), vec![Id(1), Id(3)]);
        let full: Vec<Id> = (1..=5).map(Id).collect();
        assert_eq!(toggle_tag(&full, Id(9)), full);
    }

    #[test]
    fn forum_defaults_follow_the_channel() {
        let raw = r#"{"id":"1","type":15,"flags":16,"default_sort_order":1,"default_forum_layout":2,"default_tag_setting":"match_all","default_reaction_emoji":{"emoji_id":null,"emoji_name":"✅"},"topic":"Règles"}"#;
        let ch: phoenix_api::models::Channel = serde_json::from_str(raw).unwrap();
        let d = ForumSettings::from_channel(&ch);
        assert!(d.sort_created && d.gallery && d.require_tag && d.match_all);
        assert_eq!(d.reaction, Some((None, "✅".to_owned())));
        assert_eq!(d.guidelines.as_deref(), Some("Règles"));
        assert!(!d.can_post(&[]));
        assert!(d.can_post(&[Id(3)]));
        let mut v = ForumView::default();
        apply_defaults(&mut v, &d);
        assert_eq!(v.sort, ForumSort::Created);
        assert!(v.gallery && v.match_all);
        let plain: phoenix_api::models::Channel = serde_json::from_str(
            r#"{"id":"2","type":15,"default_reaction_emoji":{"emoji_id":null,"emoji_name":null}}"#,
        )
        .unwrap();
        let d = ForumSettings::from_channel(&plain);
        assert_eq!(d, ForumSettings::default());
    }

    #[test]
    fn gallery_grid_matches_the_client_masonry() {
        assert_eq!(grid_columns(300.), (1, 252.));
        assert_eq!(grid_columns(939.), (2, 437.5));
        let (n, w) = grid_columns(1200.);
        assert_eq!(n, 3);
        assert!((w - 373.333).abs() < 0.01);
        assert_eq!(grid_media_size(437.5, THREE_BY_TWO), (411.5, 275.));
        assert_eq!(grid_media_size(437.5, SIXTEEN_BY_NINE), (411.5, 232.));
    }

    #[test]
    fn media_mosaic_follows_the_client_layout() {
        assert_eq!(mosaic(1, 400., 300.), vec![(0., 0., 400., 300.)]);
        assert_eq!(
            mosaic(2, 401., 300.),
            vec![(0., 0., 199., 300.), (203., 0., 199., 300.)]
        );
        assert_eq!(mosaic(3, 400., 301.)[2], (202., 153., 198., 149.));
        let four = mosaic(6, 400., 300.);
        assert_eq!(four.len(), 4);
        assert_eq!(four[1], (0., 152., 198., 148.));
    }

    #[test]
    fn gif_badge_follows_the_file_type() {
        let a = |name: &str, url: &str, kind| phoenix_model::Attachment {
            filename: name.to_string().into(),
            url: url.to_string().into(),
            kind,
            ..Default::default()
        };
        assert!(is_gif(&a(
            "cat.GIF",
            "https://cdn.discordapp.com/x",
            AttachmentKind::Image
        )));
        assert!(is_gif(&a(
            "",
            "https://cdn.discordapp.com/a/b.gif?size=1024",
            AttachmentKind::Image
        )));
        assert!(!is_gif(&a(
            "cat.png",
            "https://cdn.discordapp.com/a/b.png",
            AttachmentKind::Image
        )));
        assert!(!is_gif(&a(
            "clip.gif",
            "https://cdn.discordapp.com/a/clip.gif",
            AttachmentKind::Video
        )));
    }
}
