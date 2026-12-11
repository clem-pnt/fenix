use chrono::{DateTime, Utc};
use phoenix_api::{models::IncidentsData, rest::guild_manage::NewChannelKind};
use phoenix_model::ChannelKind;

pub fn new_kind(k: ChannelKind) -> NewChannelKind {
    match k {
        ChannelKind::Text => NewChannelKind::Text,
        ChannelKind::Voice => NewChannelKind::Voice,
        ChannelKind::Announcement => NewChannelKind::Announcement,
        ChannelKind::Forum => NewChannelKind::Forum,
        ChannelKind::Stage => NewChannelKind::Stage,
        ChannelKind::Category => NewChannelKind::Category,
    }
}

pub fn incident_active(until: Option<&str>, now: DateTime<Utc>) -> bool {
    until
        .and_then(|u| DateTime::parse_from_rfc3339(u).ok())
        .is_some_and(|t| t > now)
}

pub fn lockdown(i: &IncidentsData, now: DateTime<Utc>) -> bool {
    incident_active(i.dms_disabled_until.as_deref(), now)
        || incident_active(i.invites_disabled_until.as_deref(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockdown_follows_the_future_pause_dates() {
        let now = DateTime::parse_from_rfc3339("2026-11-26T12:00:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let mut i = IncidentsData {
            invites_disabled_until: Some("2026-01-23T19:31:24.511000+00:00".into()),
            ..Default::default()
        };
        assert!(!lockdown(&i, now));
        i.dms_disabled_until = Some("2026-11-26T14:00:00.000000+00:00".into());
        assert!(lockdown(&i, now));
        assert!(!incident_active(Some("garbage"), now) && !incident_active(None, now));
    }
}
