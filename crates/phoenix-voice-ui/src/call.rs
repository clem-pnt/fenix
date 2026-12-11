use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::Hsla;
use phoenix_model::Id;

thread_local! {
    static SHOWN: Cell<Option<Id>> = const { Cell::new(None) };
    static CHAT_OPEN: std::cell::RefCell<std::collections::HashSet<Id>> = std::cell::RefCell::new(std::collections::HashSet::new());
    static FOCUS: Cell<Focus> = const { Cell::new(Focus::Auto) };
    static LAST_MOVE: Cell<Option<Instant>> = const { Cell::new(None) };
    static WAKE: Cell<Option<Instant>> = const { Cell::new(None) };
    static STRIP_OPEN: Cell<bool> = const { Cell::new(true) };
    static SPLIT_H: Cell<Option<f32>> = const { Cell::new(None) };
    static SPLIT_LOADED: Cell<bool> = const { Cell::new(false) };
}

pub fn shown() -> Option<Id> {
    SHOWN.with(Cell::get)
}

pub fn last_move() -> Option<Instant> {
    LAST_MOVE.with(Cell::get)
}

pub fn wake() {
    WAKE.with(|c| c.set(Some(Instant::now())));
}

pub fn current_split_height() -> Option<f32> {
    SPLIT_H.with(Cell::get)
}

pub fn video_fit(in_strip: bool, aspect: Option<f32>) -> gpui::ObjectFit {
    match aspect {
        Some(a) if in_strip && a >= 1. => gpui::ObjectFit::Cover,
        _ => gpui::ObjectFit::Contain,
    }
}

pub fn device_pixels(w: f32, h: f32, scale: f32) -> (u32, u32) {
    (
        (w * scale).round().max(0.) as u32,
        (h * scale).round().max(0.) as u32,
    )
}

pub const SPLIT_MIN_H: f32 = 230.;

pub const SPLIT_VOICE_H: f32 = 240.;

pub const SPLIT_POPPED_H: f32 = 154.;

pub const SPLIT_CHAT_RESERVE: f32 = 200.;

fn split_path() -> Option<std::path::PathBuf> {
    phoenix_base::paths::config_file("call_header_height")
}

pub fn stored_split_height() -> Option<f32> {
    if !SPLIT_LOADED.with(|l| l.replace(true)) {
        let v = split_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<f32>().ok());
        SPLIT_H.with(|h| h.set(v));
    }
    SPLIT_H.with(Cell::get)
}

pub fn set_split_height(h: Option<f32>, persist: bool) {
    SPLIT_LOADED.with(|l| l.set(true));
    SPLIT_H.with(|c| c.set(h));
    if persist && let Some(p) = split_path() {
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = match h {
            Some(h) => std::fs::write(p, format!("{}\n", h.round())),
            None => std::fs::remove_file(p),
        };
    }
}

pub fn split_height(stored: Option<f32>, column_h: f32, video: bool) -> f32 {
    let max = column_h - SPLIT_CHAT_RESERVE;
    match stored {
        Some(h) => h.min(max).max(SPLIT_MIN_H),
        None if video => column_h * 0.5,
        None => SPLIT_VOICE_H,
    }
}

pub fn voice_avatar_size(n: usize, width: f32) -> f32 {
    if (80. + 16.) * n as f32 > width {
        40.
    } else {
        80.
    }
}

pub fn set_strip_open(open: bool) {
    STRIP_OPEN.with(|c| c.set(open));
}

pub fn strip_open() -> bool {
    STRIP_OPEN.with(|c| c.get())
}

pub const FADE: Duration = Duration::from_millis(200);

pub const CONTROLS_SLIDE: f32 = 8.;

fn ease_in_out(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

pub fn overlay_opacity() -> (f32, bool) {
    let Some(last) = LAST_MOVE.with(|c| c.get()) else {
        return (0., false);
    };
    let since = last.elapsed();
    if since >= IDLE_TIMEOUT {
        let p = (since - IDLE_TIMEOUT).as_secs_f32() / FADE.as_secs_f32();
        return (1. - ease_in_out(p), p < 1.);
    }
    match WAKE.with(|c| c.get()) {
        Some(w) if w.elapsed() < FADE => (
            ease_in_out(w.elapsed().as_secs_f32() / FADE.as_secs_f32()),
            true,
        ),
        _ => (1., false),
    }
}

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Collapse {
    None,
    NoInvite,
    Minimal,
}

pub fn collapse(width: f32) -> Collapse {
    if width <= 550. {
        Collapse::Minimal
    } else if width <= 650. {
        Collapse::NoInvite
    } else {
        Collapse::None
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Auto,
    Grid,
    Tile(Id, bool),
}

pub fn set_focus(f: Focus) {
    FOCUS.with(|c| c.set(f));
}

pub fn focus() -> Focus {
    FOCUS.with(|c| c.get())
}

pub const IDLE_TIMEOUT: Duration = Duration::from_millis(2000);

pub fn idle() -> bool {
    LAST_MOVE
        .with(|c| c.get())
        .is_none_or(|t| t.elapsed() >= IDLE_TIMEOUT)
}

pub fn touch() {
    LAST_MOVE.with(|c| c.set(Some(Instant::now())));
}

pub fn show(ch: Id) {
    SHOWN.with(|s| s.set(Some(ch)));
}

pub fn set_chat_open(channel: Id, open: bool) {
    CHAT_OPEN.with_borrow_mut(|c| {
        if open {
            c.insert(channel)
        } else {
            c.remove(&channel)
        }
    });
}

pub fn chat_open(channel: Id) -> bool {
    CHAT_OPEN.with_borrow(|c| c.contains(&channel))
}

pub fn toggle_chat(channel: Id) {
    set_chat_open(channel, !chat_open(channel));
}

pub fn lobby_bg_rgb(x: f32, y: f32) -> [u8; 3] {
    let dx = (x - 0.5) / 0.72;
    let dy = (y - 1.0) / 0.95;
    let r = (dx * dx + dy * dy).sqrt().clamp(0., 1.);
    let k = (1. - r) * (1. - r);
    let lerp = |a: f32, b: f32| (a + (b - a) * k).round().clamp(0., 255.) as u8;
    [lerp(14., 101.), lerp(14., 81.), lerp(50., 201.)]
}

pub fn grid(n: usize, w: f32, h: f32, gap: f32) -> (usize, f32) {
    let n = n.max(1);
    let mut best = (1, 0.0f32);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let tw = ((w - gap * (cols - 1) as f32) / cols as f32)
            .min((h - gap * (rows - 1) as f32) / rows as f32 * 16. / 9.);
        if tw > best.1 {
            best = (cols, tw);
        }
    }
    best
}

pub fn name_key(name: &str, user: Id) -> String {
    let lower = name.to_lowercase();
    let pad = 32usize.saturating_sub(lower.encode_utf16().count());
    format!("{lower}{}{}", "!".repeat(pad), user.0)
}

pub fn sort_key(stream: bool, video: bool, streaming: bool, name: &str, user: Id) -> String {
    let n = name_key(name, user);
    if stream {
        format!("{}{n}\u{3}", if video { '\u{2}' } else { '\u{3}' })
    } else {
        let lead = if video {
            '\u{3}'
        } else if streaming {
            '\u{4}'
        } else {
            '\u{5}'
        };
        format!("{lead}{n}")
    }
}

const MAX_VISIBLE_VIEWERS: usize = 5;

pub fn visible_viewers(viewers: usize) -> (usize, Option<usize>) {
    if viewers > MAX_VISIBLE_VIEWERS {
        (
            MAX_VISIBLE_VIEWERS - 1,
            Some(viewers - MAX_VISIBLE_VIEWERS + 1),
        )
    } else {
        (viewers, None)
    }
}

pub const CHAT_W: f32 = 480.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TileFill {
    Theme(u32, u32),
    Avatar(Hsla),
    Loading,
}

pub fn tile_fill(theme: Option<(u32, u32)>, dominant: Option<Hsla>) -> TileFill {
    match (theme, dominant) {
        (Some((a, b)), _) => TileFill::Theme(a, b),
        (None, Some(d)) => TileFill::Avatar(d),
        (None, None) => TileFill::Loading,
    }
}

pub fn stream_id(slot: (bool, u64)) -> u64 {
    slot.1.rotate_left(1) ^ u64::from(slot.0)
}

pub fn solo_veil_alpha(x: f32, y: f32) -> f32 {
    let dx = (x - 0.5) / 1.1079;
    let dy = y - 1.;
    let r = (dx * dx + dy * dy).sqrt();
    (1. - (r - 0.6) / 0.4).clamp(0., 1.)
}

pub fn rotated_aspect(width: u32, height: u32, rotation: u16) -> f32 {
    if rotation % 180 == 90 {
        height as f32 / width as f32
    } else {
        width as f32 / height as f32
    }
}

pub fn stream_mute_shown(own: bool, has_video: bool, width: f32, muted: bool) -> bool {
    !own && has_video && (width > 220. || muted)
}

pub fn stream_empty_preview(light: bool) -> &'static str {
    if light {
        "https://discord.com/assets/bc689a4cf705a445.svg"
    } else {
        "https://discord.com/assets/6b1a461f35c05c7a.svg"
    }
}

pub fn voice_status_icon(
    f: phoenix_model::VoiceFlags,
    local_muted: bool,
) -> Option<(&'static str, bool)> {
    if f.server_deaf {
        Some(("headphones-deny", true))
    } else if f.server_mute || local_muted {
        Some(("mic-deny", true))
    } else if f.self_deaf {
        Some(("headphones-off", false))
    } else if f.self_mute {
        Some(("mic-off", false))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_status_icon_follows_client_priority() {
        use phoenix_model::VoiceFlags;
        assert_eq!(super::voice_status_icon(VoiceFlags::default(), false), None);
        assert_eq!(
            super::voice_status_icon(
                VoiceFlags {
                    self_mute: true,
                    ..Default::default()
                },
                false
            ),
            Some(("mic-off", false))
        );
        assert_eq!(
            super::voice_status_icon(
                VoiceFlags {
                    self_deaf: true,
                    self_mute: true,
                    ..Default::default()
                },
                false
            ),
            Some(("headphones-off", false))
        );
        assert_eq!(
            super::voice_status_icon(
                VoiceFlags {
                    server_mute: true,
                    self_deaf: true,
                    ..Default::default()
                },
                false
            ),
            Some(("mic-deny", true))
        );
        assert_eq!(
            super::voice_status_icon(
                VoiceFlags {
                    server_deaf: true,
                    server_mute: true,
                    ..Default::default()
                },
                false
            ),
            Some(("headphones-deny", true))
        );
        assert_eq!(
            super::voice_status_icon(VoiceFlags::default(), true),
            Some(("mic-deny", true))
        );
    }

    #[test]
    fn chat_drawer_state_is_kept_per_channel_and_starts_closed() {
        assert!(!chat_open(Id(10)));
        toggle_chat(Id(10));
        assert!(chat_open(Id(10)));
        assert!(!chat_open(Id(11)));
        set_chat_open(Id(11), true);
        set_chat_open(Id(10), false);
        assert!(!chat_open(Id(10)) && chat_open(Id(11)));
    }

    #[test]
    fn stream_tile_mute_and_viewers_follow_the_client() {
        assert!(stream_mute_shown(false, true, 221., false));
        assert!(!stream_mute_shown(false, true, 220., false));
        assert!(stream_mute_shown(false, true, 200., true));
        assert!(!stream_mute_shown(true, true, 400., true));
        assert!(!stream_mute_shown(false, false, 400., false));
        assert_eq!(visible_viewers(3), (3, None));
        assert_eq!(visible_viewers(5), (5, None));
        assert_eq!(visible_viewers(6), (4, Some(2)));
        assert_eq!(visible_viewers(9), (4, Some(5)));
    }

    #[test]
    fn tile_background_prefers_the_profile_theme() {
        let d = gpui::hsla(0.5, 0.5, 0.5, 1.);
        assert_eq!(
            tile_fill(Some((0x0B_3D_4F, 0x22_C7_D8)), Some(d)),
            TileFill::Theme(0x0B_3D_4F, 0x22_C7_D8)
        );
        assert_eq!(tile_fill(Some((1, 2)), None), TileFill::Theme(1, 2));
        assert_eq!(tile_fill(None, Some(d)), TileFill::Avatar(d));
        assert_eq!(tile_fill(None, None), TileFill::Loading);
    }

    #[test]
    fn private_call_height_follows_the_client_wrapper() {
        assert_eq!(split_height(None, 800., false), 240.);
        assert_eq!(split_height(None, 800., true), 400.);
        assert_eq!(split_height(Some(500.), 800., false), 500.);
        assert_eq!(split_height(Some(700.), 800., true), 600.);
        assert_eq!(split_height(Some(100.), 800., true), 230.);
        assert_eq!(split_height(Some(300.), 380., true), 230.);
        assert_eq!(voice_avatar_size(2, 600.), 80.);
        assert_eq!(voice_avatar_size(8, 600.), 40.);
    }

    #[test]
    fn solo_veil_is_the_client_ellipse() {
        let a = solo_veil_alpha;
        let near = |x: f32, y: f32| (x - y).abs() < 1e-3;
        assert!(near(a(0.5, 1.), 1.));
        assert!(near(a(0.5, 0.4), 1.));
        assert!(near(a(0.5, 0.), 0.));
        assert!(near(a(0.5, 0.2), 0.5));
        assert!(near(a(0., 0.), 0.));
        assert!((a(0., 0.3) - 0.417).abs() < 0.01);
    }

    #[test]
    fn tiles_sort_like_the_rtc_store() {
        let a = Id(2);
        let b = Id(1);
        let mut keys = [
            sort_key(false, false, false, "Alice", a),
            sort_key(false, false, true, "Zed", b),
            sort_key(true, false, true, "Zed", b),
            sort_key(false, true, false, "bob", a),
            sort_key(true, true, true, "Carl", b),
        ];
        let expect = [
            keys[4].clone(),
            keys[3].clone(),
            keys[2].clone(),
            keys[1].clone(),
            keys[0].clone(),
        ];
        keys.sort();
        assert_eq!(keys, expect);
        assert!(sort_key(false, true, false, "Bob", a) < sort_key(true, false, true, "Bob", a));
        assert_eq!(name_key("Ab", Id(7)), format!("ab{}7", "!".repeat(30)));
    }

    #[test]
    fn grid_prefers_biggest_tiles() {
        assert_eq!(grid(6, 1600., 600., 8.).0, 3);
        let (cols, w) = grid(1, 800., 300., 8.);
        assert_eq!(cols, 1);
        assert!((w - 300. * 16. / 9.).abs() < 0.01);
    }

    #[test]
    fn lobby_bg_is_brighter_at_bottom_center() {
        let center = lobby_bg_rgb(0.5, 1.0);
        let corner = lobby_bg_rgb(0.0, 0.0);
        assert!(center[2] > corner[2]);
        assert!(center[0] > corner[0]);
    }
}
