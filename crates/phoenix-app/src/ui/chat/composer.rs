use gpui::{Context, Entity, SharedString, Window};
pub use phoenix_chat_ui::composer::*;
use phoenix_chat_ui::composer_view::{ChatSlices, ComposerHost};
pub use phoenix_chat_ui::composer_view::{
    channel_read_only, cooldown_left, emphasize_cooldown, placeholder, render, send_held,
    slowmode_label, typing, upload_tray,
};
use phoenix_chat_ui::uploads::ChatStateHost;

use super::state::Tray;
use crate::{app::PhoenixApp, model::Id};

impl ChatSlices for PhoenixApp {
    fn chat_mut(&mut self) -> &mut super::ChatState {
        &mut self.chat
    }

    fn compose_mut(&mut self) -> &mut phoenix_backend::state::compose::ComposeState {
        &mut self.composing
    }

    fn messages(
        &self,
    ) -> &std::collections::HashMap<Id, phoenix_chat_ui::history::ChannelMessages> {
        &self.messages
    }

    fn messages_mut(
        &mut self,
    ) -> &mut std::collections::HashMap<Id, phoenix_chat_ui::history::ChannelMessages> {
        &mut self.messages
    }
}

impl ComposerHost for PhoenixApp {
    fn cmp_lurking(guild: Id) -> bool {
        crate::ui::join_flow::is_lurking(guild)
    }

    fn cmp_dm_peer(&self) -> Option<Id> {
        crate::ui::dm_profile_panel::peer(self)
    }

    fn cmp_group_dm(&self, channel: Id) -> bool {
        crate::ui::dm_profile_panel::is_group_dm(self, channel)
    }

    fn cmp_dm_name(&self, channel: &crate::model::Channel) -> SharedString {
        crate::ui::dm_profile_panel::channel_name(self, channel)
    }

    fn cmp_start_upload_previews(&self, cx: &mut Context<Self>) {
        self.start_upload_previews(cx)
    }

    fn cmp_toggle_upload_spoiler(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>) {
        self.toggle_upload_spoiler(which, ix, cx)
    }

    fn cmp_remove_upload(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>) {
        self.remove_upload(which, ix, cx)
    }

    fn cmp_edit_upload(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>) {
        open_upload_edit(self, which, ix, cx)
    }

    fn cmp_upload_text_as_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.upload_text_as_file(window, cx)
    }

    fn cmp_open_create_thread(&mut self, channel: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.open_create_thread(channel, window, cx)
    }

    fn cmp_open_poll(channel: Id, window: &mut Window) {
        crate::actions::open_modal(
            crate::ui::modals::Modal::CreatePoll(crate::ui::modals::poll_create::State::new(
                channel,
            )),
            Some(window),
        );
    }

    fn cmp_schedule_items(
        entity: &Entity<Self>,
        channel: Id,
    ) -> Vec<crate::ui::context_menu::MenuItem> {
        super::scheduled::menu_items(entity, channel)
    }

    fn cmp_schedule_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        super::scheduled::bar(self, cx)
    }

    fn cmp_unblock(&mut self, user: Id, cx: &mut Context<Self>) {
        use crate::ui::home::data::{NavRequest, RelAction};
        self.nav.relationships.retain(|x| x.user != user);
        self.nav_request(
            NavRequest::Relationship {
                user,
                action: RelAction::Remove,
            },
            cx,
            |_, _, _| {},
        );
        cx.notify();
    }

    fn cmp_toggle_sticker_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::toggle(
            self,
            crate::ui::pickers::Tab::Sticker,
            crate::ui::pickers::EmojiTarget::Composer,
            window,
            cx,
        )
    }

    fn cmp_open_textarea_menu(
        area: &Entity<gpui_component::input::TextareaState>,
        window: &mut Window,
    ) {
        crate::ui::extra_menus::open_textarea(area, window)
    }
}

pub(super) fn upload_tray_for(
    app: &PhoenixApp,
    cx: &mut Context<PhoenixApp>,
) -> Option<gpui::AnyElement> {
    upload_tray(app, Tray::Chat, cx)
}

fn open_upload_edit(app: &mut PhoenixApp, which: Tray, ix: usize, cx: &mut Context<PhoenixApp>) {
    use crate::ui::modals::{Field, Form, Modal};
    let Some(f) = ChatStateHost::tray(app, which).get(ix) else {
        return;
    };
    let media = matches!(
        f.kind,
        super::upload_preview::Kind::Image
            | super::upload_preview::Kind::Gif
            | super::upload_preview::Kind::Video
    );
    let still = matches!(
        f.kind,
        super::upload_preview::Kind::Image | super::upload_preview::Kind::Gif
    );
    let preview = f
        .thumb
        .clone()
        .zip(f.source)
        .filter(|_| still)
        .map(|(im, (w, h))| (gpui::ImageSource::from(im), w, h));
    let mut fields = vec![Field::new(
        crate::t!("upload.filename"),
        "".into(),
        f.name.to_string(),
    )];
    if media {
        fields.push(
            Field::new(
                crate::t!("upload.description"),
                crate::t!("upload.description_ph"),
                f.description.clone(),
            )
            .rows(3)
            .max_len(1024),
        );
    }
    crate::actions::open_modal(
        Modal::Form(Form {
            title: crate::t!("upload.modify"),
            subtitle: None,
            fields,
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
                    let name = v.next().unwrap_or_default();
                    let description = if media {
                        v.next().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let spoiler =
                        v.next().is_some_and(|s| s == "1") || name.trim().starts_with("SPOILER_");
                    let toggle = if let Some(u) = a.tray_mut(which).and_then(|t| t.get_mut(ix)) {
                        if !name.trim().is_empty() {
                            u.name = name.trim().to_string().into();
                        }
                        u.description = description.trim().to_string();
                        u.spoiler != spoiler
                    } else {
                        false
                    };
                    if toggle {
                        a.toggle_upload_spoiler(which, ix, cx);
                    }
                    cx.notify();
                },
            ),
        }),
        None,
    );
    cx.notify();
}
