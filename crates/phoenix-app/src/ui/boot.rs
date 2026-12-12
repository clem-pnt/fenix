use gpui::{AnyElement, Context, Window};

pub use phoenix_shell_ui::boot::*;

use crate::app::{PhoenixApp, Screen};

pub fn new() -> Boot {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    Boot::new(pick_tip(seed))
}

pub fn pick_tip(seed: u64) -> usize {
    let mut r = crate::ui::chat::skeleton::Rng::new(seed);
    r.int(0, TIPS as u32 - 1) as usize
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
    fn every_tip_has_a_translation() {
        for code in ["en-US", "fr"] {
            for i in 0..TIPS {
                let key = tip_key(i);
                assert_ne!(crate::i18n::t_in(code, &key, &[]).as_ref(), key);
            }
        }
    }
}
