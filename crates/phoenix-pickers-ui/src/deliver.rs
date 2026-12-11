use gpui::{App, Context, Window};
use phoenix_backend::types::status::StatusEmoji;
use phoenix_modals_ui::{
    host::{Field, ModalsHost},
    poll_create::{self, AnswerEmoji},
    server_settings::roles::{self, IconPick},
};
use phoenix_model::Id;

use crate::{control::close, host::PickerHost, item::PickItem, state::EmojiTarget};

pub trait PickDeliverHost: PickerHost + ModalsHost {
    fn pick_insert_composer(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>);
    fn pick_insert_edit(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>);
    fn pick_status_emoji(emoji: StatusEmoji);
    fn pick_field_emoji(
        field: Field,
        text: String,
        custom: Option<(Id, String, bool)>,
        window: &mut Window,
        cx: &mut App,
    );
    fn pick_profile_react(&mut self, text: String, cx: &mut Context<Self>);
    fn pick_forum_body(
        &mut self,
        forum: Id,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn pick_expr_upload(item: &PickItem, tone: u8);
    fn pick_guide_emoji(item: &PickItem, tone: u8);
    #[allow(clippy::too_many_arguments)]
    fn pick_reaction(
        &mut self,
        channel: Id,
        message: Id,
        text: String,
        id: Option<Id>,
        keep_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
}

pub fn deliver<H: PickDeliverHost>(
    app: &mut H,
    target: EmojiTarget,
    item: PickItem,
    tone: u8,
    keep_open: bool,
    window: &mut Window,
    cx: &mut Context<H>,
) {
    let text = item.text(tone);
    let custom = item.custom();
    match target {
        EmojiTarget::Composer => app.pick_insert_composer(text, window, cx),
        EmojiTarget::Edit => app.pick_insert_edit(text, window, cx),
        EmojiTarget::Status => H::pick_status_emoji(match custom {
            Some(e) => StatusEmoji {
                id: Some(e.id),
                name: e.name.clone(),
                animated: e.animated,
            },
            None => StatusEmoji {
                id: None,
                name: text.into(),
                animated: false,
            },
        }),
        EmojiTarget::Field(f) => {
            let custom = custom.map(|e| (e.id, e.name.to_string(), e.animated));
            H::pick_field_emoji(f, text, custom, window, cx);
            return close(app, window, cx);
        }
        EmojiTarget::PollAnswer(i) => {
            poll_create::pick_emoji(
                i,
                match custom {
                    Some(e) => AnswerEmoji {
                        id: Some(e.id),
                        name: e.name.clone(),
                        animated: e.animated,
                    },
                    None => AnswerEmoji {
                        id: None,
                        name: text.into(),
                        animated: false,
                    },
                },
            );
            return close(app, window, cx);
        }
        EmojiTarget::ProfileReact => {
            app.pick_profile_react(text, cx);
            return close(app, window, cx);
        }
        EmojiTarget::ForumPost(f) => app.pick_forum_body(f, text, window, cx),
        EmojiTarget::ExprUpload => {
            H::pick_expr_upload(&item, tone);
            return close(app, window, cx);
        }
        EmojiTarget::RoleIcon => {
            let pick = match custom {
                Some(e) => IconPick::Custom(e.id.0),
                None => IconPick::Unicode(text),
            };
            close(app, window, cx);
            return roles::pick_icon_emoji(pick, cx);
        }
        EmojiTarget::GuideTask | EmojiTarget::GuideAnswer => {
            H::pick_guide_emoji(&item, tone);
            return close(app, window, cx);
        }
        EmojiTarget::Reaction { channel, message } => {
            return app.pick_reaction(
                channel,
                message,
                text,
                custom.map(|e| e.id),
                keep_open,
                window,
                cx,
            );
        }
    }
    if !keep_open {
        close(app, window, cx);
    }
}
