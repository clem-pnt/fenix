pub const REMINDERS: [(&str, Option<u64>); 4] = [
    ("msg.remind.30m", Some(1800)),
    ("msg.remind.1h", Some(3600)),
    ("msg.remind.4h", Some(14_400)),
    ("msg.remind.tomorrow", None),
];

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn tomorrow_9am(now: chrono::DateTime<chrono::Local>) -> u64 {
    use chrono::{Duration, TimeZone};
    let day = now.date_naive() + Duration::days(1);
    let t = day.and_hms_opt(9, 0, 0).expect("valid time");
    chrono::Local
        .from_local_datetime(&t)
        .earliest()
        .map(|d| d.timestamp() as u64)
        .unwrap_or(now.timestamp() as u64 + 86_400)
}

pub fn next_monday_9am(now: chrono::DateTime<chrono::Local>) -> Option<u64> {
    use chrono::{Datelike, Duration, TimeZone};
    let ahead = 7 - now.weekday().num_days_from_monday() as i64;
    if ahead == 1 {
        return None;
    }
    let t = (now.date_naive() + Duration::days(ahead)).and_hms_opt(9, 0, 0)?;
    chrono::Local
        .from_local_datetime(&t)
        .earliest()
        .map(|d| d.timestamp() as u64)
}

pub fn due_for(secs: Option<u64>) -> u64 {
    match secs {
        Some(s) => now_unix() + s,
        None => tomorrow_9am(chrono::Local::now()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn tomorrow_is_9am() {
        let now = chrono::Local
            .with_ymd_and_hms(2026, 3, 10, 22, 15, 0)
            .unwrap();
        let t = tomorrow_9am(now);
        let d = chrono::Local.timestamp_opt(t as i64, 0).unwrap();
        assert_eq!(d.format("%Y-%m-%d %H:%M").to_string(), "2026-03-11 09:00");
    }
}
