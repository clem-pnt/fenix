use crate::state::ModKind;

pub const TIMEOUTS: [(&str, u64); 6] = [
    ("mod.timeout.60s", 60),
    ("mod.timeout.5m", 300),
    ("mod.timeout.10m", 600),
    ("mod.timeout.1h", 3600),
    ("mod.timeout.1d", 86_400),
    ("mod.timeout.1w", 604_800),
];

pub const BAN_HISTORY: [(&str, u32); 7] = [
    ("mod.ban.none", 0),
    ("mod.ban.1h", 3600),
    ("mod.ban.6h", 21_600),
    ("mod.ban.12h", 43_200),
    ("mod.ban.24h", 86_400),
    ("mod.ban.3d", 259_200),
    ("mod.ban.7d", 604_800),
];

pub const BAN_DEFAULT_DELETE: u32 = 3600;

pub const BAN_REASONS: [&str; 4] = [
    "mod2.reason_spam",
    "mod2.reason_hacked",
    "mod2.reason_rules",
    "mod2.reason_other",
];

pub const REASON_MAX: usize = 512;

pub fn reason_area_key(kind: ModKind) -> &'static str {
    match kind {
        ModKind::Timeout(_) => "mod-reason-timeout",
        ModKind::Kick => "mod-reason-kick",
        ModKind::Ban(_) => "mod-reason-ban",
    }
}

pub fn mod_reason(kind: ModKind, ban_pick: Option<usize>, typed: Option<&str>) -> Option<String> {
    let clip = |t: &str| t.chars().take(REASON_MAX).collect::<String>();
    let out = match kind {
        ModKind::Timeout(0) => return None,
        ModKind::Ban(_) => match ban_pick {
            Some(3) => typed
                .filter(|t| !t.is_empty())
                .map_or_else(|| "other".to_owned(), clip),
            Some(i) => phoenix_i18n::t!(BAN_REASONS[i.min(2)]).to_string(),
            None => String::new(),
        },
        _ => clip(typed.unwrap_or_default()),
    };
    Some(out).filter(|r| !r.trim().is_empty())
}

pub fn countdown_label(secs: i64, units: [&str; 4]) -> String {
    let s = secs.max(1);
    let (d, h, m, sec) = (s / 86_400, s / 3600 % 24, s / 60 % 60, s % 60);
    let parts: Vec<(i64, &str)> = if d > 0 {
        vec![(d, units[0]), (h, units[1]), (m, units[2]), (sec, units[3])]
    } else {
        vec![(h, units[1]), (m, units[2]), (sec, units[3])]
    };
    parts
        .into_iter()
        .map(|(v, u)| format!(" {v:02}{u}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{BAN_DEFAULT_DELETE, ModKind, countdown_label, mod_reason};

    #[test]
    fn moderation_reasons_follow_the_client() {
        assert_eq!(BAN_DEFAULT_DELETE, 3600);
        assert_eq!(mod_reason(ModKind::Kick, None, Some("  ")), None);
        assert_eq!(
            mod_reason(ModKind::Kick, None, Some("spam")).as_deref(),
            Some("spam")
        );
        assert_eq!(
            mod_reason(ModKind::Ban(0), Some(3), None).as_deref(),
            Some("other")
        );
        assert_eq!(
            mod_reason(ModKind::Ban(0), Some(3), Some("raid")).as_deref(),
            Some("raid")
        );
        assert!(mod_reason(ModKind::Ban(0), Some(0), None).is_some());
        assert_eq!(mod_reason(ModKind::Ban(0), None, None), None);
        assert_eq!(mod_reason(ModKind::Timeout(0), None, Some("x")), None);
        assert_eq!(
            mod_reason(ModKind::Timeout(60), None, Some(&"a".repeat(600))).map(|r| r.len()),
            Some(512)
        );
        let u = ["d", "h", "m", "s"];
        assert_eq!(countdown_label(59, u), " 00h 00m 59s");
        assert_eq!(countdown_label(3 * 3600 + 5, u), " 03h 00m 05s");
        assert_eq!(countdown_label(2 * 86_400 + 61, u), " 02d 00h 01m 01s");
        assert_eq!(countdown_label(-4, u), " 00h 00m 01s");
    }
}
