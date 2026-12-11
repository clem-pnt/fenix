use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

pub static SPOILERS_ALWAYS: AtomicBool = AtomicBool::new(false);
pub static HOUR_CYCLE: AtomicU8 = AtomicU8::new(0);
pub static GIF_AUTOPLAY: AtomicBool = AtomicBool::new(true);
pub static UNDERLINE_LINKS: AtomicBool = AtomicBool::new(false);
pub static REDUCED_MOTION: AtomicBool = AtomicBool::new(false);
pub static INLINE_ATTACHMENTS: AtomicBool = AtomicBool::new(true);
pub static ALT_TEXT: AtomicBool = AtomicBool::new(false);
pub static STICKER_MODE: AtomicU8 = AtomicU8::new(0);
pub static OS_REDUCED_MOTION: AtomicBool = AtomicBool::new(false);
pub static SWITCH_ICONS: AtomicBool = AtomicBool::new(false);
pub static HARM_FILTERS: [AtomicU8; 3] = [AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0)];
pub static HARM_CONTEXT: AtomicU8 = AtomicU8::new(0);

pub const HARM_EXPLICIT: u8 = 1;
pub const HARM_GORE: u8 = 2;

pub fn harm_mask(explicit: usize, gore: usize) -> u8 {
    (if explicit >= 1 { HARM_EXPLICIT } else { 0 }) | (if gore >= 1 { HARM_GORE } else { 0 })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HarmContext {
    Own,
    Guild,
    FriendDm,
    NonFriendDm,
}

pub fn set_harm_context(c: HarmContext) {
    let mask = match c {
        HarmContext::Own => 0,
        HarmContext::Guild => HARM_FILTERS[0].load(Relaxed),
        HarmContext::FriendDm => HARM_FILTERS[1].load(Relaxed),
        HarmContext::NonFriendDm => HARM_FILTERS[2].load(Relaxed),
    };
    HARM_CONTEXT.store(mask, Relaxed);
}

pub fn harm_obscured(harm: u8) -> bool {
    harm & HARM_CONTEXT.load(Relaxed) != 0
}

pub const VALID_SCAN_VERSION: i64 = 4;

pub fn unscanned_from_version(version: Option<i64>) -> u8 {
    match version {
        Some(-1) => 0,
        None => HARM_EXPLICIT | HARM_GORE,
        Some(v) if v < VALID_SCAN_VERSION => HARM_GORE,
        Some(_) => 0,
    }
}

pub fn scan_pending_in(mask: u8, harm: u8, unscanned: u8) -> bool {
    if mask == 0 || harm & mask != 0 {
        return false;
    }
    let need = if mask & HARM_GORE != 0 {
        HARM_GORE
    } else {
        HARM_EXPLICIT
    };
    unscanned & need != 0
}

pub fn scan_pending(harm: u8, unscanned: u8) -> bool {
    scan_pending_in(HARM_CONTEXT.load(Relaxed), harm, unscanned)
}

pub fn spoilers_always() -> bool {
    SPOILERS_ALWAYS.load(Relaxed)
}

pub fn hour24() -> Option<bool> {
    match HOUR_CYCLE.load(Relaxed) {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    }
}

pub fn gif_autoplay() -> bool {
    GIF_AUTOPLAY.load(Relaxed)
}

pub fn os_reduced_motion() -> bool {
    OS_REDUCED_MOTION.load(Relaxed)
}

pub fn switch_icons() -> bool {
    SWITCH_ICONS.load(Relaxed)
}

pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Relaxed)
}

pub fn motion(ms: u64) -> std::time::Duration {
    std::time::Duration::from_millis(if REDUCED_MOTION.load(Relaxed) { 1 } else { ms })
}

pub fn sticker_mode() -> u8 {
    STICKER_MODE.load(Relaxed)
}

pub fn sticker_autoplay() -> bool {
    sticker_mode() == 0
}

pub fn sticker_hover_plays() -> bool {
    sticker_mode() == 1
}

pub fn inline_attachments() -> bool {
    INLINE_ATTACHMENTS.load(Relaxed)
}

pub fn alt_text() -> bool {
    ALT_TEXT.load(Relaxed)
}

pub fn underline_links() -> bool {
    UNDERLINE_LINKS.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unscanned_media_stays_obscured_until_the_scan_lands() {
        assert_eq!(unscanned_from_version(Some(-1)), 0);
        assert_eq!(unscanned_from_version(Some(VALID_SCAN_VERSION)), 0);
        assert_eq!(unscanned_from_version(Some(2)), HARM_GORE);
        let none = unscanned_from_version(None);
        assert!(scan_pending_in(HARM_EXPLICIT, 0, none));
        assert!(!scan_pending_in(0, 0, none));
        assert!(!scan_pending_in(HARM_EXPLICIT, HARM_EXPLICIT, none));
        assert!(!scan_pending_in(
            HARM_EXPLICIT,
            0,
            unscanned_from_version(Some(2))
        ));
        assert!(scan_pending_in(
            HARM_EXPLICIT | HARM_GORE,
            0,
            unscanned_from_version(Some(2))
        ));
        assert!(!scan_pending_in(
            HARM_GORE,
            0,
            unscanned_from_version(Some(5))
        ));
    }
}
