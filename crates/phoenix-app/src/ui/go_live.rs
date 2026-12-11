use gpui::Context;

use crate::app::PhoenixApp;
use crate::voice::VoiceControl;
pub use phoenix_voice_ui::go_live::*;

pub(crate) enum HangupAction {
    Disconnect,
    StopWatching(Vec<String>),
}

impl HangupAction {
    pub(crate) fn current(app: &PhoenixApp) -> Self {
        use crate::ui::call_view::{self, Focus};

        if let Focus::Tile(owner, true) = call_view::focus()
            && owner != app.me.id
            && let Some(key) = call_view::stream_key(app, owner)
            && app.voice.watching.contains(&key)
        {
            return Self::StopWatching(vec![key]);
        }
        let others: Vec<String> = app
            .vc
            .voice_channel
            .map(|channel| {
                app.voice
                    .watching
                    .iter()
                    .filter(|key| {
                        crate::voice::stream::parse_key(key).is_some_and(|stream| {
                            stream.channel == channel.0 && stream.owner != app.me.id.0
                        })
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if others.is_empty() {
            Self::Disconnect
        } else {
            Self::StopWatching(others)
        }
    }

    pub(crate) fn disconnects(&self) -> bool {
        matches!(self, Self::Disconnect)
    }

    pub(crate) fn icon(&self) -> gpui::SharedString {
        match self {
            Self::Disconnect => crate::assets::Icon::PhoneHangup.path(),
            Self::StopWatching(_) => crate::icons::path("voice/screen-x"),
        }
    }

    pub(crate) fn label(&self) -> gpui::SharedString {
        match self {
            Self::Disconnect => crate::t!("voice.disconnect"),
            Self::StopWatching(_) => crate::t!("voice.stop_watching"),
        }
    }

    pub(crate) fn run(&self, app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
        match self {
            Self::Disconnect => app.join_voice(None, cx),
            Self::StopWatching(keys) => {
                for key in keys {
                    drop(
                        app.backend
                            .voice_control(VoiceControl::StopWatching(key.clone())),
                    );
                }
            }
        }
        cx.notify();
    }
}

pub fn toggle(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if live(app) {
        stop(app);
    } else {
        crate::ui::modals::go_live::open(None);
    }
    cx.notify();
}
