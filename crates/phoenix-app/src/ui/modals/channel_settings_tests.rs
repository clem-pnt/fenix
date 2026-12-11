use crate::{
    actions::with_modal,
    app::PhoenixApp,
    ui::modals::{
        Modal,
        channel_settings::{Section, pick_section, with_state},
    },
};

#[gpui::test]
fn channel_settings_tabs_switch(cx: &mut gpui::TestAppContext) {
    use crate::{
        backend::{Backend, Credentials},
        mock::MockBackend,
    };
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        phoenix_modals_ui::slot::install(super::visit_state);
        let channel = app.channels.values().find(|c| c.guild.is_some() && c.kind == crate::model::ChannelKind::Text).map(|c| c.id).unwrap();
        app.open_channel_settings(channel, cx);
        assert!(with_modal(|m| matches!(m, Some(Modal::ChannelSettings(s)) if s.channel == channel && s.section == Section::Overview)));
        for sec in [Section::Permissions, Section::Invites, Section::Integrations, Section::Webhooks, Section::Followed, Section::Overview] {
            pick_section(app, sec, cx);
            assert!(with_modal(|m| matches!(m, Some(Modal::ChannelSettings(s)) if s.section == sec)));
        }
        let mut seen = None;
        with_state(|s| seen = Some(s.channel));
        assert_eq!(seen, Some(channel));
        crate::actions::close_modal();
    }).unwrap();
}
