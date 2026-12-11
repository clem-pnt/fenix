use phoenix_api::rest::members::VoiceMod;
use phoenix_api::rest::reporting::ReportMenu;
use phoenix_api::rest::reporting::ReportStep;
use phoenix_api::rest::reporting::ReportTarget;
use phoenix_model::Id;
use phoenix_model::Message;
use phoenix_model::Reaction;
use phoenix_model::User;

#[derive(Clone, Debug, PartialEq)]
pub enum EventPlace {
    Voice(Id),
    Stage(Id),
    External(String),
}

#[derive(Clone, Debug)]
pub enum ActionRequest {
    Forward {
        from: Id,
        msg: Id,
        guild: Option<Id>,
        to: Vec<Id>,
        comment: String,
    },
    CreateThread {
        channel: Id,
        msg: Id,
        name: String,
    },
    CreateStandaloneThread {
        channel: Id,
        name: String,
        private: bool,
        announcement: bool,
    },
    Remind {
        channel: Id,
        msg: Id,
        due_unix: u64,
    },
    Reminders,
    Reactors {
        channel: Id,
        msg: Id,
        emoji: Reaction,
        burst: bool,
    },
    EmojiSource(u64),
    RemoveReactions {
        channel: Id,
        msg: Id,
        emoji: Option<Reaction>,
    },
    ReportMenu(ReportTarget),
    SubmitReport {
        menu: Box<ReportMenu>,
        target: ReportTarget,
        steps: Vec<ReportStep>,
    },
    SetRole {
        guild: Id,
        user: Id,
        role: Id,
        add: bool,
    },
    SetMemberRoles {
        guild: Id,
        user: Id,
        roles: Vec<Id>,
    },
    UnassignRoleConnection {
        guild: Id,
        role: Id,
    },
    SetNick {
        guild: Id,
        user: Option<Id>,
        nick: String,
    },
    FriendNick {
        user: Id,
        nick: String,
    },
    Ignore {
        user: Id,
        ignored: bool,
    },
    VoiceMod {
        guild: Id,
        user: Id,
        op: VoiceMod,
    },
    CloneChannel {
        guild: Id,
        channel: Id,
        name: String,
    },
    MoveChannels {
        guild: Id,
        entries: Vec<(Id, i32, Option<Option<Id>>)>,
    },
    CreateEvent {
        guild: Id,
        name: String,
        description: String,
        start_unix: u64,
        end_unix: Option<u64>,
        place: EventPlace,
        recurrence: Option<serde_json::Value>,
        image: Option<String>,
    },
    Admin(phoenix_api::rest::guild_manage::AdminCall),
    AdminMfa(
        phoenix_api::rest::guild_manage::AdminCall,
        phoenix_api::rest::guild_manage::AdminMfaMethod,
        crate::types::secret::Secret,
    ),
    SaveFolders(Vec<crate::types::home::GuildFolder>),
    FavoriteEmoji {
        key: String,
        on: bool,
    },
    FavoriteSticker {
        id: u64,
        on: bool,
    },
    FavoriteSound {
        id: u64,
        on: bool,
    },
    FavoriteGif {
        url: String,
        add: Option<phoenix_api::rest::frecency::NewFavoriteGif>,
    },
    Stage(phoenix_api::rest::stage::StageCall),
}

#[derive(Clone, Debug)]
pub enum ActionReply {
    Done,
    Channel(Id),
    Users(Vec<User>),
    Messages(Vec<Message>),
    ReportMenu(Box<ReportMenu>),
    Json(serde_json::Value),
    AdminMfaRequired(Vec<phoenix_api::rest::guild_manage::AdminMfaMethod>),
    AdminMfaRejected,
}
