pub use phoenix_chat_ui::channel_unread_bar::*;
use phoenix_chat_ui::host::UnreadBarHost;

use crate::{app::PhoenixApp, model::Id};

impl UnreadBarHost for PhoenixApp {
    fn hides_muted(&self, guild: Id) -> bool {
        self.nav.hide_muted.contains(&guild)
    }

    fn guild_channel_ids(&self, guild: Id) -> &[Id] {
        self.guild_channels.get(&guild).map_or(&[], Vec::as_slice)
    }
}
