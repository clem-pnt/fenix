use std::time::{Duration, Instant};

pub const DETECTED_DELAY: Duration = Duration::from_millis(1500);
pub const SILENT_DELAY: Duration = Duration::from_millis(5000);
pub const SILENCE_DB: f32 = -100.0;

#[derive(Debug, Default)]
pub struct SilenceWatch {
    silent: Option<bool>,
    since: Option<Instant>,
    committed: Option<bool>,
}

impl SilenceWatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn input_detected(&self) -> Option<bool> {
        self.committed
    }

    pub fn push(&mut self, raw_db: f32, now: Instant) -> Option<bool> {
        let silent = raw_db <= SILENCE_DB;
        if self.silent != Some(silent) {
            self.silent = Some(silent);
            self.since = Some(now);
        }
        let since = self.since?;
        let detected = !silent;
        let delay = if detected {
            DETECTED_DELAY
        } else {
            SILENT_DELAY
        };
        if self.committed != Some(detected) && now.duration_since(since) >= delay {
            self.committed = Some(detected);
            return Some(detected);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_reported_after_five_seconds_and_voice_after_one_and_a_half() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::new();
        assert_eq!(w.push(-100.0, t0), None);
        assert_eq!(w.push(-100.0, t0 + Duration::from_millis(4980)), None);
        assert_eq!(w.push(-100.0, t0 + SILENT_DELAY), Some(false));
        assert_eq!(w.push(-100.0, t0 + Duration::from_secs(9)), None);
        assert_eq!(w.input_detected(), Some(false));
        let t1 = t0 + Duration::from_secs(10);
        assert_eq!(w.push(-30.0, t1), None);
        assert_eq!(w.push(-30.0, t1 + Duration::from_millis(1480)), None);
        assert_eq!(w.push(-30.0, t1 + DETECTED_DELAY), Some(true));
        assert_eq!(w.input_detected(), Some(true));
    }

    #[test]
    fn a_short_blip_restarts_the_timer_like_the_client_timeout() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::new();
        w.push(-100.0, t0);
        w.push(-40.0, t0 + Duration::from_secs(3));
        w.push(-100.0, t0 + Duration::from_millis(3500));
        assert_eq!(w.push(-100.0, t0 + Duration::from_secs(6)), None);
        assert_eq!(
            w.push(-100.0, t0 + Duration::from_millis(8500)),
            Some(false)
        );
        w.reset();
        assert_eq!(w.input_detected(), None);
    }

    #[test]
    fn quiet_room_noise_counts_as_input() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::new();
        w.push(-85.0, t0);
        assert_eq!(w.push(-85.0, t0 + DETECTED_DELAY), Some(true));
    }
}
