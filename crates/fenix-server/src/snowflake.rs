//! Discord-style snowflakes: 42 bits of milliseconds since the Discord epoch, 10 bits of worker,
//! 12 bits of sequence. The client derives timestamps from ids, so the epoch must match.

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const EPOCH_MS: u64 = 1_420_070_400_000;

pub struct Snowflakes {
    worker: u64,
    state: Mutex<(u64, u64)>,
}

impl Snowflakes {
    pub fn new(worker: u16) -> Self {
        Self {
            worker: u64::from(worker & 0x3ff),
            state: Mutex::new((0, 0)),
        }
    }

    pub fn next(&self) -> u64 {
        let mut st = self.state.lock().expect("snowflake lock");
        let mut now = now_ms().saturating_sub(EPOCH_MS);
        if now <= st.0 {
            st.1 += 1;
            if st.1 > 0xfff {
                now = st.0 + 1;
                st.1 = 0;
            } else {
                now = st.0;
            }
        } else {
            st.1 = 0;
        }
        st.0 = now;
        (now << 22) | (self.worker << 12) | st.1
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn timestamp_ms(id: u64) -> u64 {
    (id >> 22) + EPOCH_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_increase_and_carry_their_time() {
        let s = Snowflakes::new(1);
        let mut last = 0;
        for _ in 0..10_000 {
            let id = s.next();
            assert!(id > last);
            last = id;
        }
        let t = timestamp_ms(last);
        assert!(t.abs_diff(now_ms()) < 5_000);
    }
}
