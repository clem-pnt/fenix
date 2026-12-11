pub fn invite_code(input: &str) -> Option<String> {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return None;
    }
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let instance = phoenix_api::instance::invite_prefix();
    let code = [
        "discord.gg/",
        "discord.com/invite/",
        "discordapp.com/invite/",
        "ptb.discord.com/invite/",
        "canary.discord.com/invite/",
    ]
    .into_iter()
    .chain(instance.as_deref())
    .find_map(|p| s.strip_prefix(p))
    .unwrap_or(s);
    let code = code.split(['?', '#']).next().unwrap_or_default();
    (!code.is_empty()
        && code.len() <= 32
        && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    .then(|| code.to_owned())
}
