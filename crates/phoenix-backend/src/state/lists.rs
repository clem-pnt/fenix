use gpui::{ListAlignment, ListState, SharedString, px};
use phoenix_model::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SidebarRow {
    Category(Id),
    Channel(Id),
    Thread(Id),
    VoiceUser { user: Id },
    StageAudience(Id),
}

#[derive(Clone, Debug)]
pub enum MemberRow {
    Header(SharedString),
    Presence { offline: bool, count: usize },
    Member(usize),
}

impl MemberRow {
    pub fn header_text(&self) -> Option<SharedString> {
        match self {
            MemberRow::Header(t) => Some(t.clone()),
            MemberRow::Presence { offline, count } => {
                let title = if *offline {
                    phoenix_i18n::t!("status.offline")
                } else {
                    phoenix_i18n::t!("status.online")
                };
                Some(format!("{title} — {count}").into())
            }
            MemberRow::Member(_) => None,
        }
    }
}

pub struct ListsSlice {
    pub sidebar_rows: Vec<SidebarRow>,
    pub sidebar_rows_guild: Option<Id>,
    pub member_rows: Vec<MemberRow>,
    pub guild_list: ListState,
    pub sidebar_list: ListState,
    pub message_list: ListState,
    pub member_list: ListState,
}

impl ListsSlice {
    pub fn new(message_list: ListState) -> Self {
        Self {
            sidebar_rows: Vec::new(),
            sidebar_rows_guild: None,
            member_rows: Vec::new(),
            guild_list: ListState::new(0, ListAlignment::Top, px(200.)),
            sidebar_list: ListState::new(0, ListAlignment::Top, px(300.)).measure_all(),
            message_list,
            member_list: ListState::new(0, ListAlignment::Top, px(300.)),
        }
    }
}
