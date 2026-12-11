use serde_json::Value;
use std::collections::HashMap;

pub const OPT_IN_CHANNELS_ON: u64 = 16384;
pub const OPT_IN_ENABLED: u64 = 4096;
pub const MESSAGES_FAVORITED: u64 = 2048;
pub const NEW_FORUM_THREADS_ON: u64 = 16384;
pub const NEW_FORUM_THREADS_OFF: u64 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    All,
    Mentions,
    Nothing,
    Inherit,
}

impl Level {
    fn from_value(v: Option<&Value>) -> Self {
        match v.and_then(Value::as_u64) {
            Some(0) => Self::All,
            Some(1) => Self::Mentions,
            Some(2) => Self::Nothing,
            _ => Self::Inherit,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelPrefs {
    pub level: Level,
    pub muted: bool,
    pub until: Option<i64>,
    pub flags: u64,
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuildPrefs {
    pub level: Level,
    pub muted: bool,
    pub until: Option<i64>,
    pub window: i64,
    pub suppress_everyone: bool,
    pub suppress_roles: bool,
    pub channels: HashMap<u64, ChannelPrefs>,
    pub explicit_level: bool,
    pub flags: u64,
    pub highlights_off: bool,
    pub mute_events: bool,
    pub mobile_push: bool,
}

impl Default for GuildPrefs {
    fn default() -> Self {
        Self::with_level(Level::All)
    }
}

impl GuildPrefs {
    fn with_level(level: Level) -> Self {
        Self {
            level,
            muted: false,
            until: None,
            window: -1,
            suppress_everyone: false,
            suppress_roles: false,
            channels: HashMap::new(),
            explicit_level: false,
            flags: 0,
            highlights_off: false,
            mute_events: false,
            mobile_push: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NotifyPrefs {
    pub guilds: HashMap<u64, GuildPrefs>,
    pub defaults: HashMap<u64, Level>,
}

pub fn snowflake(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

pub fn end_time(e: &Value) -> Option<i64> {
    let end = e
        .get("mute_config")
        .and_then(|m| m.get("end_time"))
        .and_then(Value::as_str)?;
    chrono::DateTime::parse_from_rfc3339(end)
        .ok()
        .map(|t| t.timestamp_millis())
}

pub fn mute_active(muted: bool, until: Option<i64>, now_ms: i64) -> bool {
    muted && until.is_none_or(|t| t >= now_ms)
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn read_mute(e: &Value, now_ms: i64) -> (bool, Option<i64>) {
    let until = end_time(e);
    let muted = e.get("muted").and_then(Value::as_bool).unwrap_or(false);
    (mute_active(muted, until, now_ms), until)
}

pub fn mute_now(e: &Value) -> bool {
    read_mute(e, now_ms()).0
}

pub fn parse_entry(e: &Value, default: Level, now_ms: i64) -> GuildPrefs {
    let level = Level::from_value(e.get("message_notifications"));
    let (muted, until) = read_mute(e, now_ms);
    let mut g = GuildPrefs {
        explicit_level: level != Level::Inherit,
        level: if level == Level::Inherit {
            default
        } else {
            level
        },
        muted,
        until,
        window: e
            .get("mute_config")
            .and_then(|m| m.get("selected_time_window"))
            .and_then(Value::as_i64)
            .unwrap_or(-1),
        suppress_everyone: e
            .get("suppress_everyone")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        suppress_roles: e
            .get("suppress_roles")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        channels: HashMap::new(),
        flags: e.get("flags").and_then(Value::as_u64).unwrap_or(0),
        highlights_off: e.get("notify_highlights").and_then(Value::as_u64) == Some(1),
        mute_events: e
            .get("mute_scheduled_events")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        mobile_push: e
            .get("mobile_push")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    };
    let overrides = e.get("channel_overrides");
    let list: Vec<&Value> = match overrides {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Object(o)) => o.values().collect(),
        _ => Vec::new(),
    };
    for o in list {
        if let Some(id) = snowflake(o.get("channel_id")) {
            let (muted, until) = read_mute(o, now_ms);
            g.channels.insert(
                id,
                ChannelPrefs {
                    level: Level::from_value(o.get("message_notifications")),
                    muted,
                    until,
                    flags: o.get("flags").and_then(Value::as_u64).unwrap_or(0),
                    collapsed: o.get("collapsed").and_then(Value::as_bool).unwrap_or(false),
                },
            );
        }
    }
    g
}

impl NotifyPrefs {
    pub fn from_ready(v: Option<&Value>) -> Self {
        Self::from_ready_with_defaults(v, HashMap::new())
    }

    pub fn from_ready_with_defaults(v: Option<&Value>, defaults: HashMap<u64, Level>) -> Self {
        let mut p = Self {
            defaults,
            ..Self::default()
        };
        let entries = v
            .and_then(|v| v.get("entries").or(Some(v)))
            .and_then(Value::as_array);
        for e in entries.into_iter().flatten() {
            p.update(e);
        }
        p
    }

    pub fn update(&mut self, e: &Value) {
        let id = snowflake(e.get("guild_id")).unwrap_or(0);
        let entry = parse_entry(e, self.default_level(id), now_ms());
        self.guilds.insert(id, entry);
    }

    pub fn set_default(&mut self, guild: u64, level: Level) {
        self.defaults.insert(guild, level);
        if let Some(g) = self.guilds.get_mut(&guild).filter(|g| !g.explicit_level) {
            g.level = level;
        }
    }

    fn default_level(&self, guild: u64) -> Level {
        if guild == 0 {
            return Level::All;
        }
        self.defaults.get(&guild).copied().unwrap_or(Level::All)
    }

    pub fn guild(&self, guild: Option<u64>) -> GuildPrefs {
        let g = guild.unwrap_or(0);
        self.guilds
            .get(&g)
            .cloned()
            .unwrap_or_else(|| GuildPrefs::with_level(self.default_level(g)))
    }

    fn channel_prefs(&self, guild: Option<u64>, channel: u64) -> Option<&ChannelPrefs> {
        self.guilds.get(&guild.unwrap_or(0))?.channels.get(&channel)
    }

    pub fn is_messages_favorite(&self, channel: u64) -> bool {
        self.channel_prefs(None, channel)
            .is_some_and(|c| c.flags & MESSAGES_FAVORITED != 0)
    }

    pub fn is_guild_muted(&self, guild: Option<u64>) -> bool {
        self.guilds
            .get(&guild.unwrap_or(0))
            .is_some_and(|g| mute_active(g.muted, g.until, now_ms()))
    }

    pub fn is_channel_muted(&self, guild: Option<u64>, channel: u64) -> bool {
        self.channel_prefs(guild, channel)
            .is_some_and(|c| mute_active(c.muted, c.until, now_ms()))
    }

    pub fn collapsed_categories(&self) -> std::collections::HashSet<u64> {
        self.guilds
            .iter()
            .filter(|(g, _)| **g != 0)
            .flat_map(|(_, p)| {
                p.channels
                    .iter()
                    .filter(|(_, c)| c.collapsed)
                    .map(|(id, _)| *id)
            })
            .collect()
    }

    pub fn is_category_muted(&self, guild: Option<u64>, parent: Option<u64>) -> bool {
        parent.is_some_and(|p| self.is_channel_muted(guild, p))
    }

    pub fn is_guild_or_category_or_channel_muted(
        &self,
        guild: Option<u64>,
        channel: u64,
        parent: Option<u64>,
    ) -> bool {
        self.is_guild_muted(guild)
            || self.is_category_muted(guild, parent)
            || self.is_channel_muted(guild, channel)
    }

    pub fn resolved_level(&self, guild: Option<u64>, channel: u64, parent: Option<u64>) -> Level {
        let own = |c: u64| {
            self.channel_prefs(guild, c)
                .map(|c| c.level)
                .filter(|l| *l != Level::Inherit)
        };
        own(channel)
            .or_else(|| parent.and_then(own))
            .unwrap_or_else(|| self.guild(guild).level)
    }

    pub fn header_bell_slashed(
        &self,
        guild: Option<u64>,
        channel: u64,
        parent: Option<u64>,
    ) -> bool {
        guild.is_some()
            && (self.is_channel_muted(guild, channel)
                || self.resolved_level(guild, channel, parent) != Level::All)
    }

    pub fn allow_no_messages(&self, guild: Option<u64>, channel: u64, parent: Option<u64>) -> bool {
        self.is_guild_or_category_or_channel_muted(guild, channel, parent)
            || self.resolved_level(guild, channel, parent) == Level::Nothing
            || (self.is_opt_in_enabled(guild)
                && !self.is_channel_or_parent_opted_in(guild, channel, parent))
    }

    pub fn is_opt_in_enabled(&self, guild: Option<u64>) -> bool {
        guild.is_some_and(|g| {
            self.guilds
                .get(&g)
                .is_some_and(|gp| gp.flags & OPT_IN_CHANNELS_ON != 0)
        })
    }

    pub fn is_channel_opted_in(&self, guild: Option<u64>, channel: u64) -> bool {
        self.channel_prefs(guild, channel)
            .is_some_and(|c| c.flags & OPT_IN_ENABLED != 0)
    }

    pub fn is_channel_or_parent_opted_in(
        &self,
        guild: Option<u64>,
        channel: u64,
        parent: Option<u64>,
    ) -> bool {
        guild.is_some()
            && (self.is_channel_opted_in(guild, channel)
                || parent.is_some_and(|p| self.is_channel_opted_in(guild, p)))
    }

    pub fn new_forum_threads_created(
        &self,
        guild: Option<u64>,
        channel: u64,
        parent: Option<u64>,
    ) -> bool {
        if let Some(c) = self.channel_prefs(guild, channel) {
            if c.flags & NEW_FORUM_THREADS_ON != 0 {
                return true;
            }
            if c.flags & NEW_FORUM_THREADS_OFF != 0 {
                return false;
            }
        }
        self.resolved_level(guild, channel, parent) == Level::All
    }
}

impl Level {
    pub fn from_default(v: Option<u8>) -> Self {
        if v == Some(1) {
            Self::Mentions
        } else {
            Self::All
        }
    }
}
