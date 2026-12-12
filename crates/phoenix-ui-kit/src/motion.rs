thread_local! {
    static HOVER: std::cell::Cell<Option<(u64, std::time::Instant)>> = const { std::cell::Cell::new(None) };
    static PAINTED: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) };
}

pub const REDUCED_MOTION_HOVER_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

pub fn clear() {
    HOVER.with(|h| h.set(None));
}

pub fn sweep(frame: u64) {
    let Some((key, _)) = HOVER.with(|h| h.get()) else {
        return;
    };
    let seen = PAINTED
        .with(|p| p.get())
        .filter(|(k, _)| *k == key)
        .map(|(_, f)| f);
    if seen.is_none_or(|f| f + 1 < frame) {
        clear();
    }
}

pub fn mark_painted(key: u64) {
    PAINTED.with(|p| p.set(Some((key, crate::hover::frame()))));
}

pub fn guard(key: u64) -> gpui::AnyElement {
    use gpui::{IntoElement, Styled};
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            if hovered(key) {
                mark_painted(key);
                if !hitbox.is_hovered(window) {
                    clear();
                    window.refresh();
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

pub fn may_animate(
    focused: bool,
    reduced: bool,
    hovered: Option<std::time::Duration>,
    only_hover: bool,
) -> bool {
    let wanted = focused && (hovered.is_some() || (!reduced && !only_hover));
    wanted && (!reduced || hovered.is_some_and(|held| held >= REDUCED_MOTION_HOVER_DELAY))
}

pub fn held(key: u64) -> Option<std::time::Duration> {
    HOVER
        .with(|h| h.get())
        .filter(|(k, _)| *k == key)
        .map(|(_, at)| at.elapsed())
}

pub fn hover_key(kind: u8, id: u64) -> u64 {
    ((kind as u64) << 56) ^ id
}

pub fn hovered(key: u64) -> bool {
    HOVER.with(|h| h.get()).is_some_and(|(k, _)| k == key)
}

pub fn store_hover(key: u64, hovered: bool) -> bool {
    HOVER.with(|h| {
        let cur = h.get();
        let next = if hovered {
            Some(
                cur.filter(|(k, _)| *k == key)
                    .unwrap_or_else(|| (key, std::time::Instant::now())),
            )
        } else if cur.is_some_and(|(k, _)| k == key) {
            None
        } else {
            cur
        };
        h.set(next);
        cur.map(|(k, _)| k) != next.map(|(k, _)| k)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn animation_follows_the_client_gate() {
        use std::time::Duration;
        let held = Some(Duration::from_millis(1200));
        let quick = Some(Duration::from_millis(300));
        assert!(super::may_animate(true, false, None, false));
        assert!(!super::may_animate(false, false, None, false));
        assert!(!super::may_animate(false, false, held, true));
        assert!(!super::may_animate(true, false, None, true));
        assert!(super::may_animate(true, false, quick, true));
        assert!(!super::may_animate(true, true, None, false));
        assert!(!super::may_animate(true, true, quick, true));
        assert!(super::may_animate(true, true, held, true));
    }

    #[test]
    fn hover_changes_are_stored_once() {
        assert!(super::store_hover(super::hover_key(1, 5), true));
        assert!(!super::store_hover(super::hover_key(1, 5), true));
        assert!(super::store_hover(super::hover_key(1, 5), false));
    }
}
