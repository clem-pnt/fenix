use std::path::Path;

pub fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("json") => "application/json",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        _ => "image/jpeg",
    }
}

pub fn accepts(path: &Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub const IMAGES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

pub const STICKERS: [&str; 5] = ["png", "apng", "gif", "json", "webp"];

pub const SOUNDS: [&str; 2] = ["mp3", "ogg"];

pub fn is_gif(a: &phoenix_model::Attachment) -> bool {
    let name = a.filename.to_ascii_lowercase();
    a.kind == phoenix_model::AttachmentKind::Image
        && (name.ends_with(".gif")
            || a.url
                .split('?')
                .next()
                .is_some_and(|u| u.to_ascii_lowercase().ends_with(".gif")))
}

pub fn is_image_name(name: &str) -> Option<gpui::ImageFormat> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => gpui::ImageFormat::Png,
        "jpg" | "jpeg" => gpui::ImageFormat::Jpeg,
        "gif" => gpui::ImageFormat::Gif,
        "webp" => gpui::ImageFormat::Webp,
        "bmp" => gpui::ImageFormat::Bmp,
        _ => return None,
    })
}
