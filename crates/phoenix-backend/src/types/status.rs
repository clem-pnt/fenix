use chrono::{Duration, Local};
use gpui::SharedString;
use phoenix_model::Id;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusEmoji {
    pub id: Option<Id>,
    pub name: SharedString,
    pub animated: bool,
}

impl StatusEmoji {
    pub fn token(&self) -> String {
        match self.id {
            Some(id) => format!(
                "<{}:{}:{}>",
                if self.animated { "a" } else { "" },
                self.name,
                id.0
            ),
            None => self.name.to_string(),
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        if let Some(e) = phoenix_text::emoji::parse_custom(token) {
            return Some(Self {
                id: Some(Id(e.id)),
                name: e.name,
                animated: e.animated,
            });
        }
        let t = token.trim();
        (!t.is_empty()).then(|| Self {
            id: None,
            name: t.to_owned().into(),
            animated: false,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusDraft {
    pub text: String,
    pub emoji: Option<StatusEmoji>,
    pub expires_at_ms: u64,
    pub created_at_ms: u64,
}

pub const MAX_LEN: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearAfter {
    Today,
    Hours4,
    Hours1,
    Minutes30,
    Never,
}

pub const EXPIRES_KEY: &str = "custom-status-expires";

pub const STEPS: [(ClearAfter, i64); 3] = [
    (ClearAfter::Minutes30, 1_800_000),
    (ClearAfter::Hours1, 3_600_000),
    (ClearAfter::Hours4, 14_400_000),
];

pub fn default_clear_after(expires_ms: Option<u64>, now: chrono::DateTime<Local>) -> ClearAfter {
    use chrono::{Datelike, TimeZone};
    let Some(e) = expires_ms else {
        return ClearAfter::Today;
    };
    if e == 0 {
        return ClearAfter::Never;
    }
    let Some(at) = Local.timestamp_millis_opt(e as i64).single() else {
        return ClearAfter::Today;
    };
    if (at.year(), at.month(), at.day()) != (now.year(), now.month(), now.day()) {
        return ClearAfter::Today;
    }
    let left = e as i64 - now.timestamp_millis();
    STEPS
        .iter()
        .find(|(_, ms)| left <= *ms)
        .map_or(ClearAfter::Today, |(c, _)| *c)
}

pub const CHOICES: [ClearAfter; 5] = [
    ClearAfter::Today,
    ClearAfter::Hours4,
    ClearAfter::Hours1,
    ClearAfter::Minutes30,
    ClearAfter::Never,
];

impl ClearAfter {
    pub fn duration(self) -> Option<Duration> {
        match self {
            Self::Today => {
                let now = Local::now();
                let next = (now.date_naive() + chrono::Days::new(1))
                    .and_time(now.time())
                    .and_local_timezone(Local)
                    .earliest();
                Some(next.map(|t| t - now).unwrap_or_else(|| Duration::hours(24)))
            }
            Self::Hours4 => Some(Duration::hours(4)),
            Self::Hours1 => Some(Duration::hours(1)),
            Self::Minutes30 => Some(Duration::minutes(30)),
            Self::Never => None,
        }
    }
}

pub fn draft(
    text: &str,
    emoji: Option<StatusEmoji>,
    clear_after: ClearAfter,
    now_ms: u64,
) -> Option<StatusDraft> {
    let text: String = text.trim().chars().take(MAX_LEN).collect();
    if text.is_empty() && emoji.is_none() {
        return None;
    }
    let expires_at_ms = clear_after
        .duration()
        .map(|d| now_ms.saturating_add(d.num_milliseconds().max(0) as u64))
        .unwrap_or(0);
    Some(StatusDraft {
        text,
        emoji,
        expires_at_ms,
        created_at_ms: now_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_carries_the_clear_after_deadline() {
        let now = 1_764_085_600_000;
        let d = draft("  Lunch  ", None, ClearAfter::Hours4, now).unwrap();
        assert_eq!(d.text, "Lunch");
        assert_eq!(d.expires_at_ms, now + 4 * 3_600_000);
        assert_eq!(d.created_at_ms, now);
        assert_eq!(
            draft("x", None, ClearAfter::Minutes30, now)
                .unwrap()
                .expires_at_ms,
            now + 1_800_000
        );
        assert_eq!(
            draft("x", None, ClearAfter::Hours1, now)
                .unwrap()
                .expires_at_ms,
            now + 3_600_000
        );
        assert_eq!(
            draft("x", None, ClearAfter::Never, now)
                .unwrap()
                .expires_at_ms,
            0
        );
        let today = draft("x", None, ClearAfter::Today, now)
            .unwrap()
            .expires_at_ms
            - now;
        assert!((23 * 3_600_000..=25 * 3_600_000).contains(&today));
        assert_eq!(draft("   ", None, ClearAfter::Today, now), None);
        let e = StatusEmoji {
            id: None,
            name: "\u{1f354}".into(),
            animated: false,
        };
        let only = draft("", Some(e.clone()), ClearAfter::Never, now).unwrap();
        assert_eq!((only.text.as_str(), only.emoji), ("", Some(e)));
        assert_eq!(
            draft(&"a".repeat(200), None, ClearAfter::Never, now)
                .unwrap()
                .text
                .len(),
            MAX_LEN
        );
    }

    #[test]
    fn emoji_tokens_round_trip() {
        let c = StatusEmoji::from_token("<a:dance:42>").unwrap();
        assert_eq!(
            c,
            StatusEmoji {
                id: Some(Id(42)),
                name: "dance".into(),
                animated: true
            }
        );
        assert_eq!(c.token(), "<a:dance:42>");
        assert_eq!(
            StatusEmoji::from_token("\u{1f980}").unwrap().token(),
            "\u{1f980}"
        );
        assert_eq!(StatusEmoji::from_token(" "), None);
    }

    #[test]
    fn default_duration_reads_the_current_expiry_like_the_client() {
        use chrono::TimeZone;
        let now = Local.with_ymd_and_hms(2026, 11, 25, 10, 0, 0).unwrap();
        let ms = |m: i64| Some((now.timestamp_millis() + m * 60_000) as u64);
        assert_eq!(default_clear_after(None, now), ClearAfter::Today);
        assert_eq!(default_clear_after(Some(0), now), ClearAfter::Never);
        assert_eq!(default_clear_after(ms(20), now), ClearAfter::Minutes30);
        assert_eq!(default_clear_after(ms(45), now), ClearAfter::Hours1);
        assert_eq!(default_clear_after(ms(200), now), ClearAfter::Hours4);
        assert_eq!(default_clear_after(ms(300), now), ClearAfter::Today);
        assert_eq!(default_clear_after(ms(24 * 60), now), ClearAfter::Today);
    }
}
