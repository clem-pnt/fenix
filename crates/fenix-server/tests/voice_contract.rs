//! Two accounts join a voice channel through the main gateway and talk through the real client
//! voice stack (`phoenix-voice`): voice gateway, UDP discovery, encryption and the relay.

use std::time::Duration;

use phoenix_api::Gateway;
use phoenix_api::gateway::{GatewayConfig, GatewayEvent};
use phoenix_api::models::Snowflake;
use phoenix_api::props::ClientProperties;
use phoenix_api::rest::RestClient;
use phoenix_voice::connection::{AudioIn, AudioOut, VoiceConfig, VoiceEvent, connect};
use phoenix_voice::gateway::protocol::VoiceConnectInfo;
use reqwest::Method;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;

async fn start() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = fenix_server::State::ephemeral("aragonite", &base).unwrap();
    tokio::spawn(async move {
        axum::serve(listener, fenix_server::http::router(state))
            .await
            .unwrap()
    });
    base
}

async fn wait_for(
    rx: &mut UnboundedReceiver<GatewayEvent>,
    what: &str,
    pred: impl Fn(&GatewayEvent) -> bool,
) -> GatewayEvent {
    loop {
        let ev = timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap_or_else(|_| panic!("timeout waiting for {what}"))
            .expect("gateway closed");
        if pred(&ev) {
            return ev;
        }
    }
}

struct Account {
    token: String,
    rest: RestClient,
    id: String,
}

async fn account(api: &str, username: &str) -> Account {
    let anon = RestClient::with_base(None, ClientProperties::default(), api);
    let reg = anon
        .request_json(
            Method::POST,
            "/auth/register",
            Some(json!({ "username": username, "password": "motdepasse" })),
        )
        .await
        .unwrap();
    let token = reg["token"].as_str().unwrap().to_owned();
    Account {
        token: token.clone(),
        rest: RestClient::with_base(Some(token), ClientProperties::default(), api),
        id: reg["user_id"].as_str().unwrap().to_owned(),
    }
}

fn gateway(
    token: &str,
    base: &str,
) -> (
    phoenix_api::gateway::GatewayHandle,
    UnboundedReceiver<GatewayEvent>,
) {
    let mut cfg = GatewayConfig::new(token);
    cfg.url = format!("{}/gateway", base.replacen("http://", "ws://", 1));
    Gateway::spawn(cfg)
}

async fn join(
    who: &Account,
    handle: &phoenix_api::gateway::GatewayHandle,
    events: &mut UnboundedReceiver<GatewayEvent>,
    gid: &str,
    vc: &str,
) -> VoiceConfig {
    let guild = Snowflake(gid.parse().unwrap());
    let channel = Snowflake(vc.parse().unwrap());
    handle
        .update_voice_state(Some(guild), Some(channel), false, false)
        .unwrap();
    let me = who.id.clone();
    let state = wait_for(events, "own VOICE_STATE_UPDATE", |e| {
        matches!(e, GatewayEvent::VoiceStateUpdate(v) if v.user_id.to_string() == me && v.channel_id.is_some())
    })
    .await;
    let GatewayEvent::VoiceStateUpdate(state) = state else {
        unreachable!()
    };
    let server = wait_for(events, "VOICE_SERVER_UPDATE", |e| {
        matches!(e, GatewayEvent::VoiceServerUpdate(_))
    })
    .await;
    let GatewayEvent::VoiceServerUpdate(server) = server else {
        unreachable!()
    };
    assert_eq!(server.guild_id, Some(guild));
    let endpoint = server.endpoint.expect("endpoint");
    assert!(
        endpoint.starts_with("ws://") && endpoint.ends_with("/voice"),
        "{endpoint}"
    );
    VoiceConfig {
        info: VoiceConnectInfo {
            endpoint,
            server_id: gid.to_owned(),
            user_id: who.id.clone(),
            session_id: state.session_id.clone(),
            token: server.token,
            max_dave_protocol_version: 1,
            stream: false,
        },
        channel_id: channel.0,
        user_id: who.id.parse().unwrap(),
        persistent_key: None,
    }
}

async fn connected(events: &mut UnboundedReceiver<VoiceEvent>, who: &str) {
    loop {
        match timeout(Duration::from_secs(15), events.recv()).await {
            Ok(Some(VoiceEvent::Connected { mode, .. })) => {
                assert_eq!(mode, "aead_aes256_gcm_rtpsize");
                return;
            }
            Ok(Some(VoiceEvent::Disconnected { reason, .. })) => panic!("{who} voice: {reason}"),
            Ok(Some(_)) => {}
            _ => panic!("{who} voice never connected"),
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_people_talk_in_a_voice_channel() {
    let base = start().await;
    let api = format!("{base}/api/v9");
    let clem = account(&api, "clem").await;
    let alice = account(&api, "alice").await;
    let g = clem
        .rest
        .request_json(
            Method::POST,
            "/guilds",
            Some(json!({ "name": "Aragonite" })),
        )
        .await
        .unwrap();
    let gid = g["id"].as_str().unwrap().to_owned();
    let text = g["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == 0)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let vc = clem
        .rest
        .request_json(
            Method::POST,
            &format!("/guilds/{gid}/channels"),
            Some(json!({ "name": "Vocal", "type": 2 })),
        )
        .await
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Text channels are not joinable.
    let inv = clem
        .rest
        .request_json(
            Method::POST,
            &format!("/channels/{text}/invites"),
            Some(json!({})),
        )
        .await
        .unwrap();
    alice
        .rest
        .request_json(
            Method::POST,
            &format!("/invites/{}", inv["code"].as_str().unwrap()),
            Some(json!({})),
        )
        .await
        .unwrap();
    let (gc, mut ce) = gateway(&clem.token, &base);
    wait_for(&mut ce, "clem READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;
    let (ga, mut ae) = gateway(&alice.token, &base);
    wait_for(&mut ae, "alice READY", |e| {
        matches!(e, GatewayEvent::Ready(_))
    })
    .await;

    let clem_cfg = join(&clem, &gc, &mut ce, &gid, &vc).await;
    // Alice sees Clem arrive in the channel.
    let clem_id = clem.id.clone();
    wait_for(&mut ae, "clem in voice", |e| {
        matches!(e, GatewayEvent::VoiceStateUpdate(v) if v.user_id.to_string() == clem_id && v.channel_id.is_some())
    })
    .await;
    let alice_cfg = join(&alice, &ga, &mut ae, &gid, &vc).await;

    let (heard_tx, mut heard) = unbounded_channel::<AudioIn>();
    let (_clem_out, clem_audio) = unbounded_channel::<AudioOut>();
    let (clem_conn, mut clem_ev) = connect(
        clem_cfg,
        clem_audio,
        Box::new(move |a| drop(heard_tx.send(a))),
    );
    connected(&mut clem_ev, "clem").await;
    let (alice_out, alice_audio) = unbounded_channel::<AudioOut>();
    let (alice_conn, mut alice_ev) = connect(alice_cfg, alice_audio, Box::new(|_| {}));
    connected(&mut alice_ev, "alice").await;

    // Alice speaks: Clem receives her Opus frames, attributed to her.
    let frame = vec![0xfc, 0x01, 0x02, 0x03, 0x04, 0x05];
    let alice_id: u64 = alice.id.parse().unwrap();
    let got = timeout(Duration::from_secs(10), async {
        loop {
            alice_out.send(AudioOut::Frame(frame.clone())).unwrap();
            tokio::time::sleep(Duration::from_millis(20)).await;
            if let Ok(a) = heard.try_recv() {
                return a;
            }
        }
    })
    .await
    .expect("clem never heard alice");
    assert_eq!(got.user_id, alice_id);

    // Leaving through the main gateway clears the state for everyone.
    ga.update_voice_state(None, None, false, false).unwrap();
    let alice_id = alice.id.clone();
    wait_for(&mut ce, "alice left", |e| {
        matches!(e, GatewayEvent::VoiceStateUpdate(v) if v.user_id.to_string() == alice_id && v.channel_id.is_none())
    })
    .await;
    alice_conn.close();
    clem_conn.close();

    // Text channels cannot be joined.
    gc.update_voice_state(
        Some(Snowflake(gid.parse().unwrap())),
        Some(Snowflake(text.parse().unwrap())),
        false,
        false,
    )
    .unwrap();
    assert!(
        timeout(Duration::from_millis(800), async {
            loop {
                if let Some(GatewayEvent::VoiceServerUpdate(_)) = ce.recv().await {
                    return;
                }
            }
        })
        .await
        .is_err()
    );
}
