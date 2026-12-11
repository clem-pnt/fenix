pub const DECISION_PATH: &str = "/quests/decision?placement=1";

pub const QUEST_HOME_BANNER_DESKTOP: u8 = 3;

pub const QUEST_HOME_ENTRYPOINT_ONBOARDING: usize = 632;

pub fn home_hero_path() -> String {
    format!("/quests/get-decisions?placement={QUEST_HOME_BANNER_DESKTOP}&num_decisions_requested=1")
}

pub fn dismissed(contents: &[u8], id: usize) -> bool {
    contents
        .get(id / 8)
        .is_some_and(|b| b & (1 << (id % 8)) != 0)
}

pub const HERO_ART: &str = "https://cdn.discordapp.com/assets/content/fff9144c814ffc3126fdcaf5ec5bc68eff6d09e23ac8af5a3fbe61b05970cda0.png";
