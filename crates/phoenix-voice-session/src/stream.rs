pub use phoenix_backend::types::stream::*;

pub fn preview_jpeg(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    use base64::Engine;
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    let scale = (PREVIEW_MAX.0 as f32 / width as f32).min(PREVIEW_MAX.1 as f32 / height as f32);
    let (w, h) = (
        ((width as f32 * scale).round() as u32).max(1),
        ((height as f32 * scale).round() as u32).max(1),
    );
    let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
        .encode_image(&rgb)
        .ok()?;
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_is_a_small_jpeg() {
        let rgba = vec![200u8; 64 * 36 * 4];
        let url = preview_jpeg(64, 36, &rgba).unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,"));
        assert!(is_black(&[0, 0, 0, 255, 0, 0, 0, 255]));
        assert!(!is_black(&rgba));
    }
}
