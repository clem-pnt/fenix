pub use phoenix_voice_session::call::*;

fn app_hooks() -> phoenix_voice_session::hooks::AppHooks {
    phoenix_voice_session::hooks::AppHooks {
        frame_sink: crate::ui::call_view::frame_sink,
        dave_key: super::dave_key::config,
        set_portal: crate::keybinds::set_portal,
        global_event: crate::keybinds::global_event,
    }
}

pub fn install_hooks() {
    phoenix_voice_session::hooks::install(app_hooks());
    phoenix_voice_session::call::install_hooks();
}

#[cfg(test)]
mod tests {
    use crate::model::Id;
    use phoenix_voice::codec::Codec;
    use phoenix_voice::media::ffmpeg;
    use phoenix_voice_session::call::testing::{forget, inject, ready, set_rotation};

    fn hooks() {
        phoenix_voice_session::hooks::install(super::app_hooks());
    }

    #[test]
    fn synthetic_cameras_reach_the_call_tile_image() {
        hooks();
        for (i, codec) in [Codec::H264, Codec::Vp8, Codec::Av1]
            .into_iter()
            .enumerate()
        {
            if !ready(codec) {
                continue;
            }
            let Some(frames) =
                ffmpeg::synthetic_frames(codec, "color=c=0x00ff00:s=320x180:r=15", 4)
            else {
                continue;
            };
            let user = 9_500 + i as u64;
            assert_eq!(
                inject(false, user, codec, &frames, ffmpeg::CAMERA_MAX),
                frames.len(),
                "{}",
                codec.name()
            );
            let img = crate::ui::call_view::remote_image(Id(user)).expect("tile image");
            let size = img.size(0);
            assert_eq!((size.width.0, size.height.0), (320, 180));
            assert!(std::sync::Arc::ptr_eq(
                &img,
                &crate::ui::call_view::remote_image(Id(user)).expect("cached image")
            ));
            assert_eq!(
                crate::ui::call_view::remote_aspect(Id(user)),
                Some(16. / 9.)
            );
            forget(false, user);
            assert!(crate::ui::call_view::remote_image(Id(user)).is_none());
        }
    }

    #[test]
    fn a_portrait_camera_keeps_its_ratio_for_letterboxing() {
        hooks();
        if !ready(Codec::Vp8) {
            return;
        }
        let Some(frames) = ffmpeg::synthetic_frames(Codec::Vp8, "testsrc2=s=360x640:r=15", 3)
        else {
            return;
        };
        let user = 9_600;
        inject(false, user, Codec::Vp8, &frames, ffmpeg::CAMERA_MAX);
        let a = crate::ui::call_view::remote_aspect(Id(user)).expect("aspect");
        assert!((a - 360. / 640.).abs() < 0.01, "{a}");
        assert!(matches!(
            crate::ui::call_view::video_fit(true, Some(a)),
            gpui::ObjectFit::Contain
        ));
        assert!(matches!(
            crate::ui::call_view::video_fit(false, Some(16. / 9.)),
            gpui::ObjectFit::Contain
        ));
        assert!(matches!(
            crate::ui::call_view::video_fit(true, Some(16. / 9.)),
            gpui::ObjectFit::Cover
        ));
        forget(false, user);
    }

    #[test]
    fn phone_camera_sent_sideways_is_shown_upright_and_contained() {
        let a = crate::ui::call_view::rotated_aspect(1280, 720, 90);
        assert!((a - 720. / 1280.).abs() < 1e-6);
        assert!((crate::ui::call_view::rotated_aspect(1280, 720, 180) - 16. / 9.).abs() < 1e-6);
        assert!((crate::ui::call_view::rotated_aspect(1280, 720, 270) - 720. / 1280.).abs() < 1e-6);
        assert!(matches!(
            crate::ui::call_view::video_fit(true, Some(a)),
            gpui::ObjectFit::Contain
        ));
        assert!(matches!(
            crate::ui::call_view::video_fit(false, Some(a)),
            gpui::ObjectFit::Contain
        ));
        let user = 9_601;
        set_rotation(user, Some(270));
        assert_eq!(super::remote_rotation(user), 270);
        set_rotation(user, None);
        assert_eq!(super::remote_rotation(user), 0);
    }

    #[test]
    fn a_watched_go_live_reaches_the_stream_tile_and_is_capped() {
        hooks();
        if !ready(Codec::H264) {
            return;
        }
        let Some(frames) = ffmpeg::synthetic_frames(Codec::H264, "testsrc2=s=2560x1440:r=15", 3)
        else {
            return;
        };
        let owner = 9_700;
        assert_eq!(
            inject(true, owner, Codec::H264, &frames, ffmpeg::STREAM_MAX),
            frames.len()
        );
        let img = crate::ui::call_view::stream_image(Id(owner), false).expect("stream image");
        assert_eq!(
            (img.size(0).width.0 as u32, img.size(0).height.0 as u32),
            ffmpeg::STREAM_MAX
        );
        forget(true, owner);
        assert!(crate::ui::call_view::stream_image(Id(owner), false).is_none());
    }
}
