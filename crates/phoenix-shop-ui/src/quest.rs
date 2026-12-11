pub const VIDEO_MAX_W: f32 = 1900.;
pub const FOOTER_H: f32 = 80.;
pub const PORTRAIT_FOOTER_H: f32 = 142.;
pub const FOOTER_PAD_X: f32 = 20.;
pub const RING: f32 = 48.;

pub fn video_size(viewport_w: f32, viewport_h: f32, portrait: bool) -> (f32, f32) {
    if portrait {
        let h = (viewport_h - 160.).max(240.);
        let w = ((h + 2. - PORTRAIT_FOOTER_H) * 9. / 16.)
            .ceil()
            .min((viewport_w - 160.).max(375.))
            .max(375.);
        (w, h)
    } else {
        let w = (viewport_w - 110.)
            .min((viewport_h - 310.) * 16. / 9.)
            .min(VIDEO_MAX_W)
            .ceil()
            .max(500.);
        (w, ((w - 2.) * 9. / 16.).round() + FOOTER_H + 2.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_fits_the_window_and_keeps_its_ratio() {
        assert_eq!(video_size(1600., 1000., false), (1227., 771.));
        assert_eq!(video_size(800., 700., false), (690., 469.));
        assert_eq!(video_size(400., 700., false).0, 500.);
        let (w, h) = video_size(1600., 1000., true);
        assert_eq!((w, h), (394., 840.));
    }
}
