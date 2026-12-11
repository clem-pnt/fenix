//! Telling guild co-members and friends when someone's visible status changes.

use crate::{Shared, views};

/// Announces `user`'s status if it differs from `before` (what others saw until now).
pub async fn announce(s: &Shared, user: u64, before: &'static str) {
    let now = s.hub.status(user);
    if now == before {
        return;
    }
    match s.db.run(move |c| views::presence_audience(c, user)).await {
        Ok(audience) => s.hub.send_to(
            &audience,
            "PRESENCE_UPDATE",
            &views::presence(user, now, None),
        ),
        Err(e) => tracing::warn!("presence audience of {user}: {e:#}"),
    }
}
