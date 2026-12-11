use gpui::SharedString;

pub fn loadable(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("local/")
}

pub fn human_size(n: u64) -> SharedString {
    if n < 1024 {
        return format!("{n} bytes").into();
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64 / 1024.;
    let mut u = 0;
    while v >= 1024. && u + 1 < units.len() {
        v /= 1024.;
        u += 1;
    }
    let num = format!("{v:.2}");
    let (int, frac) = num.split_once('.').unwrap_or((num.as_str(), "00"));
    let int = if int.len() > 3 {
        format!("{},{}", &int[..int.len() - 3], &int[int.len() - 3..])
    } else {
        int.to_owned()
    };
    format!("{int}.{frac} {}", units[u]).into()
}

const FILE_RULES: [(&str, &[&str]); 12] = [
    ("acrobat", &["pdf"]),
    ("sketch", &["sketch"]),
    ("ai", &["ai"]),
    ("ps", &["psd"]),
    ("archive", &["rar", "zip", "7z", "tar", "tar.gz"]),
    (
        "code",
        &[
            "c++",
            "cpp",
            "cc",
            "c",
            "h",
            "hpp",
            "mm",
            "m",
            "json",
            "js",
            "ts",
            "rb",
            "rake",
            "py",
            "asm",
            "fs",
            "pyc",
            "dtd",
            "cgi",
            "bat",
            "rss",
            "java",
            "graphml",
            "idb",
            "lua",
            "o",
            "gml",
            "prl",
            "sls",
            "conf",
            "cmake",
            "make",
            "sln",
            "vbe",
            "cxx",
            "wbf",
            "vbs",
            "r",
            "wml",
            "php",
            "bash",
            "applescript",
            "fcgi",
            "yaml",
            "ex",
            "exs",
            "sh",
            "ml",
            "actionscript",
        ],
    ),
    (
        "document",
        &[
            "txt", "rtf", "doc", "docx", "md", "pages", "ppt", "pptx", "pptm", "key", "log",
        ],
    ),
    ("spreadsheet", &["xls", "xlsx", "numbers", "csv"]),
    (
        "webcode",
        &["html", "xhtml", "htm", "xml", "xsd", "css", "styl"],
    ),
    ("audio", &["mp3", "ogg", "opus", "wav", "aiff", "flac"]),
    ("video", &["mp4", "webm", "mov", "mkv", "avi", "m4v", "ogv"]),
    (
        "image",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif", "heic", "ico", "tiff",
        ],
    ),
];

pub fn file_class(filename: &str) -> &'static str {
    let name = filename.to_lowercase();
    if name.ends_with(".pdf") {
        return "acrobat";
    }
    if name.contains(".ae") {
        return "ae";
    }
    FILE_RULES
        .iter()
        .skip(1)
        .find(|(_, exts)| exts.iter().any(|x| name.ends_with(&format!(".{x}"))))
        .map_or("unknown", |(k, _)| *k)
}

pub fn file_icon_url(class: &str) -> &'static str {
    match class {
        "acrobat" => "https://discord.com/assets/a42338c030af6d9c.svg",
        "ae" => "https://discord.com/assets/88b289225ff6142a.svg",
        "ai" => "https://discord.com/assets/93636da24d7ab467.svg",
        "archive" => "https://discord.com/assets/f89b66e97ea52ba7.svg",
        "audio" => "https://discord.com/assets/a6db1d05d35f13d0.svg",
        "code" => "https://discord.com/assets/f4bad77442422ded.svg",
        "document" => "https://discord.com/assets/9ebe3ef63aafee84.svg",
        "image" => "https://discord.com/assets/5dea307a4037ec4e.svg",
        "ps" => "https://discord.com/assets/1084490cf680dd7c.svg",
        "sketch" => "https://discord.com/assets/c9f0992f0ab98d49.svg",
        "spreadsheet" => "https://discord.com/assets/b8ca4488a6d443bc.svg",
        "video" => "https://discord.com/assets/98178bd2173d947a.svg",
        "webcode" => "https://discord.com/assets/6e688b0c124e0ca8.svg",
        _ => "https://discord.com/assets/94660b205108a49f.svg",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_icons_follow_the_client_name_rules() {
        assert_eq!(
            super::file_class("Introduction à la cyber V1.3fr.pdf"),
            "acrobat"
        );
        assert_eq!(super::file_class("REPORT.PDF"), "acrobat");
        assert_eq!(super::file_class("clip.aep"), "ae");
        assert_eq!(super::file_class("my.aesthetic.png"), "ae");
        assert_eq!(super::file_class("logs.tar.gz"), "archive");
        assert_eq!(super::file_class("backup.gz"), "unknown");
        assert_eq!(super::file_class("main.rs"), "unknown");
        assert_eq!(super::file_class("main.c"), "code");
        assert_eq!(super::file_class("notes.md"), "document");
        assert_eq!(super::file_class("data.csv"), "spreadsheet");
        assert_eq!(super::file_class("page.html"), "webcode");
        assert_eq!(super::file_class("song.flac"), "audio");
        assert_eq!(super::file_class("clip.mp4"), "video");
        assert_eq!(super::file_class("art.psd"), "ps");
        assert_eq!(super::file_class("photo.png"), "image");
        assert_eq!(super::file_class("README"), "unknown");
        assert!(super::file_icon_url("acrobat").ends_with("a42338c030af6d9c.svg"));
        assert!(super::file_icon_url("image").ends_with("5dea307a4037ec4e.svg"));
        assert!(super::file_icon_url("unknown").ends_with("94660b205108a49f.svg"));
    }

    use super::human_size;

    #[test]
    fn sizes_match_client_labels() {
        assert_eq!(human_size(512).as_ref(), "512 bytes");
        assert_eq!(human_size(2048).as_ref(), "2.00 KB");
        assert_eq!(human_size(4_213_337).as_ref(), "4.02 MB");
        assert_eq!(human_size(1_610_612_736).as_ref(), "1.50 GB");
        assert_eq!(human_size(1_024_500).as_ref(), "1,000.49 KB");
    }
}
