pub fn platform_label(kind: &str) -> &'static str {
    match kind {
        "riotgames" => "Riot Games",
        "battlenet" => "Battle.net",
        "bluesky" => "Bluesky",
        "letterboxd" => "Letterboxd",
        "paypal" => "PayPal",
        "reddit" => "Reddit",
        "steam" => "Steam",
        "twitter" | "x" => "X",
        "ebay" => "eBay",
        "crunchyroll" => "Crunchyroll",
        "playstation" => "PlayStation Network",
        "spotify" => "Spotify",
        "xbox" => "Xbox",
        "amazonmusic" | "amazon-music" => "Amazon Music",
        "bungie" => "Bungie.net",
        "domain" => "Domain",
        "epicgames" => "Epic Games",
        "facebook" => "Facebook",
        "github" => "GitHub",
        "roblox" => "Roblox",
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "instagram" => "Instagram",
        "tiktok" => "TikTok",
        "leagueoflegends" => "League of Legends",
        "skype" => "Skype",
        _ => "Connection",
    }
}

pub fn shows_activity(kind: &str) -> bool {
    matches!(
        kind,
        "spotify" | "xbox" | "playstation" | "playstation-stg" | "crunchyroll"
    )
}

pub fn syncs_friends(kind: &str) -> bool {
    matches!(kind, "facebook" | "contacts")
}

pub fn has_metadata(kind: &str) -> bool {
    matches!(
        kind,
        "reddit"
            | "steam"
            | "letterboxd"
            | "bluesky"
            | "twitter"
            | "mastodon"
            | "ebay"
            | "paypal"
            | "tiktok"
    )
}

pub fn platform_kind(label: &str) -> &'static str {
    match label {
        "Riot Games" | "League of Legends" => "riotgames",
        "Battle.net" => "battlenet",
        "Bluesky" => "bluesky",
        "Letterboxd" => "letterboxd",
        "PayPal" => "paypal",
        "Reddit" => "reddit",
        "Steam" => "steam",
        "X" => "twitter",
        "eBay" => "ebay",
        "Crunchyroll" => "crunchyroll",
        "PlayStation Network" => "playstation",
        "Spotify" => "spotify",
        "Xbox" => "xbox",
        "Amazon Music" => "amazon-music",
        "Bungie.net" => "bungie",
        "Domain" => "domain",
        "Epic Games" => "epicgames",
        "Facebook" => "facebook",
        "GitHub" => "github",
        "Roblox" => "roblox",
        "Twitch" => "twitch",
        "YouTube" => "youtube",
        _ => "",
    }
}

pub fn own_flow(kind: &str) -> bool {
    matches!(
        kind,
        "crunchyroll"
            | "xbox"
            | "playstation"
            | "playstation-stg"
            | "domain"
            | "bluesky"
            | "mastodon"
    )
}

pub fn authorize_path(kind: &str) -> Option<String> {
    let kind = if kind == "leagueoflegends" {
        "riotgames"
    } else {
        kind
    };
    (!kind.is_empty() && !own_flow(kind)).then(|| format!("/connections/{kind}/authorize?"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_map_to_the_client_connect_flow() {
        assert_eq!(
            authorize_path(platform_kind("Steam")).as_deref(),
            Some("/connections/steam/authorize?")
        );
        assert_eq!(
            authorize_path(platform_kind("X")).as_deref(),
            Some("/connections/twitter/authorize?")
        );
        assert_eq!(
            authorize_path("leagueoflegends").as_deref(),
            Some("/connections/riotgames/authorize?")
        );
        assert_eq!(authorize_path(platform_kind("Xbox")), None);
        assert_eq!(authorize_path(platform_kind("Bluesky")), None);
        assert_eq!(authorize_path(platform_kind("Domain")), None);
        assert_eq!(authorize_path(""), None);
        for (name, _, _) in crate::art::connections() {
            assert!(!platform_kind(name).is_empty(), "{name}");
        }
    }
}
