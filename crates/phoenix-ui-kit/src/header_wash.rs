use gpui::{
    AnyElement, Bounds, Hsla, IntoElement, Pixels, Rgba, Styled, linear_color_stop,
    linear_gradient, point, px, size,
};

const COLS: usize = 24;
const ROW_PX: f32 = 2.;

pub fn mask_alpha(x: f32, y: f32) -> f32 {
    let d = ((x - 0.5).powi(2) + (y - 1.).powi(2)).sqrt();
    ((d - 0.6) / 0.4).clamp(0., 1.)
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rgba {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
    .into()
}

pub fn color_at(start: Hsla, end: Hsla, x: f32, y: f32) -> Hsla {
    mix(start, end, x).opacity(mask_alpha(x, y))
}

pub fn bands(b: Bounds<Pixels>) -> Vec<(Bounds<Pixels>, f32, f32, f32)> {
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    if w <= 0. || h <= 0. {
        return Vec::new();
    }
    let rows = (h / ROW_PX).ceil() as usize;
    let mut out = Vec::with_capacity(rows * COLS);
    for r in 0..rows {
        let top = r as f32 * ROW_PX;
        let rh = ROW_PX.min(h - top);
        let y = (top + rh / 2.) / h;
        for k in 0..COLS {
            let (x0, x1) = (k as f32 / COLS as f32, (k + 1) as f32 / COLS as f32);
            let cell = Bounds::new(
                point(b.origin.x + px(x0 * w), b.origin.y + px(top)),
                size(px((x1 - x0) * w), px(rh)),
            );
            out.push((cell, x0, x1, y));
        }
    }
    out
}

pub fn wash(start: Hsla, end: Hsla) -> AnyElement {
    gpui::canvas(
        |_, _, _| {},
        move |b, (), window, _| {
            for (cell, x0, x1, y) in bands(b) {
                let (a, z) = (color_at(start, end, x0, y), color_at(start, end, x1, y));
                if a.a <= 0. && z.a <= 0. {
                    continue;
                }
                window.paint_quad(gpui::fill(
                    cell,
                    linear_gradient(90., linear_color_stop(a, 0.), linear_color_stop(z, 1.)),
                ));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wash_fades_in_towards_the_top_corners() {
        assert_eq!(mask_alpha(0.5, 1.), 0.);
        assert_eq!(mask_alpha(0.5, 0.45), 0.);
        assert!(mask_alpha(0., 0.) > 0.9);
        assert!(mask_alpha(0.5, 0.) > 0.9);
    }

    #[test]
    fn bands_cover_the_box_in_thin_rows_without_gaps() {
        let b = Bounds::new(point(px(10.), px(20.)), size(px(400.), px(101.)));
        let cells = bands(b);
        assert_eq!(cells.len(), 51 * COLS);
        let area: f32 = cells
            .iter()
            .map(|(c, ..)| f32::from(c.size.width) * f32::from(c.size.height))
            .sum();
        assert!((area - 400. * 101.).abs() < 0.5);
        assert!(
            cells
                .iter()
                .all(|(c, ..)| f32::from(c.size.height) <= ROW_PX)
        );
        assert!(bands(Bounds::default()).is_empty());
    }

    #[test]
    fn neighbouring_segments_share_their_edge_colour() {
        let (s, e) = (gpui::hsla(0.6, 0.8, 0.5, 1.), gpui::hsla(0.7, 0.8, 0.6, 1.));
        let b = Bounds::new(point(px(0.), px(0.)), size(px(240.), px(4.)));
        let row: Vec<_> = bands(b).into_iter().take(COLS).collect();
        for pair in row.windows(2) {
            assert_eq!(pair[0].2, pair[1].1);
            assert_eq!(
                color_at(s, e, pair[0].2, pair[0].3),
                color_at(s, e, pair[1].1, pair[1].3)
            );
        }
        assert_eq!(color_at(s, e, 0.5, 1.).a, 0.);
    }
}
