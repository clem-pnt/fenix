pub use phoenix_chat_ui::game_mention::*;

use gpui::Context;

use crate::app::PhoenixApp;

pub fn enabled(app: &PhoenixApp) -> bool {
    app.prefs.synced.flag(SETTING)
}

pub fn results(app: &PhoenixApp, q: &str, cx: &mut Context<PhoenixApp>) -> Vec<GameHit> {
    phoenix_chat_ui::game_mention::results(
        app,
        enabled(app),
        q,
        |a, cx| crate::ui::autocomplete::games_arrived(a, cx),
        cx,
    )
}
