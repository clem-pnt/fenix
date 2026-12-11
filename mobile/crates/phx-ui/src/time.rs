//! Dates : analyse ISO 8601 et formats d'affichage Discord (français).

/// Millisecondes Unix depuis "2026-12-03T14:32:00.000000+00:00".
pub fn parse_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 { return None; }
    let n = |a: usize, l: usize| s.get(a..a + l)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    let mut ms = 0;
    let mut i = 19;
    if b.get(19) == Some(&b'.') {
        i = 20; let st = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1; }
        let frac = &s[st..i.min(st + 3)];
        ms = frac.parse::<i64>().unwrap_or(0) * 10i64.pow(3 - frac.len() as u32);
    }
    let mut off = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        let sign = if b[i] == b'-' { -1 } else { 1 };
        off = sign * (n(i + 1, 2).unwrap_or(0) * 60 + n(i + 4, 2).unwrap_or(0));
    }
    Some((days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se - off * 60) * 1000 + ms)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Horodatage ISO 8601 UTC actuel (modifications locales).
pub fn iso_now() -> String {
    let t = now_ms();
    let (y, m, d) = civil(t.div_euclid(86_400_000));
    let s = t.rem_euclid(86_400_000) / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}000+00:00", s / 3600, s / 60 % 60, s % 60, t.rem_euclid(1000))
}

pub fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// Décalage local en minutes (heure de Paris, règles UE) — remplacé par le fuseau système sur Android.
pub fn paris_offset_min(utc_ms: i64) -> i64 {
    let days = utc_ms.div_euclid(86_400_000);
    let (y, _, _) = civil(days);
    let last_sunday = |m: i64| { let d31 = days_from_civil(y, m, 31); d31 - (d31 + 4).rem_euclid(7) };
    let start = last_sunday(3) * 86_400_000 + 3_600_000;
    let end = last_sunday(10) * 86_400_000 + 3_600_000;
    if utc_ms >= start && utc_ms < end { 120 } else { 60 }
}

pub struct Clock { pub now: i64, pub fixed_offset: Option<i64> }
impl Clock {
    pub fn offset(&self, t: i64) -> i64 { self.fixed_offset.unwrap_or_else(|| paris_offset_min(t)) }
    fn local(&self, t: i64) -> (i64, i64, i64, i64, i64) {
        let l = t + self.offset(t) * 60_000;
        let days = l.div_euclid(86_400_000);
        let (y, m, d) = civil(days);
        let r = l.rem_euclid(86_400_000) / 60_000;
        (y, m, d, r / 60, r % 60)
    }
    pub fn local_day(&self, t: i64) -> i64 { (t + self.offset(t) * 60_000).div_euclid(86_400_000) }
    /// En-tête de message : "14:32", "Hier à 14:32", "28/11/2026 14:32".
    pub fn message_stamp(&self, t: i64) -> String {
        let (y, m, d, h, mi) = self.local(t);
        let today = self.local_day(self.now);
        let day = self.local_day(t);
        if day == today { format!("{h:02}:{mi:02}") }
        else if day == today - 1 { format!("Hier à {h:02}:{mi:02}") }
        else { format!("{d:02}/{m:02}/{y} {h:02}:{mi:02}") }
    }
    pub fn hm(&self, t: i64) -> String { let (_, _, _, h, mi) = self.local(t); format!("{h:02}:{mi:02}") }
    /// Séparateur de jour : "3 décembre 2026".
    pub fn day_label(&self, t: i64) -> String {
        const M: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
        let (y, m, d, _, _) = self.local(t);
        format!("{d} {} {y}", M[(m - 1) as usize])
    }
    /// Horodatage court pour la liste des MP : "14:32", "hier", "3 j", "2 sem."
    pub fn short_ago(&self, t: i64) -> String {
        let mins = (self.now - t) / 60_000;
        if mins < 1 { "maintenant".into() }
        else if mins < 60 { format!("{mins} min") }
        else if mins < 60 * 24 { format!("{} h", mins / 60) }
        else if mins < 60 * 24 * 30 { format!("{} j", mins / 1440) }
        else if mins < 60 * 24 * 365 { format!("{}mo", mins / 43200) }
        else { format!("{} a", mins / 525600) }
    }
}

const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const JOURS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];

impl Clock {
    /// Horodatage Discord `<t:secs:style>` en français (t, T, d, D, f, F, R).
    pub fn discord_stamp(&self, secs: i64, style: char) -> String {
        let t = secs.saturating_mul(1000);
        let (y, m, d, h, mi) = self.local(t);
        let sec = secs.rem_euclid(60);
        let mois = MOIS[(m - 1) as usize];
        let jour = JOURS[(self.local_day(t) + 4).rem_euclid(7) as usize];
        match style {
            't' => format!("{h:02}:{mi:02}"),
            'T' => format!("{h:02}:{mi:02}:{sec:02}"),
            'd' => format!("{d:02}/{m:02}/{y}"),
            'D' => format!("{d} {mois} {y}"),
            'F' => format!("{jour} {d} {mois} {y} à {h:02}:{mi:02}"),
            'R' => self.relatif(t),
            _ => format!("{d} {mois} {y} à {h:02}:{mi:02}"),
        }
    }

    /// « il y a 2 heures », « dans 3 jours » (seuils de moment.js, comme Discord).
    fn relatif(&self, t: i64) -> String {
        let diff = (self.now - t) as f64 / 1000.0;
        let futur = diff < 0.0;
        let s = diff.abs();
        let (m, h, j) = (s / 60.0, s / 3600.0, s / 86400.0);
        let r = |x: f64| x.round() as i64;
        let corps = if s < 45.0 { "quelques secondes".to_string() }
            else if s < 90.0 { "une minute".into() }
            else if m < 45.0 { format!("{} minutes", r(m)) }
            else if m < 90.0 { "une heure".into() }
            else if h < 22.0 { format!("{} heures", r(h)) }
            else if h < 36.0 { "un jour".into() }
            else if j < 26.0 { format!("{} jours", r(j)) }
            else if j < 45.0 { "un mois".into() }
            else if j < 320.0 { format!("{} mois", r(j / 30.4)) }
            else if j < 548.0 { "un an".into() }
            else { format!("{} ans", r(j / 365.25)) };
        if futur { format!("dans {corps}") } else { format!("il y a {corps}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso() {
        assert_eq!(parse_iso("1970-01-01T00:00:00.000+00:00"), Some(0));
        assert_eq!(parse_iso("2026-12-03T14:32:00.500000+00:00"), Some(1796308320500));
        let c = Clock { now: 1796308320500, fixed_offset: Some(60) };
        assert_eq!(c.message_stamp(1796308320500), "15:32");
        assert_eq!(c.day_label(1796308320500), "3 décembre 2026");
    }
    #[test]
    fn horodatages_discord() {
        let c = Clock { now: 1796308320_000, fixed_offset: Some(60) }; // jeudi 3 décembre 2026, 15:32 locale
        let t = 1796308320;
        assert_eq!(c.discord_stamp(t, 't'), "15:32");
        assert_eq!(c.discord_stamp(t + 5, 'T'), "15:32:05");
        assert_eq!(c.discord_stamp(t, 'd'), "03/12/2026");
        assert_eq!(c.discord_stamp(t, 'D'), "3 décembre 2026");
        assert_eq!(c.discord_stamp(t, 'f'), "3 décembre 2026 à 15:32");
        assert_eq!(c.discord_stamp(t, 'F'), "jeudi 3 décembre 2026 à 15:32");
        assert_eq!(c.discord_stamp(t - 7200, 'R'), "il y a 2 heures");
        assert_eq!(c.discord_stamp(t + 3 * 86400, 'R'), "dans 3 jours");
        assert_eq!(c.discord_stamp(t - 10, 'R'), "il y a quelques secondes");
        assert_eq!(c.discord_stamp(t - 60, 'R'), "il y a une minute");
        assert_eq!(c.discord_stamp(t - 400 * 86400, 'R'), "il y a un an");
        assert_eq!(c.discord_stamp(0, 'F'), "jeudi 1 janvier 1970 à 01:00");
    }
}
