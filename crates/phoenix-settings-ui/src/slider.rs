use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    Bounds, Context, DispatchPhase, Div, ElementId, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, SharedString, Stateful, Styled, canvas,
    div, prelude::*, relative,
};
use phoenix_theme::{Palette, c, generated::idx, tok, z};

pub type OnSlide<H> = Rc<dyn Fn(&mut H, f32, bool, &mut Context<H>)>;

pub const TRACK: u32 = 0x4E5058;
pub const DB_MIN: f32 = -100.;

thread_local! {
    static BOUNDS: RefCell<HashMap<&'static str, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    static DRAG: Cell<Option<&'static str>> = const { Cell::new(None) };
}

fn eid(s: impl Into<String>) -> ElementId {
    ElementId::Name(SharedString::from(s.into()))
}

fn frac_at(id: &'static str, x: Pixels) -> Option<f32> {
    BOUNDS.with(|b| {
        let b = *b.borrow().get(id)?;
        let w = f32::from(b.size.width).max(1.);
        Some(((f32::from(x) - f32::from(b.origin.x)) / w).clamp(0., 1.))
    })
}

pub fn slider<H: 'static>(
    id: &'static str,
    frac: f32,
    bubble: SharedString,
    track: Option<(u32, u32)>,
    on_change: OnSlide<H>,
    cx: &mut Context<H>,
) -> Stateful<Div> {
    let frac = frac.clamp(0., 1.);
    let dragging = DRAG.with(Cell::get) == Some(id);
    let weak = cx.entity().downgrade();
    let paint_cb = on_change.clone();
    let probe = canvas(
        move |bounds, _, _| {
            BOUNDS.with(|b| b.borrow_mut().insert(id, bounds));
        },
        move |_, _, window, _| {
            if DRAG.with(Cell::get) != Some(id) {
                return;
            }
            let (w1, f1) = (weak.clone(), paint_cb.clone());
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || DRAG.with(Cell::get) != Some(id) {
                    return;
                }
                if let Some(f) = frac_at(id, ev.position.x) {
                    let _ = w1.update(cx, |a, cx| {
                        f1(a, f, false, cx);
                        cx.notify();
                    });
                }
            });
            let (w2, f2) = (weak.clone(), paint_cb.clone());
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || DRAG.with(Cell::get) != Some(id) {
                    return;
                }
                DRAG.with(|d| d.set(None));
                let f = frac_at(id, ev.position.x);
                let _ = w2.update(cx, |a, cx| {
                    if let Some(f) = f {
                        f2(a, f, true, cx);
                    }
                    cx.notify();
                });
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    let (lo, hi) = track.unwrap_or((Palette::BLURPLE, TRACK));
    div()
        .id(eid(format!("slider-{id}")))
        .when(phoenix_ui_kit::a11y::on(), |d| {
            d.role(gpui::Role::Slider)
                .aria_value(bubble.clone())
                .aria_numeric_value((frac * 100.).round() as f64)
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(100.)
        })
        .relative()
        .w_full()
        .h(z(24.))
        .cursor_pointer()
        .child(probe)
        .child(
            div()
                .absolute()
                .top(z(10.))
                .left_0()
                .w_full()
                .h(z(4.))
                .rounded(z(4.))
                .bg(c(hi))
                .child(div().h_full().w(relative(frac)).rounded(z(4.)).bg(c(lo))),
        )
        .child(
            div()
                .absolute()
                .top(z(4.))
                .left(relative(frac))
                .w(z(0.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .id(eid(format!("slider-{id}-grab")))
                        .relative()
                        .flex_none()
                        .size(z(16.))
                        .rounded_full()
                        .bg(gpui::white())
                        .border_1()
                        .border_color(c(tok(idx::BORDER_NORMAL)))
                        .shadow_sm()
                        .hover(|d| d.size(z(20.)).m(z(-2.)))
                        .when(dragging, |d| d.size(z(20.)).m(z(-2.)))
                        .when(dragging, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .bottom(z(30.))
                                    .left(z(-27.))
                                    .w(z(64.))
                                    .flex()
                                    .justify_center()
                                    .child(
                                        div()
                                            .px(z(8.))
                                            .py(z(4.))
                                            .rounded(z(4.))
                                            .bg(c(Palette::BG_FLOATING))
                                            .text_size(z(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(c(Palette::TEXT_NORMAL))
                                            .whitespace_nowrap()
                                            .child(bubble),
                                    ),
                            )
                        }),
                ),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |a, ev: &MouseDownEvent, _, cx| {
                DRAG.with(|d| d.set(Some(id)));
                if let Some(f) = frac_at(id, ev.position.x) {
                    on_change(a, f, false, cx);
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
}

pub fn meter_bar(level_db: f32, active: bool, height: f32, frame: usize) -> Div {
    let frac = if active {
        ((level_db - DB_MIN) / -DB_MIN).clamp(0., 1.)
    } else {
        0.
    };
    div().flex_1().h(z(height)).child(
        gpui::canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let cell = f32::from(z(8.));
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let n = (w / cell).round() as usize;
                if n == 0 || h <= 0. {
                    return;
                }
                let width = n as f32 * cell;
                let lit = n - ((n as f32 * (1. - frac)).round() as usize).min(n);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(b.origin, gpui::size(gpui::px(width), b.size.height)),
                    c(tok(frame)),
                ));
                let (from, to) = (
                    gpui::Rgba::from(c(tok(idx::YELLOW_260))),
                    gpui::Rgba::from(c(tok(idx::GREEN_360))),
                );
                let inset = f32::from(z(2.));
                for i in 0..n {
                    let color = if i < lit {
                        let t = (i as f32 + 0.5) * cell / width;
                        gpui::Hsla::from(gpui::Rgba {
                            r: from.r + (to.r - from.r) * t,
                            g: from.g + (to.g - from.g) * t,
                            b: from.b + (to.b - from.b) * t,
                            a: 1.,
                        })
                    } else {
                        c(tok(idx::GRADIENT_PROGRESS_PILL_BACKGROUND))
                    };
                    let o = gpui::point(
                        b.origin.x + gpui::px(i as f32 * cell + inset),
                        b.origin.y + gpui::px(inset),
                    );
                    window.paint_quad(
                        gpui::fill(
                            gpui::Bounds::new(
                                o,
                                gpui::size(gpui::px(cell - 2. * inset), gpui::px(h - 2. * inset)),
                            ),
                            color,
                        )
                        .corner_radii(z(2.)),
                    );
                }
            },
        )
        .size_full(),
    )
}
