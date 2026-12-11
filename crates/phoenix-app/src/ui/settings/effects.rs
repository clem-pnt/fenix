use std::sync::atomic::Ordering::Relaxed;

use gpui::{App, Global};
use gpui_base::{ReduceMotionPreference, set_reduce_motion_preference};

use crate::app::PhoenixApp;
pub use crate::prefs::*;

struct AppliedMotion(ReduceMotionPreference);

impl Global for AppliedMotion {}

pub fn sync(app: &PhoenixApp, cx: &mut App) {
    let p = &app.prefs;
    let motion = if p.local.flag("motion-sync", true) {
        ReduceMotionPreference::System
    } else if p.local.reduced_motion {
        ReduceMotionPreference::Reduce
    } else {
        ReduceMotionPreference::Allow
    };
    let previous = cx.try_global::<AppliedMotion>().map(|state| state.0);
    if previous.is_none() {
        OS_REDUCED_MOTION.store(cx.reduce_motion(), Relaxed);
    }
    if previous != Some(motion) {
        if previous.is_some() || motion != ReduceMotionPreference::System {
            set_reduce_motion_preference(motion, cx);
        }
        cx.set_global(AppliedMotion(motion));
    }
    if motion == ReduceMotionPreference::System {
        OS_REDUCED_MOTION.store(cx.reduce_motion(), Relaxed);
    }
    let always = match p.synced.pick("spoilers") {
        1 => true,
        2 => {
            use crate::actions::{ADMINISTRATOR, MANAGE_MESSAGES, has};
            has(app, app.sel.guild, MANAGE_MESSAGES) || has(app, app.sel.guild, ADMINISTRATOR)
        }
        _ => false,
    };
    let a = SPOILERS_ALWAYS.swap(always, Relaxed);
    let h = HOUR_CYCLE.swap(p.synced.pick("time-format") as u8, Relaxed);
    let u = UNDERLINE_LINKS.swap(p.local.flag("underline", false), Relaxed);
    if a != spoilers_always() || h != HOUR_CYCLE.load(Relaxed) || u != underline_links() {
        crate::theme::bump_style_generation();
    }
    GIF_AUTOPLAY.store(p.synced.flag("gifs"), Relaxed);
    REDUCED_MOTION.store(cx.reduce_motion(), Relaxed);
    SWITCH_ICONS.store(p.local.flag("indicators", false), Relaxed);
    if crate::fonts::set_name_styles(p.local.flag("name-styles", true)) {
        crate::theme::bump_style_generation();
    }
    STICKER_MODE.store(p.synced.pick("stickers") as u8, Relaxed);
    INLINE_ATTACHMENTS.store(p.synced.flag("media-uploads"), Relaxed);
    ALT_TEXT.store(p.synced.flag("alt-text"), Relaxed);
    phoenix_voice::udp::set_qos(p.local.flag("vo-qos", false));
    crate::ui::profile_theme::set_sync_with_app(p.local.flag("theme-profiles", false));
    for (i, (x, g)) in [
        ("cf-servers", "cfv-servers"),
        ("cf-friends", "cfv-friends"),
        ("cf-others", "cfv-others"),
    ]
    .into_iter()
    .enumerate()
    {
        HARM_FILTERS[i].store(harm_mask(p.synced.pick(x), p.synced.pick(g)), Relaxed);
    }
}

pub use phoenix_settings_ui::pages::effective_reduced_motion;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::settings::LocalPrefs;

    #[test]
    fn reduced_motion_follows_the_system_while_synced() {
        let mut p = LocalPrefs::default();
        assert!(effective_reduced_motion(&p, true));
        assert!(!effective_reduced_motion(&p, false));
        p.ui.insert("motion-sync".into(), 0);
        assert!(!effective_reduced_motion(&p, true));
        p.reduced_motion = true;
        assert!(effective_reduced_motion(&p, false));
    }

    #[test]
    fn content_filters_obscure_flagged_media_when_set_to_blur_or_block() {
        assert_eq!(harm_mask(0, 0), 0);
        assert_eq!(harm_mask(1, 0), HARM_EXPLICIT);
        assert_eq!(harm_mask(2, 2), HARM_EXPLICIT | HARM_GORE);
        assert_eq!(crate::model::Attachment::harm_from_flags(16), HARM_EXPLICIT);
        assert_eq!(crate::model::Attachment::harm_from_flags(64 | 8), HARM_GORE);
        assert_eq!(crate::model::Attachment::harm_from_flags(128 | 32), 0);
    }
}
