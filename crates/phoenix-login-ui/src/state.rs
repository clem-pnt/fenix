use gpui::{AppContext as _, Context, Entity, SharedString, Window};
use gpui_component::input::{InputState, TextareaState};
use phoenix_backend::{
    backend::{AccountStatus, SuspendedHub, Violation},
    types::auth::{MfaMethod, MfaOptions, MfaSlide},
};

pub const BACKUP_WAIT: u8 = 10;

pub fn clamp_code(code: &str, max: usize) -> Option<String> {
    let mut units = 0;
    let mut out = String::new();
    for ch in code.chars() {
        units += ch.len_utf16();
        if units > max {
            return Some(out);
        }
        out.push(ch);
    }
    None
}

#[derive(Default)]
pub struct MfaFlow {
    pub methods: Vec<MfaMethod>,
    pub slide: MfaSlide,
    pub error: Option<SharedString>,
    pub submitting: bool,
    pub sms_phone: Option<SharedString>,
    pub sms_sending: bool,
    pub backup_wait: u8,
    pub pending_input: bool,
    pub generation: u64,
}

impl MfaFlow {
    pub fn new(opts: MfaOptions) -> Self {
        let methods = opts.methods();
        let slide = methods.first().map_or(MfaSlide::Select, |m| m.slide());
        Self {
            methods,
            slide,
            ..Default::default()
        }
    }

    pub fn can_choose(&self) -> bool {
        self.methods.len() > 1
    }

    pub fn enter(&mut self, slide: MfaSlide) {
        self.slide = slide;
        self.error = None;
        self.submitting = false;
        self.sms_phone = None;
        self.sms_sending = false;
        self.backup_wait = if slide == MfaSlide::Backup {
            BACKUP_WAIT
        } else {
            0
        };
        self.pending_input = slide.has_input();
        self.generation += 1;
    }
}

pub struct LoginForm {
    /// Instance address.
    pub server: Entity<InputState>,
    pub email: Entity<InputState>,
    pub password: Entity<InputState>,
    pub token: Entity<InputState>,
    pub with_token: bool,
    pub mfa: Entity<InputState>,
    pub phone: Entity<InputState>,
    pub mfa_step: bool,
    pub error: Option<SharedString>,
    pub account: Option<AccountStatus>,
    pub busy: bool,
}

impl LoginForm {
    pub fn new<T: 'static>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let current = phoenix_api::instance::base();
        Self {
            server: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("chat.exemple.org")
                    .default_value(current)
            }),
            email: cx.new(|cx| InputState::new(window, cx)),
            password: cx.new(|cx| InputState::new(window, cx).masked(true)),
            token: cx.new(|cx| InputState::new(window, cx).masked(true)),
            with_token: false,
            mfa: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(phoenix_i18n::t!("login_mfa.code_placeholder"))
            }),
            phone: cx.new(|cx| InputState::new(window, cx)),
            mfa_step: false,
            error: None,
            account: None,
            busy: false,
        }
    }
}

#[derive(Default)]
pub struct LoginUi {
    pub mfa: MfaFlow,
    pub phone: PhoneForm,
    pub suspended: SuspendedView,
    pub reveal_password: bool,
    pub adding: bool,
    pub clear_fields: bool,
    pub logged_out: bool,
    pub register: Option<crate::register::RegisterForm>,
}

pub const CODE_LEN: usize = 6;
pub const PAGE: usize = 3;
pub const HELP_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const APPEALS_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const TOS_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const GUIDELINES_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const AGE_VERIFICATION_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const DSA_LINK: &str = "https://github.com/clem-pnt/fenix";
pub const SOMETHING_ELSE: u8 = 3;
pub const NOTE_MAX: usize = 1024;

#[derive(Default)]
pub struct PhoneForm {
    pub error: Option<SharedString>,
    pub submitting: bool,
    pub pending_focus: bool,
    pub generation: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum HubState {
    #[default]
    Loading,
    Failed,
    Expired,
    Ready(SuspendedHub),
}

#[derive(Default)]
pub struct SuspendedView {
    pub hub: HubState,
    pub open: [bool; 2],
    pub shown: [usize; 2],
    pub detail: Option<u64>,
    pub appeal: Option<Appeal>,
    pub generation: u64,
    pub signed_in: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppealStep {
    SpeedBump,
    Signal,
    Confirm,
    Sent,
}

impl AppealStep {
    pub fn next(self) -> Option<Self> {
        match self {
            Self::SpeedBump => Some(Self::Signal),
            Self::Signal => Some(Self::Confirm),
            Self::Confirm => Some(Self::Sent),
            Self::Sent => None,
        }
    }

    pub fn prev(self) -> Option<Self> {
        match self {
            Self::Signal => Some(Self::SpeedBump),
            Self::Confirm => Some(Self::Signal),
            Self::SpeedBump | Self::Sent => None,
        }
    }
}

pub const SIGNALS: [u8; 4] = [0, 1, 2, 3];

pub fn signal_label(signal: u8) -> SharedString {
    match signal {
        0 => phoenix_i18n::t!("login.appeal.signal_didnt_violate"),
        1 => phoenix_i18n::t!("login.appeal.signal_too_strict"),
        2 => phoenix_i18n::t!("login.appeal.signal_penalty"),
        _ => phoenix_i18n::t!("login.appeal.signal_else"),
    }
}

#[derive(Clone)]
pub struct Appeal {
    pub violation: u64,
    pub step: AppealStep,
    pub signal: Option<u8>,
    pub submitting: bool,
    pub error: Option<SharedString>,
    pub note: Option<Entity<TextareaState>>,
    pub editing_note: bool,
}

impl Appeal {
    pub fn note_text(&self, cx: &gpui::App) -> String {
        self.note
            .as_ref()
            .map(|n| n.read(cx).value().chars().take(NOTE_MAX).collect())
            .unwrap_or_default()
    }
}

pub fn dsa_eligible(ui: &LoginUi) -> bool {
    matches!(&ui.suspended.hub, HubState::Ready(h) if h.dsa_eligible)
}

pub fn age_verify(ui: &LoginUi, v: &Violation) -> bool {
    v.coppa && matches!(&ui.suspended.hub, HubState::Ready(h) if h.age_verify)
}

pub fn underage_decided(ui: &LoginUi, v: &Violation) -> bool {
    v.coppa && matches!(&ui.suspended.hub, HubState::Ready(h) if h.underage_decided)
}

impl SuspendedView {
    pub fn shown(&self, list: usize, total: usize) -> usize {
        (PAGE + self.shown[list]).min(total)
    }

    pub fn next_page(&self, list: usize, total: usize) -> usize {
        total.saturating_sub(self.shown(list, total)).min(PAGE)
    }
}

pub fn violation(ui: &LoginUi, id: u64) -> Option<&Violation> {
    let HubState::Ready(hub) = &ui.suspended.hub else {
        return None;
    };
    hub.violations.iter().find(|v| v.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_follow_the_client_order() {
        let all = MfaOptions {
            totp: true,
            sms: true,
            backup: true,
            webauthn: true,
        };
        assert_eq!(
            all.methods(),
            vec![
                MfaMethod::Webauthn,
                MfaMethod::Totp,
                MfaMethod::Backup,
                MfaMethod::Sms
            ]
        );
        let flow = MfaFlow::new(MfaOptions {
            totp: true,
            backup: true,
            ..Default::default()
        });
        assert_eq!(flow.slide, MfaSlide::Totp);
        assert!(flow.can_choose());
        let key = MfaFlow::new(MfaOptions {
            webauthn: true,
            ..Default::default()
        });
        assert_eq!(key.slide, MfaSlide::Webauthn);
        assert!(!key.can_choose());
        assert_eq!(MfaFlow::new(MfaOptions::default()).slide, MfaSlide::Select);
        assert_eq!(MfaMethod::Backup.api().api_name(), "backup");
    }

    #[test]
    fn codes_follow_the_client_limits() {
        assert!(MfaSlide::Totp.can_submit("123456"));
        assert!(!MfaSlide::Totp.can_submit("12345"));
        assert!(!MfaSlide::Totp.can_submit("123 456"));
        assert!(MfaSlide::Sms.can_submit("654321"));
        assert!(!MfaSlide::Sms.can_submit("6543210"));
        assert!(!MfaSlide::BackupAck.can_submit("abcd123"));
        assert_eq!(
            MfaSlide::BackupAck.payload("abcd-1234"),
            Some((MfaMethod::Backup, "abcd1234".into()))
        );
        assert_eq!(
            MfaSlide::Totp.payload("123456"),
            Some((MfaMethod::Totp, "123456".into()))
        );
        assert_eq!(MfaSlide::Backup.payload("abcd1234"), None);
        assert_eq!(MfaSlide::Webauthn.payload("x"), None);
        assert_eq!(clamp_code("123 456", 6).as_deref(), Some("123 45"));
        assert_eq!(clamp_code("123456", 6), None);
        assert_eq!(clamp_code("abcd-1234-x", 11), None);
        assert_eq!(
            clamp_code("abcd-1234-xy", 11).as_deref(),
            Some("abcd-1234-x")
        );
        assert_eq!(MfaSlide::Totp.max_len(), Some(6));
        assert_eq!(MfaSlide::Sms.max_len(), Some(10));
        assert_eq!(MfaSlide::Select.max_len(), None);
    }

    #[test]
    fn entering_a_slide_resets_its_state() {
        let mut flow = MfaFlow::new(MfaOptions {
            totp: true,
            backup: true,
            ..Default::default()
        });
        flow.error = Some("Invalid two-factor code".into());
        flow.submitting = true;
        flow.enter(MfaSlide::Backup);
        assert_eq!(
            (
                flow.error.clone(),
                flow.submitting,
                flow.backup_wait,
                flow.pending_input
            ),
            (None, false, BACKUP_WAIT, false)
        );
        let g = flow.generation;
        flow.enter(MfaSlide::BackupAck);
        assert_eq!((flow.backup_wait, flow.pending_input), (0, true));
        assert!(flow.generation > g);
    }



}
