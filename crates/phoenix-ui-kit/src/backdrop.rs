use gpui::{Corners, IntoElement, Pixels, Styled};

pub fn blur(radius: Pixels, sigma: Pixels) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| window.paint_backdrop_blur(bounds, Corners::all(radius), sigma),
    )
    .absolute()
    .inset_0()
}
