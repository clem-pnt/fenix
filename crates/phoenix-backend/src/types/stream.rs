#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Screen,
    Window,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    #[default]
    Video,
    Documents,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality {
    pub preset: Preset,
    pub resolution: u32,
    pub fps: u32,
    pub sound: bool,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            preset: Preset::Video,
            resolution: 720,
            fps: 30,
            sound: true,
        }
    }
}

const TABLE: [(u32, u32); 18] = [
    (0, 60),
    (0, 30),
    (0, 15),
    (0, 5),
    (1440, 60),
    (1440, 30),
    (1440, 15),
    (1080, 60),
    (1080, 30),
    (1080, 15),
    (720, 60),
    (720, 30),
    (720, 15),
    (720, 5),
    (480, 60),
    (480, 30),
    (480, 15),
    (480, 5),
];

pub const RESOLUTIONS: [u32; 5] = [480, 720, 1080, 1440, 0];
pub const FRAME_RATES: [u32; 3] = [15, 30, 60];

pub fn allowed(resolution: u32, fps: u32, documents: bool) -> bool {
    TABLE
        .iter()
        .any(|&(r, f)| r == resolution && f == fps && (!(r == 0 && f == 5) || documents))
}

pub fn preset_choices(preset: Preset) -> &'static [(u32, u32)] {
    match preset {
        Preset::Video => &[(1440, 60), (1080, 60), (720, 60), (720, 30)],
        Preset::Documents => &[(0, 15), (0, 5)],
        Preset::Custom => &[],
    }
}

pub fn resolve(q: Quality) -> (u32, u32) {
    let documents = q.preset == Preset::Documents;
    if let Some(&(r, f)) = preset_choices(q.preset)
        .iter()
        .find(|&&(r, f)| allowed(r, f, documents))
    {
        return (r, f);
    }
    let fps = if documents { 30 } else { q.fps };
    if allowed(q.resolution, fps, documents) {
        return (q.resolution, fps);
    }
    TABLE
        .iter()
        .find(|&&(r, f)| f == fps && allowed(r, f, documents) && r != 0)
        .map_or((720, 30), |&(r, f)| (r, f))
}

pub fn for_camera(q: Quality) -> Quality {
    Quality {
        preset: if q.preset == Preset::Documents {
            Preset::Video
        } else {
            q.preset
        },
        resolution: if q.resolution == 0 { 720 } else { q.resolution },
        ..q
    }
}

pub fn frame_size(resolution: u32, source: Option<(u32, u32)>) -> (u32, u32) {
    let (sw, sh) = source
        .filter(|&(w, h)| w > 0 && h > 0)
        .unwrap_or((1920, 1080));
    let h = if resolution == 0 {
        sh
    } else {
        resolution.min(sh)
    };
    let w = ((u64::from(h) * u64::from(sw) / u64::from(sh.max(1))) as u32).max(2);
    (w & !1, h & !1)
}

pub const BITRATE_HIGH: u32 = 9_000_000;
pub const BITRATE_DEFAULT: u32 = 3_500_000;

pub fn bitrate(resolution: u32, fps: u32) -> u32 {
    if (resolution == 0 && fps >= 10) || resolution > 720 || fps > 30 {
        BITRATE_HIGH
    } else {
        BITRATE_DEFAULT
    }
}

pub fn key(guild: Option<u64>, channel: u64, owner: u64) -> String {
    match guild {
        Some(g) => format!("guild:{g}:{channel}:{owner}"),
        None => format!("call:{channel}:{owner}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub guild: Option<u64>,
    pub channel: u64,
    pub owner: u64,
}

pub fn parse_key(k: &str) -> Option<Key> {
    let p: Vec<&str> = k.split(':').collect();
    match p.as_slice() {
        ["guild", g, c, o] => Some(Key {
            guild: Some(g.parse().ok()?),
            channel: c.parse().ok()?,
            owner: o.parse().ok()?,
        }),
        ["call", c, o] => Some(Key {
            guild: None,
            channel: c.parse().ok()?,
            owner: o.parse().ok()?,
        }),
        _ => None,
    }
}

pub const PREVIEW_MAX: (u32, u32) = (512, 288);
pub const PREVIEW_FIRST_MS: u64 = 500;
pub const PREVIEW_EVERY_MS: u64 = 300_000;

pub const NOTIFY_GUILD_MAX: u32 = 50;

static HIDE_PREVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn hide_preview() -> bool {
    HIDE_PREVIEW.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_hide_preview(on: bool) {
    HIDE_PREVIEW.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn notify_option_shown(guild: bool, members: Option<u32>) -> bool {
    !guild || members.is_none_or(|n| n > 30 && n <= NOTIFY_GUILD_MAX)
}

pub const PREVIEW_RETRY_MS: u64 = 60_000;

pub fn is_black(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notify_friends_only_for_small_servers() {
        assert!(super::notify_option_shown(false, None));
        assert!(super::notify_option_shown(true, None));
        assert!(!super::notify_option_shown(true, Some(30)));
        assert!(super::notify_option_shown(true, Some(31)));
        assert!(super::notify_option_shown(true, Some(50)));
        assert!(!super::notify_option_shown(true, Some(51)));
    }

    #[test]
    fn presets_pick_the_best_quality() {
        assert_eq!(resolve(Quality::default()), (1440, 60));
        assert_eq!(
            resolve(Quality {
                preset: Preset::Documents,
                ..Default::default()
            }),
            (0, 15)
        );
        assert_eq!(
            resolve(Quality {
                preset: Preset::Custom,
                resolution: 1080,
                fps: 60,
                sound: true
            }),
            (1080, 60)
        );
        assert!(allowed(1080, 30, false));
        assert!(!allowed(0, 5, false) && allowed(0, 5, true));
    }

    #[test]
    fn stream_keys_round_trip() {
        assert_eq!(key(Some(1), 2, 3), "guild:1:2:3");
        assert_eq!(
            parse_key("guild:1:2:3"),
            Some(Key {
                guild: Some(1),
                channel: 2,
                owner: 3
            })
        );
        assert_eq!(
            parse_key("call:2:3"),
            Some(Key {
                guild: None,
                channel: 2,
                owner: 3
            })
        );
        assert_eq!(parse_key("nope"), None);
    }

    #[test]
    fn frame_sizes_keep_the_source_aspect() {
        assert_eq!(frame_size(720, Some((1920, 1080))), (1280, 720));
        assert_eq!(frame_size(0, Some((2560, 1440))), (2560, 1440));
        assert_eq!(frame_size(1080, None), (1920, 1080));
    }

    #[test]
    fn camera_sources_drop_screen_share_and_source_resolution() {
        let q = for_camera(Quality {
            preset: Preset::Documents,
            resolution: 0,
            fps: 15,
            sound: true,
        });
        assert_eq!((q.preset, q.resolution, q.fps), (Preset::Video, 720, 15));
        let custom = Quality {
            preset: Preset::Custom,
            resolution: 1080,
            fps: 60,
            sound: false,
        };
        assert_eq!(for_camera(custom), custom);
    }

    #[test]
    fn bitrate_follows_set_desktop_encoding_options() {
        assert_eq!(bitrate(720, 30), 3_500_000);
        assert_eq!(bitrate(480, 15), 3_500_000);
        assert_eq!(bitrate(0, 5), 3_500_000);
        assert_eq!(bitrate(0, 15), 9_000_000);
        assert_eq!(bitrate(720, 60), 9_000_000);
        assert_eq!(bitrate(1080, 30), 9_000_000);
        assert_eq!(bitrate(1440, 60), 9_000_000);
    }
}
