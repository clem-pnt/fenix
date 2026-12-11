use gpui::SharedString;
use phoenix_model::Id;

pub const EMPTY_DARK: &str = "https://discord.com/assets/4e11cf8e80a816c6.svg";

pub const EMPTY_LIGHT: &str = "https://discord.com/assets/a09cfd7678b20f8c.svg";

pub fn sorted(ids: &[Id], last: impl Fn(Id) -> Option<Id>) -> Vec<Id> {
    let mut v = ids.to_vec();
    v.sort_by_key(|c| std::cmp::Reverse(last(*c).unwrap_or(*c).0));
    v
}

pub fn ago(secs: i64, date: chrono::NaiveDate) -> SharedString {
    if secs.max(0) >= 31_104_000 {
        phoenix_i18n::long_date(date).into()
    } else {
        phoenix_model::thread_recent::ago(secs)
    }
}

pub fn snowflake_secs(id: Id) -> i64 {
    ((id.0 >> 22) / 1000) as i64 + 1_420_070_400
}

pub fn spam_tab_label(n: usize) -> SharedString {
    if n == 0 {
        phoenix_i18n::t!("requests.spam")
    } else {
        phoenix_i18n::t!("requests.spam_n", n = n)
    }
}
