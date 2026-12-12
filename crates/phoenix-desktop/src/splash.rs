use std::sync::{Arc, OnceLock};

use gpui::{
    App, AppContext, Bounds, Context, FontWeight, IntoElement, ParentElement, Render, Styled,
    Window, WindowBounds, WindowDecorations, WindowHandle, WindowKind, WindowOptions, div, img, px,
    rgb, size,
};

pub const SIZE: f32 = 300.;
const BACKGROUND: u32 = 0x282b30;
const STATUS: u32 = 0xffffff;

static SPINNER: OnceLock<Option<Arc<gpui::Image>>> = OnceLock::new();

/// Logo shown on the splash and boot screens.
static LOGO: &[u8] = include_bytes!("../assets/fenix-logo.png");

pub fn spinner() -> Option<Arc<gpui::Image>> {
    SPINNER
        .get_or_init(|| {
            Some(Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                LOGO.to_vec(),
            )))
        })
        .clone()
}

pub fn preload() {
    std::thread::Builder::new()
        .name("splash-assets".into())
        .spawn(|| {
            let _ = spinner();
        })
        .ok();
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    CheckingForUpdates,
    Starting,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::CheckingForUpdates => "Checking for updates\u{2026}",
            Status::Starting => "Starting\u{2026}",
        }
    }
}

pub struct Splash {
    pub status: Status,
}

impl Render for Splash {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let logo = match spinner() {
            Some(image) => img(image).size(px(200.)).into_any_element(),
            None => div().size(px(200.)).into_any_element(),
        };
        div()
            .size_full()
            .bg(rgb(BACKGROUND))
            .flex()
            .justify_center()
            .items_center()
            .pb(px(10.))
            .font_family(phoenix_text::fonts::ui_family())
            .child(
                div().flex().flex_col().items_center().child(logo).child(
                    div()
                        .relative()
                        .top(px(-30.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(19.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(STATUS))
                                .child(self.status.text()),
                        )
                        .child(div().mt(px(10.)).h(px(8.))),
                ),
            )
    }
}

pub fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(SIZE), px(SIZE)),
            cx,
        ))),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(phoenix_base::APP_ID.into()),
        window_background: gpui::WindowBackgroundAppearance::Opaque,
        ..Default::default()
    }
}

pub fn open(cx: &mut App) -> Option<WindowHandle<Splash>> {
    cx.open_window(window_options(cx), |_, cx| {
        cx.new(|_| Splash {
            status: Status::CheckingForUpdates,
        })
    })
    .ok()
}

pub fn set_status(handle: WindowHandle<Splash>, status: Status, cx: &mut App) {
    let _ = handle.update(cx, |s, _, cx| {
        s.status = status;
        cx.notify();
    });
}

pub fn close(handle: WindowHandle<Splash>, cx: &mut App) {
    let _ = handle.update(cx, |_, window, _| window.remove_window());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_texts_match_the_client_splash() {
        assert_eq!(Status::CheckingForUpdates.text(), "Checking for updates…");
        assert_eq!(Status::Starting.text(), "Starting…");
    }
}
