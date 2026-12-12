use std::collections::HashMap;
use std::sync::OnceLock;

use parking_lot::Mutex;
use phoenix_model::Id;
use phoenix_voice::audio::effects::Handle;

pub use crate::prefs::perceptual;

pub fn sound_url(id: Id) -> String {
    let base =
        phoenix_api::instance::base().unwrap_or_else(|| phoenix_api::instance::DEFAULT.to_owned());
    format!("{base}/soundboard-sounds/{}", id.0)
}

pub fn playback_volume(sound_volume: f32, setting: f32, output_volume: u32) -> f32 {
    (sound_volume
        * (perceptual(setting) / 100.)
        * crate::prefs::amplitude(output_volume as f32).min(1.))
    .clamp(0., 1.)
}

#[derive(Default)]
struct Playing {
    users: HashMap<Id, u32>,
    sounds: HashMap<Id, u32>,
    handles: Vec<Handle>,
    generation: u64,
}

fn playing() -> &'static Mutex<Playing> {
    static P: OnceLock<Mutex<Playing>> = OnceLock::new();
    P.get_or_init(Default::default)
}

pub fn is_user_playing(user: Id) -> bool {
    playing().lock().users.get(&user).is_some_and(|n| *n > 0)
}

pub fn is_sound_playing(sound: Id) -> bool {
    playing().lock().sounds.get(&sound).is_some_and(|n| *n > 0)
}

pub fn generation() -> u64 {
    playing().lock().generation
}

pub fn start_if_current(generation: u64, start: impl FnOnce() -> Handle) -> bool {
    let mut p = playing().lock();
    if p.generation != generation {
        return false;
    }
    let h = start();
    p.handles.retain(|h| !h.is_stopped());
    p.handles.push(h);
    true
}

pub fn stop_playing() {
    let mut p = playing().lock();
    for h in p.handles.drain(..) {
        h.stop();
    }
    p.users.clear();
    p.sounds.clear();
    p.generation += 1;
}

pub fn mark(user: Id, sound: Id, delta: i32) {
    let mut g = playing().lock();
    let p = &mut *g;
    for (map, key) in [(&mut p.users, user), (&mut p.sounds, sound)] {
        let n = map.get(&key).copied().unwrap_or(0) as i32 + delta;
        if n <= 0 {
            map.remove(&key);
        } else {
            map.insert(key, n as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_matches_client_formula() {
        assert!((playback_volume(1., 100., 100) - 1.).abs() < 1e-6);
        assert!((perceptual(50.) - 0.5f32.powf(1. / 2.8) * 100.).abs() < 1e-4);
        assert!((playback_volume(0.5, 100., 200) - 0.5).abs() < 1e-6);
        assert_eq!(playback_volume(1., 0., 100), 0.);
        assert!((playback_volume(1., 100., 50) - 0.5f32.powf(2.8)).abs() < 1e-6);
    }

    #[test]
    fn playing_counts() {
        stop_playing();
        mark(Id(1), Id(2), 1);
        mark(Id(1), Id(3), 1);
        assert!(is_user_playing(Id(1)));
        assert!(is_sound_playing(Id(2)));
        mark(Id(1), Id(2), -1);
        assert!(is_user_playing(Id(1)));
        assert!(!is_sound_playing(Id(2)));
        stop_playing();
        assert!(!is_user_playing(Id(1)));
    }
}
