use gpui::{AnyElement, Context, SharedString, Window};

use crate::{
    app::PhoenixApp,
    assets::Icon,
    model::{Id, ThreadRef},
};
pub use phoenix_backend::file_types::is_gif;

pub use phoenix_forum_ui::cards::*;
pub use phoenix_forum_ui::forum_kit::*;
pub use phoenix_forum_ui::loader::{
    MAX_POST_FILES, add_files, apply_defaults, focus_compose_body, insert_compose_body, is_op,
    open_by_id, prepare,
};
pub use phoenix_forum_ui::view::{
    ForumViewHost, guidelines_modal, list_scroll, render, search_input, set_search_input,
};

pub fn follow_button(channel: Id) -> gpui::Stateful<gpui::Div> {
    phoenix_forum_ui::forum_kit::follow_button(move |w, _| {
        crate::ui::modals::follow::open(channel, w)
    })
}

impl PhoenixApp {
    pub(crate) fn forums_after_resync(&mut self) {
        phoenix_forum_ui::loader::after_resync(&mut self.parity.forums);
    }
}

impl ForumViewHost for PhoenixApp {
    fn forums(&self) -> &std::collections::HashMap<Id, crate::commands::state::ForumView> {
        &self.parity.forums
    }

    fn forums_mut(
        &mut self,
    ) -> &mut std::collections::HashMap<Id, crate::commands::state::ForumView> {
        &mut self.parity.forums
    }

    fn forum_compose_slot(&mut self) -> &mut Option<Id> {
        &mut self.parity.forum_compose_request
    }

    fn forum_open_thread_slot(&mut self) -> &mut Option<ThreadRef> {
        &mut self.parity.forum_open_thread
    }

    fn session_pending(&self) -> bool {
        self.login.busy
    }

    fn thread_parent(&self, thread: Id) -> Option<Id> {
        self.nav.find_thread(thread).and_then(|t| t.parent)
    }

    fn thread_parent_known(&self, thread: Id) -> bool {
        self.nav.find_thread(thread).is_some()
    }

    fn cache_channel(&mut self, id: Id, channel: crate::model::Channel) {
        self.channels.entry(id).or_insert(channel);
    }

    fn forum_select_channel(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::select_channel(self, id, cx);
    }

    fn forum_select_thread(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::select_thread(self, id, cx);
    }

    fn edit_post_file(&mut self, forum: Id, ix: usize, cx: &mut Context<Self>) {
        use crate::ui::modals::{Field, Form, Modal};
        let Some(f) = self
            .parity
            .forums
            .get(&forum)
            .and_then(|v| v.compose.as_ref())
            .and_then(|c| c.files.get(ix))
            .cloned()
        else {
            return;
        };
        let name = f.filename();
        let preview = crate::ui::chat::state::is_image_name(&name).and_then(|fmt| {
            let bytes = std::fs::read(&f.path).ok()?;
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes.as_slice()))
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()?;
            Some((
                gpui::ImageSource::from(std::sync::Arc::new(gpui::Image::from_bytes(fmt, bytes))),
                w,
                h,
            ))
        });
        let path = f.path.clone();
        crate::actions::open_modal(
            Modal::Form(Form {
                title: crate::t!("upload.modify"),
                subtitle: None,
                fields: vec![
                    Field::new(crate::t!("upload.filename"), "".into(), name),
                    Field::new(
                        crate::t!("upload.description"),
                        crate::t!("upload.description_ph"),
                        f.description.clone(),
                    )
                    .rows(3)
                    .max_len(1024),
                ],
                choices: Vec::new(),
                choice: None,
                check: Some((crate::t!("upload.mark_spoiler"), f.spoiler)),
                submit: crate::t!("upload.save"),
                danger: false,
                preview,
                width: 480.,
                on_submit: std::rc::Rc::new(
                    move |a: &mut PhoenixApp, v: Vec<String>, _, cx: &mut Context<PhoenixApp>| {
                        let mut v = v.into_iter();
                        let (name, description, spoiler) = (
                            v.next().unwrap_or_default(),
                            v.next().unwrap_or_default(),
                            v.next().is_some_and(|s| s == "1"),
                        );
                        let mut toggle = None;
                        if let Some(cmp) = a
                            .parity
                            .forums
                            .get_mut(&forum)
                            .and_then(|v| v.compose.as_mut())
                            && let Some((i, u)) = cmp
                                .files
                                .iter_mut()
                                .enumerate()
                                .find(|(_, u)| u.path == path)
                        {
                            if !name.trim().is_empty() {
                                u.name = Some(name.trim().to_string());
                            }
                            u.description = description.trim().to_string();
                            if u.spoiler != spoiler {
                                toggle = Some(i);
                            }
                        }
                        if let Some(i) = toggle {
                            a.toggle_post_spoiler(forum, i, cx);
                        }
                        cx.notify();
                    },
                ),
            }),
            None,
        );
        cx.notify();
    }

    fn markdown_body_sm(&self, text: &str) -> AnyElement {
        crate::ui::components::markdown_body_sm(self, text)
    }

    fn slowmode_label(&self, forum: Id) -> Option<SharedString> {
        crate::ui::chat::composer::slowmode_label(self, forum)
    }

    fn slowmode_secs(&self, forum: Id) -> Option<u32> {
        self.nav.extras.get(&forum).map(|e| e.slowmode)
    }

    fn cooldown_left(&self, forum: Id) -> u64 {
        crate::ui::chat::composer::cooldown_left(self, forum)
    }

    fn emoji_picker_open(&self, forum: Id, cx: &gpui::App) -> bool {
        matches!(crate::ui::pickers::open_tab(cx), Some((_, crate::ui::pickers::EmojiTarget::ForumPost(f))) if f == forum)
    }

    fn composer_button(
        id: &'static str,
        icon: Icon,
        glyph: f32,
        hover_bg: bool,
        active: bool,
    ) -> gpui::Stateful<gpui::Div> {
        crate::ui::states::composer_button_full(id, icon, glyph, hover_bg, active)
    }

    fn edit_forum_guidelines(&mut self, forum: Id, cx: &mut Context<Self>) {
        self.open_channel_settings(forum, cx);
    }

    fn toggle_emoji_picker(&mut self, forum: Id, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::toggle(
            self,
            crate::ui::pickers::Tab::Emoji,
            crate::ui::pickers::EmojiTarget::ForumPost(forum),
            window,
            cx,
        );
    }
}
