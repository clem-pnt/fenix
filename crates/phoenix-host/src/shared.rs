use gpui::{AnyElement, App, Context, Entity, SharedString, Window};
use gpui_component::input::InputState;
use phoenix_backend::types::{home::RelAction, local_prefs::LocalPrefs};
use phoenix_model::{Id, Reaction, Role, ThreadRef, User};

use crate::AppHost;

pub trait SharedHost: AppHost {
    fn cached_user(&self, id: Id) -> Option<&User>;
    fn guild_roles(&self, guild: Id) -> &[Role];
    fn dm_ids(&self) -> &[Id];
    fn channel_locked(&self, channel: Id) -> bool;
    fn streamer_hides_info(&self) -> bool;
    fn stream_key_in(&self, owner: Id) -> Option<String>;
    fn local_prefs_mut(&mut self) -> &mut LocalPrefs;
    fn markdown(&self, text: &str) -> AnyElement;
    fn format_date(ts: i64) -> SharedString;
    fn connection_icon(kind: &str) -> Option<(String, bool)>;
    fn sidebar_width() -> f32;
    fn viewport_h_css() -> f32;
    fn set_ptt_recording(on: bool);
    fn keep_placeholder(input: &Entity<InputState>, key: &str, window: &mut Window, cx: &mut App);
    fn select_guild(&mut self, guild: Option<Id>, cx: &mut Context<Self>);
    fn select_channel(&mut self, channel: Id, cx: &mut Context<Self>);
    fn rebuild_sidebar(&mut self);
    fn close_overlay(&mut self, cx: &mut Context<Self>);
    fn open_shop(&mut self, cx: &mut Context<Self>);
    fn open_shop_home(&mut self, cx: &mut Context<Self>);
    fn open_quests_home(&mut self, cx: &mut Context<Self>);
    fn open_group_dm_picker(&mut self, cx: &mut Context<Self>);
    fn open_invite_people(&mut self, guild: Id, cx: &mut Context<Self>);
    fn open_voice_status(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_profile_modal(&mut self, user: Id, cx: &mut Context<Self>);
    fn message_user(&mut self, user: Id, cx: &mut Context<Self>);
    fn confirm_block(&mut self, user: Id, cx: &mut Context<Self>);
    fn relationship_action(&mut self, user: Id, action: RelAction, cx: &mut Context<Self>);
    fn accept_friend_request(&mut self, user: Id, cx: &mut Context<Self>);
    fn confirm_delete_thread(&mut self, thread: Id, post: bool, cx: &mut Context<Self>);
    fn toggle_reaction(
        &mut self,
        channel: Id,
        msg: Id,
        reaction: &Reaction,
        cx: &mut Context<Self>,
    );
    fn open_thread(&mut self, thread: ThreadRef, window: &mut Window, cx: &mut Context<Self>);
    fn insert_mention(&mut self, raw: String, window: &mut Window, cx: &mut Context<Self>);
}
