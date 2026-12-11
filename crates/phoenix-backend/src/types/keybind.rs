use gpui::SharedString;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Unassigned,
    PushToTalk,
    PushToTalkPriority,
    PushToMute,
    VadPriority,
    ToggleMute,
    ToggleDeafen,
    ToggleVoiceMode,
    ToggleStreamerMode,
    ToggleVoiceChannelChat,
    ToggleCamera,
    NavigateBack,
    NavigateForward,
    SwitchToVoiceChannel,
    DisconnectFromVoiceChannel,
    SaveClip,
    ToggleOverlay,
}

pub const ACTIONS: &[Action] = &[
    Action::Unassigned,
    Action::PushToTalk,
    Action::PushToTalkPriority,
    Action::PushToMute,
    Action::VadPriority,
    Action::ToggleMute,
    Action::ToggleDeafen,
    Action::ToggleVoiceMode,
    Action::ToggleStreamerMode,
    Action::ToggleVoiceChannelChat,
    Action::ToggleCamera,
    Action::NavigateBack,
    Action::NavigateForward,
    Action::SwitchToVoiceChannel,
    Action::DisconnectFromVoiceChannel,
    Action::SaveClip,
    Action::ToggleOverlay,
];

impl Action {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unassigned => "UNASSIGNED",
            Self::PushToTalk => "PUSH_TO_TALK",
            Self::PushToTalkPriority => "PUSH_TO_TALK_PRIORITY",
            Self::PushToMute => "PUSH_TO_MUTE",
            Self::VadPriority => "VAD_PRIORITY",
            Self::ToggleMute => "TOGGLE_MUTE",
            Self::ToggleDeafen => "TOGGLE_DEAFEN",
            Self::ToggleVoiceMode => "TOGGLE_VOICE_MODE",
            Self::ToggleStreamerMode => "TOGGLE_STREAMER_MODE",
            Self::ToggleVoiceChannelChat => "TOGGLE_VOICE_CHANNEL_CHAT",
            Self::ToggleCamera => "TOGGLE_CAMERA",
            Self::NavigateBack => "NAVIGATE_BACK",
            Self::NavigateForward => "NAVIGATE_FORWARD",
            Self::SwitchToVoiceChannel => "SWITCH_TO_VOICE_CHANNEL",
            Self::DisconnectFromVoiceChannel => "DISCONNECT_FROM_VOICE_CHANNEL",
            Self::SaveClip => "SAVE_CLIP",
            Self::ToggleOverlay => "TOGGLE_OVERLAY",
        }
    }

    pub fn from_code(s: &str) -> Self {
        ACTIONS
            .iter()
            .copied()
            .find(|a| a.code() == s)
            .unwrap_or(Self::Unassigned)
    }

    fn key(self) -> &'static str {
        match self {
            Self::Unassigned => "unassigned",
            Self::PushToTalk => "ptt",
            Self::PushToTalkPriority => "ptt_priority",
            Self::PushToMute => "ptm",
            Self::VadPriority => "vad_priority",
            Self::ToggleMute => "mute",
            Self::ToggleDeafen => "deafen",
            Self::ToggleVoiceMode => "voice_mode",
            Self::ToggleStreamerMode => "streamer",
            Self::ToggleVoiceChannelChat => "voice_chat",
            Self::ToggleCamera => "camera",
            Self::NavigateBack => "back",
            Self::NavigateForward => "forward",
            Self::SwitchToVoiceChannel => "switch_voice",
            Self::DisconnectFromVoiceChannel => "disconnect",
            Self::SaveClip => "save_clip",
            Self::ToggleOverlay => "toggle_overlay",
        }
    }

    pub fn label(self) -> SharedString {
        phoenix_i18n::t!(&format!("kb.act.{}", self.key()))
    }

    pub fn description(self) -> Option<SharedString> {
        match self {
            Self::SwitchToVoiceChannel | Self::DisconnectFromVoiceChannel => None,
            a => Some(phoenix_i18n::t!(&format!("kb.desc.{}", a.key()))),
        }
    }

    pub fn hold(self) -> bool {
        matches!(
            self,
            Self::PushToTalk | Self::PushToTalkPriority | Self::PushToMute | Self::VadPriority
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keybind {
    pub id: u64,
    pub action: Action,
    pub shortcut: String,
    pub enabled: bool,
    pub channel: Option<u64>,
}

impl Keybind {
    pub fn to_json(&self) -> Value {
        json!({ "id": self.id, "action": self.action.code(), "shortcut": self.shortcut, "enabled": self.enabled, "channel_id": self.channel })
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            id: v.get("id")?.as_u64()?,
            action: Action::from_code(v.get("action").and_then(Value::as_str).unwrap_or_default()),
            shortcut: v
                .get("shortcut")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            channel: v.get("channel_id").and_then(Value::as_u64),
        })
    }

    pub fn fires_on(&self, stroke: &str) -> bool {
        self.enabled
            && self.action != Action::Unassigned
            && !self.shortcut.is_empty()
            && self.shortcut == stroke
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_assigned_bindings_fire() {
        let mut k = Keybind {
            id: 0,
            action: Action::ToggleMute,
            shortcut: "ctrl-m".into(),
            enabled: true,
            channel: None,
        };
        assert!(k.fires_on("ctrl-m"));
        assert!(!k.fires_on("m"));
        k.enabled = false;
        assert!(!k.fires_on("ctrl-m"));
        k.enabled = true;
        k.action = Action::Unassigned;
        assert!(!k.fires_on("ctrl-m"));
    }
}
