use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub const PREFIX: &str = "yt:";
pub const FORMAT: &str = "bv*[height<=1280][width<=1280][vcodec^=avc1][protocol=https]+ba[acodec^=mp4a][protocol=https]/bv*[height<=1280][width<=1280]+ba/b";

pub fn version() -> Option<&'static str> {
    static V: OnceLock<Option<String>> = OnceLock::new();
    V.get_or_init(|| {
        let out = Command::new("yt-dlp")
            .arg("--version")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .filter(|v| !v.is_empty())
    })
    .as_deref()
}

pub fn available() -> bool {
    version().is_some()
}

pub fn is_youtube(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
        .is_some_and(|h| {
            let h = h
                .strip_prefix("www.")
                .or_else(|| h.strip_prefix("m."))
                .unwrap_or(&h)
                .to_owned();
            matches!(
                h.as_str(),
                "youtube.com" | "youtu.be" | "youtube-nocookie.com" | "music.youtube.com"
            )
        })
}

pub fn key(page: &str) -> String {
    format!("{PREFIX}{page}")
}

pub fn page(key: &str) -> Option<&str> {
    key.strip_prefix(PREFIX)
}

pub fn source(stdout: &str) -> Option<std::path::PathBuf> {
    let mut urls = stdout
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("https://") || l.starts_with("http://"));
    let video = urls.next()?;
    Some(crate::video_file::join_sources(video, urls.next()))
}

pub fn stream_source(page: &str) -> Option<std::path::PathBuf> {
    let out = Command::new("yt-dlp")
        .args([
            "--no-playlist",
            "--no-warnings",
            "--quiet",
            "-f",
            FORMAT,
            "-g",
            "--",
        ])
        .arg(page)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| source(&String::from_utf8_lossy(&out.stdout)))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_hosts() {
        assert!(is_youtube("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube("https://youtu.be/abc"));
        assert!(is_youtube("https://youtube.com/shorts/abc"));
        assert!(!is_youtube("https://vimeo.com/1"));
        assert!(!is_youtube("https://notyoutube.com/x"));
    }

    #[test]
    fn keys_round_trip() {
        let k = key("https://youtu.be/abc");
        assert_eq!(page(&k), Some("https://youtu.be/abc"));
        assert_eq!(page("https://youtu.be/abc"), None);
    }

    #[test]
    fn splits_video_and_audio_urls() {
        let p = source("\nhttps://rr1.googlevideo.com/v\nhttps://rr1.googlevideo.com/a\n").unwrap();
        let (v, a) = crate::video_file::split_sources(&p);
        assert_eq!(
            (v.as_str(), a.as_str()),
            (
                "https://rr1.googlevideo.com/v",
                "https://rr1.googlevideo.com/a"
            )
        );
        let single = source("https://rr1.googlevideo.com/both").unwrap();
        let (v, a) = crate::video_file::split_sources(&single);
        assert_eq!(v, a);
        assert_eq!(source("ERROR: nope"), None);
    }
}
