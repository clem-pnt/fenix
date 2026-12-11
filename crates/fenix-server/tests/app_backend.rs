//! The app's own backend (phoenix-discord, which turns the wire protocol into what the UI shows)
//! pointed at a fenix-server instance: register, READY, create a guild, chat, read history.
//! Its own test binary, because the instance is chosen once per process.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::executor::block_on;
use phoenix_backend::backend::{AppEvent, Backend, Credentials};
use phoenix_backend::types::auth::RegisterRequest;
use phoenix_backend::types::home::{NavReply, NavRequest};
use phoenix_discord::DiscordBackend;
use phoenix_discord::store::MemoryStore;
use phoenix_model::ChannelKind;

#[test]
fn the_app_backend_registers_creates_a_guild_and_chats() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    rt.spawn(async move {
        axum::serve(listener, fenix_server::http::router(state))
            .await
            .unwrap()
    });

    let data = std::env::temp_dir().join(format!("fenix-app-backend-{}", std::process::id()));
    // SAFETY: set before any other thread of this test binary reads the environment.
    unsafe { std::env::set_var("PHOENIX_DATA_DIR", &data) };
    phoenix_api::instance::set(Some(&base)).unwrap();

    let backend = DiscordBackend::with_store(Arc::new(MemoryStore(Mutex::new(None))));
    let (tx, rx) = mpsc::channel::<(u64, String)>();
    let tx = Mutex::new(tx);
    backend.set_event_sink(Arc::new(move |e| {
        if let AppEvent::MessageCreate(m) = e {
            let _ = tx
                .lock()
                .unwrap()
                .send((m.channel.0, m.content.to_string()));
        }
    }));

    let req = RegisterRequest {
        email: "clem@example.org".into(),
        username: "clem".into(),
        global_name: "Clem".into(),
        password: "motdepasse".into(),
        date_of_birth: "2000-01-01".into(),
        consent: true,
        promotional_email_opt_in: None,
    };
    let ready = block_on(backend.register(req))
        .expect("register call")
        .expect("register accepted");
    assert_eq!(ready.me.name.as_ref(), "clem@aragonite");
    assert_eq!(ready.me.display_name.as_ref(), "Clem");
    assert!(ready.guilds.is_empty());

    let reply = block_on(backend.nav(NavRequest::CreateGuild {
        name: "Aragonite".into(),
        icon: None,
        template: None,
        community: None,
    }))
    .expect("create guild");
    let NavReply::Json(g) = reply else {
        panic!("unexpected reply")
    };
    assert!(g["id"].as_str().is_some());

    // A fresh login sees the guild in READY, with the template's channels.
    let again = DiscordBackend::with_store(Arc::new(MemoryStore(Mutex::new(None))));
    let ready = block_on(again.login(Credentials::Password {
        login: "clem@aragonite".into(),
        password: "motdepasse".into(),
        undelete: false,
    }))
    .expect("login");
    let guild = ready
        .guilds
        .iter()
        .find(|x| x.name.as_ref() == "Aragonite")
        .expect("guild in READY");
    let text = ready
        .channels
        .iter()
        .find(|c| c.guild == Some(guild.id) && c.kind == ChannelKind::Text)
        .expect("a text channel");
    assert!(
        ready
            .channels
            .iter()
            .any(|c| c.guild == Some(guild.id) && c.kind == ChannelKind::Category)
    );

    block_on(backend.select_guild(Some(guild.id))).unwrap();
    block_on(backend.select_channel(text.id)).unwrap();
    let sent = block_on(backend.send_message(text.id, "Premier message sur Fenix".into(), None))
        .expect("send");
    assert_eq!(sent.content.as_ref(), "Premier message sur Fenix");
    let (ch, content) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("live MESSAGE_CREATE");
    assert_eq!(
        (ch, content.as_str()),
        (text.id.0, "Premier message sur Fenix")
    );

    let history = block_on(again.load_messages(text.id, None, 50)).expect("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].author, ready.me.id);

    let _ = std::fs::remove_dir_all(&data);
}
