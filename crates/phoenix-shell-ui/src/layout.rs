use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

pub fn shaken(body: AnyElement, offset: Option<(f32, f32)>) -> AnyElement {
    let (sx, sy) = offset.unwrap_or((0., 0.));
    div()
        .size_full()
        .relative()
        .left(px(sx))
        .top(px(sy))
        .child(body)
        .into_any_element()
}
