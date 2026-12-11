use phoenix_api::rest::guild_manage::AdminCall;
use phoenix_api::rest::guild_server::ServerCall;
use phoenix_api::rest::stage::StageCall;
use reqwest::Method;

pub use phoenix_api::rest::guard::{
    GuardedWrite, agent_session, blocked, permitted, read_only, set_writes_enabled, writes_enabled,
};

use crate::types::actions::ActionRequest;
use crate::types::commands::{ModAction, ParityRequest};

fn moderation_call(c: &AdminCall) -> bool {
    matches!(
        c,
        AdminCall::Kick { .. }
            | AdminCall::Ban { .. }
            | AdminCall::Unban { .. }
            | AdminCall::AddRoleMember { .. }
            | AdminCall::RemoveRoleMember { .. }
            | AdminCall::IncidentActions { .. }
            | AdminCall::Server(ServerCall::DeleteGuild { .. })
    )
}

fn stage_moderation(c: &StageCall) -> bool {
    matches!(
        c,
        StageCall::SetUserSuppress { .. }
            | StageCall::InviteToSpeak { .. }
            | StageCall::MoveUserToAudience { .. }
            | StageCall::End { .. }
    )
}

fn moderation_action(req: &ActionRequest) -> Option<(Method, String)> {
    match req {
        ActionRequest::Admin(c) | ActionRequest::AdminMfa(c, _, _) if moderation_call(c) => {
            let r = phoenix_api::rest::guild_manage::build(c);
            Some((r.method, r.path))
        }
        ActionRequest::SetRole {
            guild,
            user,
            role,
            add,
        } => Some((
            if *add { Method::PUT } else { Method::DELETE },
            format!("/guilds/{}/members/{}/roles/{}", guild.0, user.0, role.0),
        )),
        ActionRequest::SetMemberRoles { guild, user, .. } => Some((
            Method::PATCH,
            format!("/guilds/{}/members/{}", guild.0, user.0),
        )),
        ActionRequest::Stage(c) if stage_moderation(c) => {
            let r = phoenix_api::rest::stage::build(c);
            Some((r.method, r.path))
        }
        _ => None,
    }
}

fn moderation_parity(req: &ParityRequest) -> Option<(Method, String)> {
    let ParityRequest::Moderate {
        guild,
        user,
        action,
        ..
    } = req
    else {
        return None;
    };
    let (g, u) = (guild.0, user.0);
    Some(match action {
        ModAction::Timeout(_) => (Method::PATCH, format!("/guilds/{g}/members/{u}")),
        ModAction::Kick => (Method::DELETE, format!("/guilds/{g}/members/{u}")),
        ModAction::Ban(_) => (Method::PUT, format!("/guilds/{g}/bans/{u}")),
        ModAction::Unban => (Method::DELETE, format!("/guilds/{g}/bans/{u}")),
    })
}

pub fn refuse_action(allowed: bool, req: &ActionRequest) -> Option<phoenix_api::Error> {
    if allowed {
        return None;
    }
    moderation_action(req).map(|(m, p)| blocked(&m, p))
}

pub fn refuse_parity(allowed: bool, req: &ParityRequest) -> Option<phoenix_api::Error> {
    if allowed {
        return None;
    }
    moderation_parity(req).map(|(m, p)| blocked(&m, p))
}

fn action_method(req: &ActionRequest) -> Option<Method> {
    match req {
        ActionRequest::Admin(c) | ActionRequest::AdminMfa(c, _, _) => {
            Some(phoenix_api::rest::guild_manage::build(c).method)
        }
        ActionRequest::Reminders
        | ActionRequest::ReportMenu(_)
        | ActionRequest::Reactors { .. }
        | ActionRequest::EmojiSource(_) => Some(Method::GET),
        _ => None,
    }
}

pub fn read_only_action(req: &ActionRequest) -> bool {
    matches!(
        req,
        ActionRequest::Admin(phoenix_api::rest::guild_manage::AdminCall::MemberSafetySearch { .. })
    ) || action_method(req).is_some_and(|m| read_only(&m))
}

pub fn read_only_write(w: &GuardedWrite) -> bool {
    read_only(&w.method)
}

pub fn read_only_parity(req: &ParityRequest) -> bool {
    matches!(
        req,
        ParityRequest::ForumPosts { .. }
            | ParityRequest::ContentInventory
            | ParityRequest::ScheduledEvents { .. }
            | ParityRequest::Onboarding { .. }
            | ParityRequest::ServerGuide { .. }
            | ParityRequest::FetchThread { .. }
            | ParityRequest::ArchivedThreads { .. }
            | ParityRequest::Mentions { .. }
            | ParityRequest::SavedMessages
            | ParityRequest::ScheduledMessages
            | ParityRequest::RefreshAttachmentUrl(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::models::Snowflake;
    use phoenix_model::Id;

    const G: Snowflake = Snowflake(1);
    const U: Snowflake = Snowflake(2);

    fn moderate(action: ModAction) -> ParityRequest {
        ParityRequest::Moderate {
            guild: Id(1),
            user: Id(2),
            action,
            reason: None,
        }
    }

    #[test]
    fn reactor_lists_are_reads() {
        let emoji = phoenix_model::Reaction {
            emoji: "👍".into(),
            ..Default::default()
        };
        for burst in [false, true] {
            assert!(read_only_action(&ActionRequest::Reactors {
                channel: Id(1),
                msg: Id(2),
                emoji: emoji.clone(),
                burst
            }));
        }
    }

    #[test]
    fn server_deletion_is_protected_with_or_without_the_two_factor_code() {
        let call = || AdminCall::Server(ServerCall::DeleteGuild { guild: G });
        for req in [
            ActionRequest::Admin(call()),
            ActionRequest::AdminMfa(
                call(),
                phoenix_api::rest::guild_manage::AdminMfaMethod::Authenticator,
                crate::types::secret::Secret::new("123456"),
            ),
        ] {
            assert!(!read_only_action(&req));
            assert!(refuse_action(false, &req).is_some());
            assert!(refuse_action(true, &req).is_none());
        }
    }

    #[test]
    fn mod_view_reads_pass() {
        for c in [
            AdminCall::Member { guild: G, user: U },
            AdminCall::AuditLogTarget {
                guild: G,
                target: U,
                limit: 50,
            },
            AdminCall::Roles { guild: G },
        ] {
            assert!(read_only_action(&ActionRequest::Admin(c)));
        }
    }

    #[test]
    fn mod_view_writes_are_refused() {
        for c in [
            AdminCall::Kick { guild: G, user: U },
            AdminCall::Ban {
                guild: G,
                user: U,
                delete_message_seconds: 0,
            },
            AdminCall::MemberSupplemental {
                guild: G,
                users: vec![U],
            },
            AdminCall::AddRoleMember {
                guild: G,
                role: Snowflake(3),
                user: U,
            },
            AdminCall::FollowChannel {
                channel: Snowflake(4),
                webhook_channel: Snowflake(5),
            },
        ] {
            assert!(!read_only_action(&ActionRequest::Admin(c)));
        }
        assert!(!read_only_action(&ActionRequest::SetMemberRoles {
            guild: Id(1),
            user: Id(2),
            roles: vec![]
        }));
        assert!(!read_only_action(&ActionRequest::SetRole {
            guild: Id(1),
            user: Id(2),
            role: Id(3),
            add: true
        }));
        for action in [
            ModAction::Kick,
            ModAction::Ban(0),
            ModAction::Timeout(60),
            ModAction::Timeout(0),
            ModAction::Unban,
        ] {
            assert!(!read_only_parity(&ParityRequest::Moderate {
                guild: Id(1),
                user: Id(2),
                action,
                reason: None
            }));
        }
        assert!(read_only_parity(&ParityRequest::SavedMessages));
    }

    #[test]
    fn guarded_writes_share_the_same_policy() {
        for w in [
            GuardedWrite::change_password("a", "b"),
            GuardedWrite::wishlist_add_sku("1"),
            GuardedWrite::crosspost(3, 4),
            GuardedWrite::put_onboarding(5, serde_json::json!({})),
            GuardedWrite::put_home_settings(5, serde_json::json!({})),
            GuardedWrite::change_call_region(5, "rotterdam"),
            GuardedWrite::automod_alert_action(5, 6, 7, 3),
            GuardedWrite::automod_clear_mention_raid(5),
        ] {
            assert!(!read_only_write(&w));
            assert!(w.refusal().is_write_blocked());
        }
        let kick = phoenix_api::rest::guild_manage::build(&AdminCall::Kick { guild: G, user: U });
        assert!(!read_only(&kick.method));
        assert!(blocked(&kick.method, "/guilds/1/members/2").is_write_blocked());
    }

    #[test]
    fn stage_moderator_calls_are_moderation() {
        use phoenix_api::rest::stage::StageCall as S;
        let ch = Snowflake(9);
        for c in [
            S::SetUserSuppress {
                guild: G,
                channel: ch,
                user: U,
                suppress: false,
            },
            S::MoveUserToAudience {
                guild: G,
                channel: ch,
                user: U,
            },
            S::End { channel: ch },
        ] {
            assert!(refuse_action(false, &ActionRequest::Stage(c.clone())).is_some());
            assert!(refuse_action(true, &ActionRequest::Stage(c)).is_none());
        }
        assert!(
            refuse_action(
                false,
                &ActionRequest::Stage(S::RequestToSpeak {
                    guild: G,
                    channel: ch,
                    at: None
                })
            )
            .is_none()
        );
    }

    #[test]
    fn other_admin_calls_are_not_moderation() {
        for c in [
            AdminCall::JoinThread {
                thread: Snowflake(4),
                location: "x".into(),
            },
            AdminCall::Member { guild: G, user: U },
            AdminCall::ScheduledMessages,
        ] {
            assert!(refuse_action(false, &ActionRequest::Admin(c)).is_none());
        }
        assert!(refuse_parity(false, &ParityRequest::SavedMessages).is_none());
        assert!(refuse_parity(true, &moderate(ModAction::Kick)).is_none());
    }
}
