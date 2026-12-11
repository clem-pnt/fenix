pub use phoenix_home_ui::nitro::model::*;
pub use phoenix_home_ui::nitro::page::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_new_follows_the_client_card_order() {
        let ids: Vec<&str> = perks(Some(1.2)).iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            [
                "quest-orb-multiplier",
                "file-upload",
                "display-name-styles",
                "client-themes",
                "permadecos",
                "custom-app-icons"
            ]
        );
        assert_eq!(perks(None).len(), 5);
        assert!(perks(Some(1.2))[0].description.contains("1"));
        assert_eq!(perks(None)[0].cta, None);
    }

    #[test]
    fn tenure_badge_follows_the_client_tiers() {
        let since = chrono::DateTime::parse_from_rfc3339("2026-08-16T22:21:22Z")
            .unwrap()
            .timestamp();
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-28T12:00:00Z")
            .unwrap()
            .timestamp();
        let (tier, next) = tenure(since, now).unwrap();
        assert_eq!(tier, 1);
        let (n, days) = next.unwrap();
        assert_eq!(n, 2);
        assert_eq!((days as f64 / 30.4375).ceil() as i64, 3);
        assert_eq!(tenure(since, since + 86_400), None);
    }

    #[test]
    fn whats_new_grid_follows_the_container_queries() {
        assert_eq!(grid_columns(881.67).0, 2);
        assert_eq!(grid_columns(960.).0, 3);
        assert_eq!(grid_columns(700.).0, 1);
        let (cols, w) = grid_columns(881.67);
        let card = (w.unwrap() - 24. * (cols - 1) as f32) / cols as f32;
        assert!((card - 396.835).abs() < 0.01);
        assert_eq!(grid_columns(1600.).1, Some(1200.));
    }
}
