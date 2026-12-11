use gpui::{AnyElement, Context};

use crate::{app::PhoenixApp, ui::settings::collectibles::Collectible};

pub use phoenix_profile_ui::fx::{DISABLED, PlaybackClock, frame, product, sweep};

pub fn effect(
    app: &PhoenixApp,
    c: &Collectible,
    w: f32,
    cx: &mut Context<PhoenixApp>,
) -> Option<AnyElement> {
    phoenix_profile_ui::fx::effect(&app.profile_fx_clock, c, w, cx)
}
