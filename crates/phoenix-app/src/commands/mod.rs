pub mod builtin;
pub mod exec;
pub mod guide;
pub mod slash;
pub mod state;
pub mod store;

pub use state::{ParityEvent, ParityUi, from_gateway, on_event};

use gpui::Context;

use crate::app::PhoenixApp as App;
pub use phoenix_backend::reducers::parse::{parse_event, parse_onboarding, shows_new_badge};
pub use phoenix_backend::session::{session_id, set_session_id};
pub use phoenix_backend::types::commands::{
    FolderSync, ForumPost, ForumSettings, ForumTag, InventoryEntry, ModAction, OnboardingOption,
    OnboardingPrompt, ParityReply, ParityRequest, PollAnswerDraft, PostFile, Resync, SlashCommand,
};
pub use phoenix_backend::types::events::GuildEvent;

pub fn on_resync(app: &mut App, r: Resync, cx: &mut Context<App>) {
    let (guild, channel) = (app.sel.guild, app.sel.channel);
    let (home, discovery) = (app.nav.home, crate::ui::discovery::current());
    app.apply_ready(r.0, cx);
    app.forums_after_resync();
    crate::ui::quests_page::after_resync();
    if guild.is_none() || app.guilds.iter().any(|g| Some(g.id) == guild) {
        app.select_guild(guild, cx);
    }
    if let Some(c) = channel
        && app.channels.contains_key(&c)
    {
        app.select_channel(c, cx);
    }
    if guild.is_none() && channel.is_none() {
        app.nav.home = home;
    }
    if let Some(tab) = discovery {
        crate::ui::discovery::open(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::Backend, mock::MockBackend};

    #[gpui::test]
    fn resync_rebuilds_and_keeps_selection(cx: &mut gpui::TestAppContext) {
        let backend = std::sync::Arc::new(MockBackend::synchronous());
        let ready = || {
            futures::executor::block_on(
                backend.login(crate::backend::Credentials::Token("x".into())),
            )
            .unwrap()
        };
        let first = ready();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| App::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(first, cx);
                let g = app.guilds[0].id;
                app.select_guild(Some(g), cx);
                let ch = app.guild_channels[&g]
                    .iter()
                    .copied()
                    .find(|c| app.channels[c].kind == crate::model::ChannelKind::Text)
                    .unwrap();
                app.select_channel(ch, cx);
                app.guilds.clear();
                on_resync(app, Resync(ready()), cx);
                assert!(!app.guilds.is_empty());
                assert_eq!(app.sel.guild, Some(g));
                assert_eq!(app.sel.channel, Some(ch));
            })
            .unwrap();
    }

    #[gpui::test]
    fn resync_keeps_the_open_home_page(cx: &mut gpui::TestAppContext) {
        use crate::ui::{discovery, home::data::HomeView};
        let backend = std::sync::Arc::new(MockBackend::synchronous());
        let ready = || {
            futures::executor::block_on(
                backend.login(crate::backend::Credentials::Token("x".into())),
            )
            .unwrap()
        };
        let first = ready();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| App::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(first, cx);
                app.select_guild(None, cx);
                app.chat.create_thread = None;
                app.sel.channel = None;
                app.nav.home = HomeView::Quests;
                on_resync(app, Resync(ready()), cx);
                assert_eq!(app.nav.home, HomeView::Quests);
                assert_eq!(app.sel.guild, None);
                discovery::open(discovery::Tab::Apps);
                on_resync(app, Resync(ready()), cx);
                assert_eq!(discovery::current(), Some(discovery::Tab::Apps));
                discovery::close();
            })
            .unwrap();
    }
}
