use std::sync::Arc;

use gpui::{AnyElement, Context, SharedString};
use phoenix_voice::audio::AudioControl;

pub use phoenix_chat_ui::voice_message::*;
pub use phoenix_chat_ui::voice_msg_view::*;

use crate::app::PhoenixApp;
use phoenix_model::{ChannelKind, Id, Message};

impl VoiceMsgHost for PhoenixApp {
    fn vm_send_blocked(&self, channel: Id) -> bool {
        self.nav
            .extras
            .get(&channel)
            .is_some_and(|x| x.send_blocked)
    }

    fn vm_recorder_control(&self) -> Arc<AudioControl> {
        crate::voice::call::manager().control().clone()
    }

    fn vm_input_device(&self) -> Option<String> {
        crate::voice::prefs::prefs().lock().input_device.clone()
    }

    fn vm_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.parity_toast(msg, cx);
    }

    fn vm_play_stopped_sound(&self) {
        if !crate::sounds::is_disabled("voice_message_recording_stopped") {
            crate::sounds::play("voice_message_recording_stopped", 0.4);
        }
    }

    fn vm_take_reply(&mut self) -> Option<(Id, bool)> {
        let reply = self
            .composing
            .replying_to
            .take()
            .map(|r| (r, self.chat.reply_mention));
        self.chat.reply_mention = true;
        reply
    }

    fn vm_sent(&mut self, message: Message, channel: Id, cx: &mut Context<Self>) {
        self.append_message(message, cx);
        if self.sel.channel == Some(channel) {
            self.lists.message_list.scroll_to_end();
        }
    }

    fn vm_saved_volume(&self) -> Option<u64> {
        self.prefs.local.ui.get(VOLUME_PREF).copied()
    }

    fn vm_save_volume(&mut self, value: u64) {
        self.prefs.local.ui.insert(VOLUME_PREF.into(), value);
        self.prefs.local.save();
    }

    fn vm_last_voice_attachment(&self, channel: Id) -> Option<(SharedString, f32)> {
        self.messages.get(&channel).and_then(|e| {
            e.msgs.iter().rev().find_map(|m| {
                m.attachments.iter().find_map(|a| {
                    a.voice
                        .as_ref()
                        .map(|v| (a.url.clone(), v.duration_secs as f32))
                })
            })
        })
    }

    fn vm_is_group_dm(&self, channel: Id) -> bool {
        crate::ui::dm_profile_panel::is_group_dm(self, channel)
    }

    fn vm_group_avatar(&self, channel: Id, size: f32) -> AnyElement {
        crate::ui::group_dm::group_avatar(self, channel, size, gpui::transparent_black())
    }

    fn vm_channel_icon(&self, kind: ChannelKind) -> SharedString {
        crate::ui::sidebar::channel_icon(kind).path()
    }

    fn vm_open_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.open_channel_chat(channel, cx);
    }
}
