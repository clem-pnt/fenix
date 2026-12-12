use gpui::{AnyElement, Context, Window};

pub use phoenix_shell_ui::boot::*;

use crate::app::{PhoenixApp, Screen};

pub fn new() -> Boot {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    Boot::new(pick_tip(seed, crate::i18n::locale()))
}

pub fn pick_tip(seed: u64, locale: &str) -> usize {
    let n = if locale.starts_with("en-") {
        TIPS + 1
    } else {
        TIPS
    };
    let mut r = crate::ui::chat::skeleton::Rng::new(seed);
    r.int(0, n as u32 - 1) as usize
}

pub fn stable(app: &PhoenixApp) -> bool {
    if !crate::fonts::ready() {
        return false;
    }
    if app.screen == Screen::Login {
        return !app.login.busy;
    }
    let text_like = |ch: crate::model::Id| {
        app.channels.get(&ch).is_none_or(|c| {
            !matches!(
                c.kind,
                crate::model::ChannelKind::Forum
                    | crate::model::ChannelKind::Voice
                    | crate::model::ChannelKind::Category
            )
        })
    };
    match app.sel.channel {
        Some(ch) if text_like(ch) => app.messages.get(&ch).is_some_and(|e| e.loaded_once),
        _ => true,
    }
}

impl BootHost for PhoenixApp {
    fn boot(&mut self) -> &mut Boot {
        &mut self.boot
    }

    fn boot_ready(&self) -> bool {
        stable(self)
    }

    fn boot_on_main(&self) -> bool {
        self.screen == Screen::Main
    }

    fn boot_fading_on_main(&mut self) {
        if self
            .prefs
            .local
            .flag(crate::ui::server_bar::DISCODO_KEY, false)
        {
            crate::sounds::play("reconnect", 1.);
        }
    }

    fn boot_spinner() -> Option<std::sync::Arc<gpui::Image>> {
        phoenix_desktop::splash::spinner()
    }

    fn boot_key_combo(keys: &'static str) -> gpui::Div {
        crate::shortcuts::combo(keys)
    }

    fn boot_http_get(url: &str) -> Option<Vec<u8>> {
        if phoenix_api::offline::active() {
            return None;
        }
        phoenix_base::net::get(url, Some(std::time::Duration::from_secs(15)))
    }

    fn boot_font_family() -> &'static str {
        crate::fonts::ui_family()
    }
}

pub fn render(
    app: &mut PhoenixApp,
    window: &mut Window,
    _cx: &mut Context<PhoenixApp>,
) -> Option<AnyElement> {
    phoenix_shell_ui::boot::render(app, window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tip_has_a_string_and_the_english_only_one_is_last() {
        for i in 0..=EN_ONLY_TIP {
            let s = crate::i18n::t_in("en-US", &tip_key(i), &[]);
            assert!(!s.starts_with("boot."), "{s}");
        }
        for seed in 0..200 {
            assert!(pick_tip(seed, "fr") < TIPS);
            assert!(pick_tip(seed, "en-US") <= EN_ONLY_TIP);
        }
    }
}
