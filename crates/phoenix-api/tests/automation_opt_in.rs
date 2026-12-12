use phoenix_api::rest::agent_scope::{GENERAL, SANDBOX, allows, scoped};
use phoenix_api::rest::guard::{
    agent_session, automation_driving, automation_session, env_agent_session,
    mark_automation_action, set_automation_opt_in, set_writes_enabled, writes_enabled,
};
use reqwest::Method;

const BASE: &str = "https://chat.example.org/api/v9";

#[test]
fn the_opt_in_only_guards_actions_driven_by_the_mcp_server() {
    if env_agent_session() {
        return;
    }
    set_automation_opt_in(true);
    assert!(set_writes_enabled(true));

    assert!(!automation_driving());
    assert!(!agent_session());
    assert!(!scoped(agent_session(), BASE));
    assert!(writes_enabled());

    mark_automation_action();
    assert!(automation_driving());
    assert!(automation_session());
    assert!(agent_session());
    assert!(scoped(agent_session(), BASE));
    assert!(!writes_enabled());
    assert!(allows(
        &Method::POST,
        &format!("/channels/{SANDBOX}/messages"),
        None
    ));
    assert!(!allows(
        &Method::POST,
        &format!("/channels/{GENERAL}/messages"),
        None
    ));
    assert!(!allows(&Method::POST, "/channels/1/messages", None));
    assert!(!allows(&Method::DELETE, "/guilds/1/members/2", None));

    set_automation_opt_in(false);
    assert!(!automation_driving());
    assert!(!agent_session());
    assert!(writes_enabled());

    mark_automation_action();
    assert!(!automation_driving());
    assert!(!agent_session());
}
