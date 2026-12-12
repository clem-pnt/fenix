use crate::ActionRequest;
use phoenix_api::rest::guild_manage::AdminCall;
use phoenix_backend::guard::*;
use phoenix_backend::types::commands::{ModAction, ParityReply, ParityRequest};

#[test]
fn protected_writes_stay_off_by_default_and_examples_never_enable_them() {
    assert!(!phoenix_backend::types::local_prefs::LocalPrefs::default().protected_writes());
    assert!(!writes_enabled());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../phoenix-shots/examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let src = std::fs::read_to_string(&path).unwrap();
            assert!(
                !src.contains("set_writes_enabled"),
                "{} enables protected writes",
                path.display()
            );
            seen += 1;
        }
    }
    assert!(seen > 0);
}
use phoenix_api::{RestClient, models::Snowflake};
use phoenix_model::Id;

const G: Snowflake = Snowflake(1);
const U: Snowflake = Snowflake(2);

fn sink() -> phoenix_backend::backend::EventSink {
    std::sync::Arc::new(|_| {})
}

fn rest_at(addr: std::net::SocketAddr) -> RestClient {
    RestClient::with_base(
        Some("test-token".into()),
        phoenix_api::ClientProperties::linux_desktop(),
        format!("http://{addr}"),
    )
}

fn moderate(action: ModAction) -> ParityRequest {
    ParityRequest::Moderate {
        guild: Id(1),
        user: Id(2),
        action,
        reason: None,
    }
}

async fn untouched(listener: &tokio::net::TcpListener) -> bool {
    tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept())
        .await
        .is_err()
}

async fn one_request(listener: tokio::net::TcpListener) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut sock, _) = listener.accept().await.unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = sock.read(&mut chunk).await.unwrap();
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf).into_owned();
        if let Some(end) = text.find("\r\n\r\n") {
            let len = text[..end]
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            if buf.len() >= end + 4 + len {
                break;
            }
        }
        if n == 0 {
            break;
        }
    }
    sock.write_all(b"HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n")
        .await
        .unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

async fn refused_offline(allowed: bool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest = rest_at(listener.local_addr().unwrap());
    for action in [
        ModAction::Kick,
        ModAction::Ban(0),
        ModAction::Timeout(60),
        ModAction::Timeout(0),
        ModAction::Unban,
    ] {
        let err = phoenix_discord::commands_exec::request_with(
            allowed,
            rest.clone(),
            moderate(action),
            sink(),
        )
        .await
        .unwrap_err();
        assert!(err.0.starts_with("write blocked: "), "{}", err.0);
    }
    let ban = phoenix_discord::commands_exec::request_with(
        allowed,
        rest.clone(),
        moderate(ModAction::Ban(0)),
        sink(),
    )
    .await
    .unwrap_err();
    assert_eq!(ban.0, "write blocked: PUT /guilds/1/bans/2");
    for c in [
        AdminCall::Kick { guild: G, user: U },
        AdminCall::Ban {
            guild: G,
            user: U,
            delete_message_seconds: 0,
        },
        AdminCall::Unban { guild: G, user: U },
        AdminCall::AddRoleMember {
            guild: G,
            role: Snowflake(3),
            user: U,
        },
        AdminCall::RemoveRoleMember {
            guild: G,
            role: Snowflake(3),
            user: U,
        },
        AdminCall::IncidentActions {
            guild: G,
            invites_until: None,
            dms_until: None,
            lockdown_hours: Some(1),
        },
    ] {
        let err = phoenix_discord::actions_exec::request_with(
            allowed,
            rest.clone(),
            ActionRequest::Admin(c),
            sink(),
        )
        .await
        .unwrap_err();
        assert!(err.0.starts_with("write blocked: "), "{}", err.0);
    }
    for req in [
        ActionRequest::SetRole {
            guild: Id(1),
            user: Id(2),
            role: Id(3),
            add: true,
        },
        ActionRequest::SetRole {
            guild: Id(1),
            user: Id(2),
            role: Id(3),
            add: false,
        },
        ActionRequest::SetMemberRoles {
            guild: Id(1),
            user: Id(2),
            roles: vec![],
        },
    ] {
        let err = phoenix_discord::actions_exec::request_with(allowed, rest.clone(), req, sink())
            .await
            .unwrap_err();
        assert!(err.0.starts_with("write blocked: "), "{}", err.0);
    }
    assert!(
        untouched(&listener).await,
        "a refused moderation action opened a connection"
    );
}

#[tokio::test]
async fn moderation_is_refused_by_default() {
    assert!(!writes_enabled());
    refused_offline(writes_enabled()).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest = rest_at(listener.local_addr().unwrap());
    let err =
        phoenix_discord::commands_exec::request(rest.clone(), moderate(ModAction::Kick), sink())
            .await
            .unwrap_err();
    assert_eq!(err.0, "write blocked: DELETE /guilds/1/members/2");
    let err = phoenix_discord::actions_exec::request(
        rest,
        ActionRequest::Admin(AdminCall::Kick { guild: G, user: U }),
        sink(),
    )
    .await
    .unwrap_err();
    assert_eq!(err.0, "write blocked: DELETE /guilds/1/members/2");
    assert!(untouched(&listener).await);
}

#[tokio::test]
async fn agents_can_never_moderate() {
    assert!(!permitted(true, true));
    refused_offline(permitted(true, true)).await;
    if agent_session() {
        assert!(!set_writes_enabled(true));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let rest = rest_at(listener.local_addr().unwrap());
        assert!(
            phoenix_discord::commands_exec::request(rest, moderate(ModAction::Ban(0)), sink())
                .await
                .is_err()
        );
        assert!(untouched(&listener).await);
    }
}

#[tokio::test]
async fn allowed_moderation_goes_through_the_normal_send_path() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest = rest_at(listener.local_addr().unwrap());
    let server = tokio::spawn(one_request(listener));
    let out = phoenix_discord::commands_exec::request_with(
        true,
        rest,
        moderate(ModAction::Ban(60)),
        sink(),
    )
    .await
    .unwrap();
    assert!(matches!(out, ParityReply::Done));
    let req = server.await.unwrap();
    let lower = req.to_ascii_lowercase();
    assert!(req.starts_with("PUT /guilds/1/bans/2 HTTP/1.1"), "{req}");
    assert!(lower.contains("authorization: test-token"));
    assert!(!lower.contains("x-super-properties:"));
    assert!(req.contains(r#""delete_message_seconds":60"#), "{req}");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rest = rest_at(listener.local_addr().unwrap());
    let server = tokio::spawn(one_request(listener));
    let out = phoenix_discord::actions_exec::request_with(
        true,
        rest,
        ActionRequest::Admin(AdminCall::Kick { guild: G, user: U }),
        sink(),
    )
    .await
    .unwrap();
    assert!(matches!(
        out,
        crate::ActionReply::Json(serde_json::Value::Null)
    ));
    assert!(
        server
            .await
            .unwrap()
            .starts_with("DELETE /guilds/1/members/2 HTTP/1.1")
    );
}
