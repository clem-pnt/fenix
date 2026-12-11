use std::cell::Cell;

use phoenix_backend::voice_flags::flags;
use phoenix_host::AppHost;
use phoenix_model::Id;

pub const PIP_W: f32 = 320.;
pub const PIP_H: f32 = 180.;
pub const MIN_W: f32 = 200.;
pub const MAX_W: f32 = 960.;
pub const RESIZE_SLACK: f32 = 20.;
pub const WIDTH_STEP: f32 = 40.;
pub const WIDTH_MS: f32 = 200.;
pub const EDGE_TOP: f32 = 80.;
pub const EDGE_BOTTOM: f32 = 132.;
pub const EDGE_LEFT: f32 = 80.;
pub const EDGE_RIGHT: f32 = 80.;
pub const DRAG_THRESHOLD_SQ: f32 = 9.;
pub const THROW_MS: f32 = 200.;
pub const FOLLOW: (f64, f64) = (80., 8.);
pub const SETTLE: (f64, f64) = (40., 7.);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub pos: f64,
    pub vel: f64,
    pub to: f64,
    pub tension: f64,
    pub friction: f64,
    pub last_ms: i64,
    pub active: bool,
}

pub fn from_origami(tension: f64, friction: f64) -> (f64, f64) {
    ((tension - 30.) * 3.62 + 194., (friction - 8.) * 3. + 25.)
}

impl Spring {
    pub const fn at(pos: f64) -> Self {
        Self {
            pos,
            vel: 0.,
            to: pos,
            tension: 0.,
            friction: 0.,
            last_ms: 0,
            active: false,
        }
    }

    pub fn set(&mut self, pos: f64) {
        *self = Self::at(pos);
    }

    pub fn animate_to(&mut self, to: f64, origami: (f64, f64), now_ms: i64) {
        if !self.active {
            self.vel = 0.;
            self.last_ms = now_ms;
        }
        let (tension, friction) = from_origami(origami.0, origami.1);
        self.to = to;
        self.tension = tension;
        self.friction = friction;
        self.active = true;
        self.update(now_ms);
    }

    pub fn update(&mut self, now_ms: i64) {
        if !self.active {
            return;
        }
        let now = now_ms.min(self.last_ms + 64);
        let steps = (now - self.last_ms).max(0);
        let (k, c, to) = (self.tension, self.friction, self.to);
        let (mut e, mut t) = (self.pos, self.vel);
        let (mut r, mut n) = (self.pos, self.vel);
        for _ in 0..steps {
            let l = t;
            let u = k * (to - r) - c * n;
            r = e + 0.001 * l / 2.;
            n = t + 0.001 * u / 2.;
            let cv = n;
            let f = k * (to - r) - c * n;
            r = e + 0.001 * cv / 2.;
            n = t + 0.001 * f / 2.;
            let d = n;
            let p = k * (to - r) - c * n;
            r = e + 0.001 * d / 2.;
            n = t + 0.001 * p / 2.;
            let h = n;
            let m = k * (to - r) - c * n;
            r = e + 0.001 * d / 2.;
            n = t + 0.001 * p / 2.;
            let v = (u + 2. * (f + p) + m) / 6.;
            e += (l + 2. * (cv + d) + h) / 6. * 0.001;
            t += 0.001 * v;
        }
        self.last_ms = now;
        self.pos = e;
        self.vel = t;
        if t.abs() <= 0.001 && (to - e).abs() <= 0.001 {
            self.pos = to;
            self.active = false;
        }
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub x: Spring,
    pub y: Spring,
    pub pressed: bool,
    pub dragging: bool,
    pub drag_start: (f32, f32),
    pub offset: (f32, f32),
    pub last_move: (f32, f32),
    pub last_move_ms: i64,
    pub velocity: (f32, f32),
    pub resizing: Option<(f32, f32, f32)>,
    pub width_anim: Option<(f32, i64)>,
}

impl Default for Motion {
    fn default() -> Self {
        Self::new()
    }
}

impl Motion {
    pub const fn new() -> Self {
        Self {
            x: Spring::at(0.),
            y: Spring::at(0.),
            pressed: false,
            dragging: false,
            drag_start: (0., 0.),
            offset: (0., 0.),
            last_move: (0., 0.),
            last_move_ms: 0,
            velocity: (0., 0.),
            resizing: None,
            width_anim: None,
        }
    }

    pub fn animating(&self) -> bool {
        self.x.active || self.y.active
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Saved {
    pub corner: Corner,
    pub width: f32,
}

thread_local! {
    pub static SAVED: Cell<Option<Saved>> = const { Cell::new(None) };
    pub static MOTION: Cell<Motion> = const { Cell::new(Motion::new()) };
    pub static EPOCH: std::time::Instant = std::time::Instant::now();
    pub static CLOCK: Cell<Option<i64>> = const { Cell::new(None) };
}

pub fn freeze_clock(ms: Option<i64>) {
    CLOCK.with(|c| c.set(ms));
}

pub fn now_ms() -> i64 {
    CLOCK
        .with(Cell::get)
        .unwrap_or_else(|| EPOCH.with(|e| e.elapsed().as_millis() as i64))
}

impl Corner {
    pub fn key(self) -> &'static str {
        match self {
            Self::TopLeft => "topLeft",
            Self::TopRight => "topRight",
            Self::BottomLeft => "bottomLeft",
            Self::BottomRight => "bottomRight",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "topLeft" => Self::TopLeft,
            "topRight" => Self::TopRight,
            "bottomLeft" => Self::BottomLeft,
            "bottomRight" => Self::BottomRight,
            _ => return None,
        })
    }

    pub fn grows_left(self) -> bool {
        matches!(self, Self::TopRight | Self::BottomRight)
    }
}

pub fn store_path() -> Option<std::path::PathBuf> {
    phoenix_base::paths::config_file("pip.json")
}

pub fn parse_saved(v: &serde_json::Value) -> Saved {
    let corner = v
        .get("openPosition")
        .and_then(|c| c.as_str())
        .and_then(Corner::from_key)
        .unwrap_or(Corner::BottomRight);
    let width = v
        .get("pipWidths")
        .and_then(|w| w.get("0"))
        .and_then(serde_json::Value::as_f64)
        .map_or(PIP_W, |w| (w as f32).clamp(MIN_W, MAX_W));
    Saved { corner, width }
}

pub fn saved_json(s: Saved) -> serde_json::Value {
    serde_json::json!({ "openPosition": s.corner.key(), "pipWidths": { "0": s.width, "1": 160 } })
}

pub fn saved() -> Saved {
    if let Some(s) = SAVED.with(Cell::get) {
        return s;
    }
    let s = store_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .map_or(
            Saved {
                corner: Corner::BottomRight,
                width: PIP_W,
            },
            |v| parse_saved(&v),
        );
    SAVED.with(|c| c.set(Some(s)));
    s
}

pub fn store(s: Saved) {
    if SAVED.with(Cell::get) == Some(s) {
        return;
    }
    SAVED.with(|c| c.set(Some(s)));
    if CLOCK.with(Cell::get).is_some() {
        return;
    }
    if let Some(p) = store_path()
        && let Ok(data) = serde_json::to_vec(&saved_json(s))
    {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, data);
    }
}

pub fn position() -> (f32, f32) {
    let m = MOTION.with(Cell::get);
    (m.x.pos as f32, m.y.pos as f32)
}

pub fn width() -> f32 {
    saved().width
}

pub fn height_for(width: f32) -> f32 {
    width * 9. / 16.
}

pub fn width_at(from: f32, to: f32, elapsed_ms: i64) -> Option<f32> {
    let t = elapsed_ms as f32 / WIDTH_MS;
    (t < 1.).then(|| {
        from + (to - from) * phoenix_ui_kit::hover::cubic_bezier(0.42, 0., 0.58, 1.)(t.max(0.))
    })
}

pub fn snap_width(width: f32, max_x: f32) -> f32 {
    let step = |w: f32| ((w / WIDTH_STEP).round() * WIDTH_STEP).clamp(MIN_W, MAX_W);
    step(width).min(step(max_x - (EDGE_LEFT + EDGE_RIGHT)))
}

pub fn corner() -> Corner {
    saved().corner
}

pub fn set_corner(corner: Corner) {
    store(Saved { corner, ..saved() });
}

pub fn set_width(width: f32) {
    store(Saved { width, ..saved() });
}

pub fn translate(x: f32, y: f32, vw: f32, vh: f32, (w, h): (f32, f32)) -> (f32, f32) {
    let x = if x < 0. {
        0.
    } else if x > vw - w {
        vw - w
    } else {
        x
    };
    let y = if y < 0. {
        0.
    } else if y > vh - h {
        vh - h
    } else {
        y
    };
    (x, y)
}

pub fn corner_position(corner: Corner, vw: f32, vh: f32, (w, h): (f32, f32)) -> (f32, f32) {
    let top = EDGE_TOP.round();
    let bottom = (vh - EDGE_BOTTOM - h).round();
    let left = EDGE_LEFT.round();
    let right = (vw - EDGE_RIGHT - w).round();
    let (x, y) = match corner {
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    };
    translate(x, y, vw, vh, (w, h))
}

pub fn release_corner(mouse: (f32, f32), velocity: (f32, f32), vw: f32, vh: f32) -> Corner {
    let x = mouse.0 + THROW_MS * velocity.0;
    let y = mouse.1 + THROW_MS * velocity.1;
    match (x > vw / 2., y > vh / 2.) {
        (false, false) => Corner::TopLeft,
        (true, false) => Corner::TopRight,
        (false, true) => Corner::BottomLeft,
        (true, true) => Corner::BottomRight,
    }
}

pub fn has_watched_stream<H: AppHost>(app: &H, ch_id: Id) -> bool {
    app.channel(ch_id).is_some_and(|ch| {
        ch.voice_users.iter().any(|&u| {
            let f = flags(u);
            f.stream
                && app
                    .stream_key(u)
                    .is_some_and(|k| app.voice().watching.contains(&k))
        })
    })
}

pub fn has_active_video<H: AppHost>(app: &H, ch_id: Id) -> bool {
    app.channel(ch_id).is_some_and(|ch| {
        ch.voice_users
            .iter()
            .any(|&u| flags(u).video && !app.user_video_disabled(u))
    })
}

pub fn active<H: AppHost>(app: &H) -> bool {
    app.voice_channel()
        .is_some_and(|ch| has_watched_stream(app, ch) || has_active_video(app, ch))
        && !app.call_view_active()
        && !app.call_popout_open()
}

thread_local! {
    static PREFERRED: std::cell::Cell<Option<Id>> = const { std::cell::Cell::new(None) };
}

pub fn watched_streams<H: AppHost>(app: &H, ch_id: Id) -> Vec<Id> {
    let Some(ch) = app.channel(ch_id) else {
        return Vec::new();
    };
    ch.voice_users
        .iter()
        .copied()
        .filter(|&u| {
            u != app.me().id
                && flags(u).stream
                && app
                    .stream_key(u)
                    .is_some_and(|k| app.voice().watching.contains(&k))
        })
        .collect()
}

pub fn prefer_stream(user: Id) {
    PREFERRED.with(|p| p.set(Some(user)));
}

pub fn select_subject<H: AppHost>(app: &H, ch_id: Id) -> Option<(Id, bool)> {
    let ch = app.channel(ch_id)?;
    let users = &ch.voice_users;
    if users.is_empty() {
        return Some((app.me().id, false));
    }
    if let Some(u) = PREFERRED
        .with(std::cell::Cell::get)
        .filter(|u| watched_streams(app, ch_id).contains(u))
    {
        return Some((u, true));
    }
    if let Some(&u) = users.iter().find(|&&u| {
        flags(u).stream
            && app
                .stream_key(u)
                .is_some_and(|k| app.voice().watching.contains(&k))
    }) {
        return Some((u, true));
    }
    if let Some(&u) = users.iter().find(|&&u| flags(u).video) {
        return Some((u, false));
    }
    if let Some(&u) = users.iter().find(|&&u| app.voice().is_speaking(u)) {
        return Some((u, false));
    }
    if let Some(&u) = users.iter().find(|&&u| u != app.me().id) {
        return Some((u, false));
    }
    Some((users[0], false))
}
