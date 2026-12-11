use std::ops::Range;

use phoenix_backend::backend::Violation;

pub fn bracket_links(t: &str) -> (String, Vec<Range<usize>>) {
    let mut plain = String::new();
    let mut ranges = Vec::new();
    let mut start = None;
    for ch in t.chars() {
        match ch {
            '[' => start = Some(plain.len()),
            ']' => {
                if let Some(s) = start.take() {
                    ranges.push(s..plain.len());
                }
            }
            _ => plain.push(ch),
        }
    }
    (plain, ranges)
}

pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

pub fn violation_text(v: &Violation) -> (String, std::ops::Range<usize>) {
    let mark = "\u{1}";
    let raw = match &v.guild {
        Some((name, true)) => phoenix_i18n::t!(
            "login.suspended.guild_owner",
            guild = name.clone(),
            description = mark
        ),
        Some((name, false)) => phoenix_i18n::t!(
            "login.suspended.guild_member",
            guild = name.clone(),
            description = mark
        ),
        None => phoenix_i18n::t!("login.suspended.broke_rules", description = mark),
    };
    let (head, tail) = raw.split_once(mark).unwrap_or((raw.as_ref(), ""));
    let start = head.len();
    (
        format!("{head}{}{tail}", v.description),
        start..start + v.description.len(),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn bracket_links_strip_the_markers() {
        let (plain, ranges) = super::bracket_links("See our [Terms] and [Rules].");
        assert_eq!(plain, "See our Terms and Rules.");
        assert_eq!(
            ranges.iter().map(|r| &plain[r.clone()]).collect::<Vec<_>>(),
            ["Terms", "Rules"]
        );
        assert_eq!(super::capitalize("spam"), "Spam");
        assert_eq!(super::capitalize(""), "");
    }
}

#[cfg(test)]
mod violation_tests {
    #[test]
    fn violation_lines_follow_the_client_strings() {
        let v = |guild: Option<(&str, bool)>| phoenix_backend::backend::Violation {
            id: 1,
            description: "Spam".into(),
            expires: None,
            guild: guild.map(|(n, o)| (n.to_owned(), o)),
            ..Default::default()
        };
        let (text, range) = super::violation_text(&v(None));
        assert_eq!(&text[range], "Spam");
        assert!(text.ends_with("Spam."));
        let (text, range) = super::violation_text(&v(Some(("Srv", true))));
        assert!(text.contains("Srv") && text.ends_with("Spam.") && &text[range] == "Spam");
        let (text, range) = super::violation_text(&v(Some(("Srv", false))));
        assert!(text.contains("Srv") && text.ends_with("Spam") && &text[range] == "Spam");
    }
}
