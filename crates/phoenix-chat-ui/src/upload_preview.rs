use std::sync::Arc;

use gpui::RenderImage;
use image::RgbaImage;

pub const MEDIA_BOX: (f32, f32) = (184., 156.);
pub const DECODE_SCALE: f32 = 2.;
pub const GIF_BUDGET: usize = 24 << 20;
pub const ICON_BOX_H: f32 = 144.;
pub const ICON_SIZE: (f32, f32) = (72., 96.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Gif,
    Video,
    Icon(&'static str),
}

impl Kind {
    pub fn is_media(self) -> bool {
        !matches!(self, Kind::Icon(_))
    }
}

pub fn kind(name: &str) -> Kind {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "avif" => Kind::Image,
        "gif" => Kind::Gif,
        "mp4" | "mov" => Kind::Video,
        _ => Kind::Icon(crate::files::file_class(name)),
    }
}

pub struct Decoded {
    pub image: Arc<RenderImage>,
    pub blurred: Option<Arc<RenderImage>>,
    pub source: (u32, u32),
    pub under: Option<[u8; 3]>,
}

pub fn target_px() -> (u32, u32) {
    (
        (MEDIA_BOX.0 * DECODE_SCALE) as u32,
        (MEDIA_BOX.1 * DECODE_SCALE) as u32,
    )
}

pub fn fit(w: u32, h: u32, max: (u32, u32)) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (1, 1);
    }
    let k = (max.0 as f64 / w as f64)
        .min(max.1 as f64 / h as f64)
        .min(1.);
    (
        ((w as f64 * k).round() as u32).max(1),
        ((h as f64 * k).round() as u32).max(1),
    )
}

pub fn render_bytes(img: &RenderImage) -> usize {
    (0..img.frame_count())
        .filter_map(|i| img.as_bytes(i))
        .map(<[u8]>::len)
        .sum()
}

fn to_bgra(mut buf: RgbaImage) -> RgbaImage {
    for p in buf.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    buf
}

fn shrink(src: &RgbaImage, max: (u32, u32)) -> RgbaImage {
    let (w, h) = fit(src.width(), src.height(), max);
    if (w, h) == src.dimensions() {
        return src.clone();
    }
    image::imageops::resize(src, w, h, image::imageops::FilterType::Triangle)
}

fn blurred(thumb: &RgbaImage) -> RgbaImage {
    let small = shrink(thumb, (64, 64));
    let sigma = crate::spoiler::BLUR_RADIUS * 64. / 200. / 2.;
    image::imageops::fast_blur(&small, sigma)
}

fn blur(thumb: &RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![image::Frame::new(to_bgra(blurred(
        thumb,
    )))]))
}

pub fn blur_render(img: &RenderImage) -> Option<Arc<RenderImage>> {
    let mut frames = Vec::with_capacity(img.frame_count());
    for i in 0..img.frame_count() {
        let size = img.size(i);
        let bgra = RgbaImage::from_raw(
            size.width.0 as u32,
            size.height.0 as u32,
            img.as_bytes(i)?.to_vec(),
        )?;
        frames.push(image::Frame::from_parts(blurred(&bgra), 0, 0, img.delay(i)));
    }
    (!frames.is_empty()).then(|| Arc::new(RenderImage::new(frames)))
}

pub fn under_tags(thumb: &RgbaImage) -> Option<[u8; 3]> {
    let (w, h) = thumb.dimensions();
    let (pw, ph) = (
        w.min((60. * DECODE_SCALE) as u32),
        h.min((24. * DECODE_SCALE) as u32),
    );
    if pw == 0 || ph == 0 {
        return None;
    }
    let mut sum = [0u64; 3];
    for y in h - ph..h {
        for x in 0..pw {
            let p = thumb.get_pixel(x, y).0;
            for (acc, v) in sum.iter_mut().zip(p) {
                *acc += v as u64;
            }
        }
    }
    let n = (pw * ph) as u64;
    Some(sum.map(|v| (v / n) as u8))
}

fn still(src: RgbaImage, spoiler: bool) -> Decoded {
    let source = src.dimensions();
    let thumb = shrink(&src, target_px());
    drop(src);
    let blurred = spoiler.then(|| blur(&thumb));
    let under = under_tags(&thumb);
    Decoded {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(to_bgra(thumb))])),
        blurred,
        source,
        under,
    }
}

pub fn decode_image(bytes: &[u8], spoiler: bool) -> Option<Decoded> {
    let Ok(src) = image::load_from_memory(bytes) else {
        return ffmpeg_still("avif", bytes, spoiler);
    };
    let source = (src.width(), src.height());
    let (w, h) = fit(source.0, source.1, target_px());
    let thumb = if (w, h) == source {
        src.into_rgba8()
    } else {
        src.thumbnail_exact(w, h).into_rgba8()
    };
    let mut d = still(thumb, spoiler);
    d.source = source;
    Some(d)
}

pub fn decode_gif(bytes: &[u8], spoiler: bool) -> Option<Decoded> {
    use image::AnimationDecoder;
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let mut max = target_px();
    let mut frames: Vec<(RgbaImage, image::Delay)> = Vec::new();
    let mut total = 0usize;
    let mut source = (0, 0);
    let mut blurred_frames: Vec<image::Frame> = Vec::new();
    let mut under = None;
    for f in dec.into_frames() {
        let Ok(f) = f else { break };
        let delay = f.delay();
        let buf = f.into_buffer();
        if source == (0, 0) {
            source = buf.dimensions();
        }
        let thumb = shrink(&buf, max);
        drop(buf);
        if spoiler {
            blurred_frames.push(image::Frame::from_parts(
                to_bgra(blurred(&thumb)),
                0,
                0,
                delay,
            ));
        }
        if under.is_none() {
            under = under_tags(&thumb);
        }
        total += thumb.as_raw().len();
        frames.push((thumb, delay));
        while total > GIF_BUDGET && max.0 > 16 && max.1 > 16 {
            max = (max.0 / 2, max.1 / 2);
            total = 0;
            for (img, _) in frames.iter_mut() {
                *img = shrink(img, max);
                total += img.as_raw().len();
            }
        }
    }
    if frames.is_empty() {
        return None;
    }
    let frames: Vec<image::Frame> = frames
        .into_iter()
        .map(|(img, d)| image::Frame::from_parts(to_bgra(img), 0, 0, d))
        .collect();
    let blurred = (!blurred_frames.is_empty()).then(|| Arc::new(RenderImage::new(blurred_frames)));
    Some(Decoded {
        image: Arc::new(RenderImage::new(frames)),
        blurred,
        source,
        under,
    })
}

pub fn decode_video(name: &str, bytes: &[u8], spoiler: bool) -> Option<Decoded> {
    let ext = name.rsplit_once('.').map_or("mp4", |(_, e)| e);
    ffmpeg_still(ext, bytes, spoiler)
}

fn ffmpeg_still(ext: &str, bytes: &[u8], spoiler: bool) -> Option<Decoded> {
    if !phoenix_media::video_file::available() {
        return None;
    }
    let dir = phoenix_media::video_file::temp_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("upload-{:x}.{ext}", bytes.as_ptr() as usize));
    std::fs::write(&path, bytes).ok()?;
    let max = target_px();
    let out = phoenix_voice::media::ffmpeg::ffmpeg_command()
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(&path)
        .args(["-an", "-sn", "-frames:v", "1", "-vf"])
        .arg(format!(
            "scale=w='min(iw,{})':h='min(ih,{})':force_original_aspect_ratio=decrease",
            max.0, max.1
        ))
        .args(["-f", "image2pipe", "-c:v", "png", "-"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let _ = std::fs::remove_file(&path);
    let out = out.ok().filter(|o| o.status.success())?;
    let frame = image::load_from_memory(&out.stdout).ok()?.into_rgba8();
    Some(still(frame, spoiler))
}

pub fn decode(kind: Kind, name: &str, bytes: &[u8], spoiler: bool) -> Option<Decoded> {
    match kind {
        Kind::Image => decode_image(bytes, spoiler),
        Kind::Gif => decode_gif(bytes, spoiler),
        Kind::Video => decode_video(name, bytes, spoiler),
        Kind::Icon(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn gif(w: u16, h: u16, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            let frames = (0..n).map(|i| {
                let img = RgbaImage::from_pixel(
                    w as u32,
                    h as u32,
                    image::Rgba([(i * 40) as u8, 0, 0, 255]),
                );
                image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(50, 1))
            });
            enc.encode_frames(frames).unwrap();
        }
        out
    }

    #[test]
    fn kinds_follow_the_client_upload_mime_list() {
        assert_eq!(kind("a.PNG"), Kind::Image);
        assert_eq!(kind("a.jpeg"), Kind::Image);
        assert_eq!(kind("a.webp"), Kind::Image);
        assert_eq!(kind("a.avif"), Kind::Image);
        assert_eq!(kind("cat.gif"), Kind::Gif);
        assert_eq!(kind("clip.mp4"), Kind::Video);
        assert_eq!(kind("clip.MOV"), Kind::Video);
        assert_eq!(kind("clip.webm"), Kind::Icon("video"));
        assert_eq!(kind("song.mp3"), Kind::Icon("audio"));
        assert_eq!(kind("notes.txt"), Kind::Icon("document"));
        assert_eq!(kind("main.py"), Kind::Icon("code"));
        assert_eq!(kind("doc.pdf"), Kind::Icon("acrobat"));
        assert_eq!(kind("pack.zip"), Kind::Icon("archive"));
        assert_eq!(kind("blob"), Kind::Icon("unknown"));
        assert_eq!(kind("a.bmp"), Kind::Icon("image"));
        assert!(!kind("a.zip").is_media());
    }

    #[test]
    fn fit_keeps_ratio_and_never_upscales() {
        assert_eq!(fit(4000, 3000, (368, 312)), (368, 276));
        assert_eq!(fit(100, 50, (368, 312)), (100, 50));
        assert_eq!(fit(1000, 4000, (368, 312)), (78, 312));
    }

    #[test]
    fn big_images_are_decoded_at_card_size() {
        let d = decode_image(&png(3000, 2000), false).unwrap();
        assert_eq!(d.source, (3000, 2000));
        assert_eq!(d.image.size(0).width.0, 368);
        assert!(render_bytes(&d.image) <= 368 * 312 * 4);
        assert!(d.blurred.is_none());
        let s = decode_image(&png(40, 20), true).unwrap();
        assert_eq!(s.image.size(0).width.0, 40);
        assert!(s.blurred.is_some());
        let b = blur_render(&d.image).unwrap();
        assert_eq!(b.size(0).width.0, 64);
        assert!(d.under.is_some());
    }

    #[test]
    fn gifs_keep_every_frame_at_card_size() {
        let d = decode_gif(&gif(800, 600, 6), false).unwrap();
        assert_eq!(d.image.frame_count(), 6);
        assert_eq!(d.source, (800, 600));
        assert!(d.image.size(0).width.0 <= 368 && d.image.size(0).height.0 <= 312);
        assert!(render_bytes(&d.image) <= 6 * 368 * 312 * 4);
        let s = decode_gif(&gif(80, 60, 4), true).unwrap();
        assert_eq!(
            s.blurred.as_ref().unwrap().frame_count(),
            4,
            "a spoilered GIF stays animated under the blur"
        );
        assert_eq!(blur_render(&s.image).unwrap().frame_count(), 4);
    }

    #[test]
    fn tags_read_the_colour_under_them() {
        let img = RgbaImage::from_fn(200, 100, |x, y| {
            if x < 120 && y >= 52 {
                image::Rgba([200, 10, 20, 255])
            } else {
                image::Rgba([0, 0, 0, 255])
            }
        });
        assert_eq!(under_tags(&img), Some([200, 10, 20]));
    }

    #[test]
    fn long_gifs_stay_under_the_budget() {
        let d = decode_gif(&gif(400, 300, 80), false).unwrap();
        assert_eq!(d.image.frame_count(), 80);
        assert!(
            render_bytes(&d.image) <= GIF_BUDGET,
            "{}",
            render_bytes(&d.image)
        );
    }

    #[test]
    fn non_media_files_have_no_bitmap() {
        assert!(decode(Kind::Icon("archive"), "a.zip", b"PK", false).is_none());
        assert!(decode_image(b"not an image", false).is_none());
    }
}
