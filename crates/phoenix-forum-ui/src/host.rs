use gpui::{AnyElement, Context, Entity, SharedString, Window};
use phoenix_backend::role_gradient::RoleGradient;
use phoenix_model::{Id, User};
use phoenix_ui_kit::context_menu::MenuItem;

pub trait ForumHost: phoenix_actions::ActionHost {
    fn thread_guild(&self, thread: Id) -> Option<Id>;
    fn thread_unread(&self, thread: Id) -> bool;
    fn author_style_in(&self, guild: Option<Id>, user: Id) -> (Option<u32>, Option<RoleGradient>);
    fn role_name(
        &self,
        name: SharedString,
        user: Option<&User>,
        size: f32,
        in_guild: bool,
        gradient: Option<RoleGradient>,
    ) -> AnyElement;
    fn unread_label(&self, thread: u64, message_count: u32, unread: bool) -> Option<String>;
    fn reply_preview(&self, text: &SharedString) -> SharedString;
    fn favorite_item(&self, entity: &Entity<Self>, channel: Id) -> MenuItem;

    fn open_thread_settings(&mut self, thread: Id, cx: &mut Context<Self>);
    fn mark_thread_read(&mut self, thread: Id, cx: &mut Context<Self>);
    fn mark_channel_read(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_thread_full(&mut self, thread: Id, cx: &mut Context<Self>);
    fn open_thread_split(&mut self, thread: Id, window: &mut Window, cx: &mut Context<Self>);
    fn jump_thread_top(&mut self, thread: Id, cx: &mut Context<Self>);
    fn toggle_pins(&mut self, cx: &mut Context<Self>);
    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>);
}
