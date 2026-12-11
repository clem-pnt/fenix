use gpui::{Context, Window};

use phoenix_chat_ui::welcome::WelcomeHost;
pub use phoenix_chat_ui::welcome::*;

use crate::{
    app::PhoenixApp,
    model::{Id, Message},
};

impl WelcomeHost for PhoenixApp {
    fn guild_channel_ids(&self, guild: Id) -> Option<&[Id]> {
        self.guild_channels.get(&guild).map(Vec::as_slice)
    }

    fn guild_member_ids(&self, guild: Id) -> Vec<Id> {
        self.members
            .get(&guild)
            .into_iter()
            .flatten()
            .map(|member| member.user)
            .collect()
    }

    fn is_thread(&self, channel: Id) -> bool {
        self.nav.thread_parent(channel).is_some()
    }

    fn cached_messages(&self, channel: Id) -> Option<&[Message]> {
        self.messages
            .get(&channel)
            .map(|entry| entry.msgs.as_slice())
    }

    fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |s, cx| s.focus(window, cx));
    }

    fn open_app_directory(&mut self, cx: &mut Context<Self>) {
        crate::ui::modals::server_settings::open_app_directory(cx);
    }

    fn open_boost(guild: Id) {
        crate::ui::boost_layer::open(guild);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::TestAppContext;

    use super::*;
    use crate::model::SendState;
    use crate::{
        backend::{Backend, Credentials},
        mock::MockBackend,
    };

    #[gpui::test]
    fn welcome_recovers_recent_server_with_a_message(cx: &mut TestAppContext) {
        let mock = MockBackend::synchronous();
        let mut ready =
            futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        let old_guild = ready.guilds[0].id;
        let guild = Id(phoenix_api::models::Snowflake::now().0);
        ready.guilds[0].id = guild;
        ready.guilds[0].owner = Some(ready.me.id);
        for channel in &mut ready.channels {
            if channel.guild == Some(old_guild) {
                channel.guild = Some(guild);
            }
        }
        let general = ready
            .channels
            .iter()
            .find(|ch| ch.guild == Some(guild) && ch.name == "general")
            .unwrap()
            .id;
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let message = Message {
                    channel: general,
                    author: app.me.id,
                    ..Default::default()
                };
                observe_history(app, general, &[message]);
                assert!(app.prefs.local.flag(&message_key(guild), false));
                assert!(render(app, &cx.entity(), general).is_some());

                let saved = crate::ui::settings::LocalPrefs::load();
                assert_eq!(saved.ui.get(&channel_key(guild)), Some(&general.0));
                assert!(saved.flag(&message_key(guild), false));
            })
            .unwrap();
    }

    #[gpui::test]
    fn welcome_stays_in_general_after_sending(cx: &mut TestAppContext) {
        let mock = MockBackend::synchronous();
        let mut ready =
            futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        let guild = ready.guilds[0].id;
        ready.guilds[0].owner = Some(ready.me.id);
        let general = ready
            .channels
            .iter()
            .find(|ch| ch.guild == Some(guild) && ch.name == "general")
            .unwrap()
            .id;
        let other = ready
            .channels
            .iter()
            .find(|ch| ch.guild == Some(guild) && ch.name == "welcome")
            .unwrap()
            .id;
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let entity = cx.entity();

                observe_history(app, other, &[]);
                assert!(render(app, &entity, other).is_none());
                assert!(render(app, &entity, general).is_none());

                observe_history(app, general, &[]);
                assert!(render(app, &entity, general).is_some());
                assert!(!app.prefs.local.flag(&message_key(guild), false));

                let mut message = Message {
                    channel: general,
                    author: app.me.id,
                    send_state: SendState::Sending,
                    ..Default::default()
                };
                record_message(app, &message);
                assert!(!app.prefs.local.flag(&message_key(guild), false));

                message.send_state = SendState::Sent;
                record_message(app, &message);
                assert!(app.prefs.local.flag(&message_key(guild), false));
                assert!(render(app, &entity, general).is_some());
                assert!(render(app, &entity, other).is_none());
            })
            .unwrap();
    }
}
