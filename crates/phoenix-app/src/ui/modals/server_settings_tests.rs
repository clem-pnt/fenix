use crate::{
    actions::with_modal,
    app::PhoenixApp,
    ui::modals::{
        Modal,
        server_settings::{available_section, section_index},
    },
};

#[gpui::test]
fn member_without_permissions_gets_no_server_settings(cx: &mut gpui::TestAppContext) {
    use crate::{
        backend::{Backend, Credentials},
        mock::MockBackend,
    };
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            let profile = section_index("menu.gs.profile");
            assert_eq!(available_section(app, guild, profile), None);
            app.open_server_settings(guild, profile, cx);
            assert!(with_modal(|m| m.is_none()));

            app.guilds[0].owner = Some(app.me.id);
            assert_eq!(available_section(app, guild, profile), Some(profile));
            app.open_server_settings(guild, profile, cx);
            assert!(with_modal(
                |m| matches!(m, Some(Modal::ServerSettings(s)) if s.guild == guild)
            ));
            crate::actions::close_modal();
        })
        .unwrap();
}
