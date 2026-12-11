pub use phoenix_voice_session::priority::*;

use super::VoiceControl;
use crate::app::PhoenixApp;
use crate::model::Id;

pub fn on_flags(app: &PhoenixApp, user: Id, flags: u32) {
    let on = wants_priority(flags)
        && app
            .vc
            .voice_channel
            .is_some_and(|c| can_have_priority(app.backend.member_permissions(c, user)));
    super::call::manager().apply_control(None, VoiceControl::SetPrioritySpeaker(user, on));
}
