use super::*;

impl phoenix_settings_ui::keybinds_view::KeybindsHost for PhoenixApp {
    fn keybind_recording() -> Option<u64> {
        crate::keybinds::recording()
    }

    fn set_keybind_recording(id: Option<u64>) {
        crate::keybinds::set_recording(id);
    }

    fn shortcut_label(shortcut: &str) -> String {
        crate::voice::ptt::label(shortcut)
    }

    fn add_keybind(list: &mut Vec<crate::keybinds::Keybind>) {
        crate::keybinds::add(list);
    }

    fn edit_keybind(
        &mut self,
        id: u64,
        f: impl FnOnce(&mut crate::keybinds::Keybind),
        cx: &mut Context<Self>,
    ) {
        crate::keybinds::edit(self, id, f, cx);
    }

    fn keybind_portal_active() -> bool {
        crate::keybinds::portal_active()
    }

    fn keybind_portal_trigger(id: u64) -> Option<Option<String>> {
        crate::keybinds::portal_trigger(id)
    }

    fn configure_keybind_portal() {
        crate::voice::call::configure_portal();
    }

    fn strong_text(text: &str) -> gpui::StyledText {
        phoenix_modals_ui::card::strong_marked(text)
    }

    fn voice_channel_row(&self, id: Id, name: SharedString, guild: SharedString) -> AnyElement {
        crate::ui::modals::voice_pick::channel_row(self, id, name, guild).into_any_element()
    }

    fn open_voice_pick(&mut self, keybind: u64) {
        crate::actions::open_modal(
            crate::ui::modals::Modal::VoicePick(crate::ui::modals::voice_pick::VoicePick {
                keybind,
                search: None,
            }),
            None,
        );
    }
}
