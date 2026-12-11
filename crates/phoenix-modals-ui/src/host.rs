use gpui::{AnyElement, Context, SharedString, Window};
use phoenix_api::models::Snowflake;
use phoenix_backend::backend::Backend;
use phoenix_host::AppHost;
use phoenix_model::{Id, Member, Role};
use serde_json::Value;

pub fn sf(id: Id) -> Snowflake {
    Snowflake(id.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    ChannelName,
    ChannelTopic,
    ForumReaction,
    TagEmoji,
    VoiceStatus,
}

pub trait ModalsHost: AppHost + phoenix_actions::ActionHost + phoenix_host::SharedHost {
    fn roles(&self, guild: Id) -> Option<&[Role]>;
    fn members(&self, guild: Id) -> Option<&[Member]>;
    fn guild_channels(&self, guild: Id) -> Option<&[Id]>;
    fn parity_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>);
    fn apply_channel_overview(&mut self, channel: Id, name: &str, topic: &str);
    fn delete_channel(&mut self, channel: Id, cx: &mut Context<Self>);
    fn security_state(&self, guild: Id) -> crate::privacy::Security;
    fn server_fetch(
        &self,
        guild: Id,
        call: phoenix_api::rest::guild_server::ServerCall,
        cx: &mut Context<Self>,
    ) -> Option<Value>;
    fn server_page(&self, guild: Id, key: &str, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn server_page_notice(
        &self,
        guild: Id,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement>;
    fn server_page_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn markdown_md(&self, text: &str) -> AnyElement;
    fn mention_resolver(&self) -> Box<dyn phoenix_text::markdown::MentionResolver + '_>;
    fn all_roles(&self) -> Vec<&Role>;
    fn developer_mode(&self) -> bool {
        self.synced().developer_mode
    }
    fn view_as(&mut self, guild: Id, role: Id, cx: &mut Context<Self>);
    fn open_role_icon_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn blocked_write(
        &mut self,
        write: phoenix_backend::guard::GuardedWrite,
        cx: &mut Context<Self>,
    );
    fn take_create_channel(&mut self) -> Option<crate::create_channel::State>;
    #[allow(clippy::too_many_arguments)]
    fn create_channel(
        &mut self,
        guild: Id,
        parent: Option<Id>,
        kind: phoenix_model::ChannelKind,
        name: String,
        private: bool,
        members: Vec<(Id, u8)>,
        cx: &mut Context<Self>,
    );
    fn save_nickname(&mut self, cx: &mut Context<Self>);
    fn set_keybind_channel(&mut self, keybind: u64, channel: Id, cx: &mut Context<Self>);
    fn set_voice_switch_warn(&mut self, warn: bool, cx: &mut Context<Self>) {
        self.local_prefs_mut()
            .ui
            .insert("vo-switch-warn".into(), u64::from(warn));
        self.local_prefs_changed(cx);
    }
    fn enter_voice_channel(&mut self, channel: Id, cx: &mut Context<Self>);
    fn channel_kind_icon(kind: phoenix_model::ChannelKind) -> phoenix_ui_kit::icon::Icon;
    fn group_avatar(&self, channel: Id, size: f32, ring: gpui::Hsla) -> AnyElement;
    fn guild_tag(&self, guild: Id) -> Option<(String, Option<String>)> {
        let b = &**self.backend();
        let has_tags = <Self::Backend as Backend>::guild_features(b, guild)
            .iter()
            .any(|f| f == "GUILD_TAGS");
        has_tags
            .then(|| <Self::Backend as Backend>::guild_tag(b, guild))
            .flatten()
    }
    fn open_profile_settings(&mut self, cx: &mut Context<Self>);
    fn open_emoji_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>);
    fn set_guild_privacy(
        &mut self,
        guild: Id,
        key: &'static str,
        restricted: bool,
        current: Value,
        cx: &mut Context<Self>,
    ) {
        phoenix_actions::admin::set_guild_privacy(self, guild, key, restricted, current, cx);
    }
}
