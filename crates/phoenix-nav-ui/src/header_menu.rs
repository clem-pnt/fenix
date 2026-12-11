use gpui::{Bounds, Pixels, Point};

pub fn closes_on_mouse_down(open: bool, sidebar: Bounds<Pixels>, pos: Point<Pixels>) -> bool {
    open && !sidebar.contains(&pos)
}

pub fn closes_on_escape(open: bool) -> bool {
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn sidebar() -> Bounds<Pixels> {
        Bounds::new(point(px(72.), px(0.)), size(px(240.), px(800.)))
    }

    #[test]
    fn a_click_outside_the_channel_sidebar_closes_the_menu() {
        assert!(closes_on_mouse_down(
            true,
            sidebar(),
            point(px(600.), px(300.))
        ));
        assert!(closes_on_mouse_down(
            true,
            sidebar(),
            point(px(20.), px(30.))
        ));
    }

    #[test]
    fn a_click_inside_the_sidebar_is_left_to_the_backdrop() {
        assert!(!closes_on_mouse_down(
            true,
            sidebar(),
            point(px(100.), px(20.))
        ));
    }

    #[test]
    fn nothing_closes_when_the_menu_is_shut() {
        assert!(!closes_on_mouse_down(
            false,
            sidebar(),
            point(px(600.), px(300.))
        ));
        assert!(!closes_on_escape(false));
        assert!(closes_on_escape(true));
    }
}
