use phoenix_api::{
    models::Snowflake,
    rest::guild_manage::{ThreadEdit, ThreadMemberPatch},
};
use phoenix_model::Id;

pub const PINNED: u64 = 1 << 1;

pub fn sf(id: Id) -> Snowflake {
    Snowflake(id.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    ContextMenu,
    Toolbar,
    Sidebar,
    ForumToolbar,
}

impl Place {
    pub fn location(self) -> &'static str {
        match self {
            Place::ContextMenu => "Context Menu",
            Place::Toolbar => "Toolbar Overflow",
            Place::Sidebar => "Sidebar Overflow",
            Place::ForumToolbar => "Forum Toolbar",
        }
    }
}

pub fn archive_edit(lock: bool) -> ThreadEdit {
    ThreadEdit {
        archived: Some(true),
        locked: lock.then_some(true),
        ..Default::default()
    }
}

pub fn unarchive_edit(unlock: bool) -> ThreadEdit {
    ThreadEdit {
        archived: Some(false),
        locked: unlock.then_some(false),
        ..Default::default()
    }
}

pub fn lock_steps(archived: bool, lock: bool) -> Vec<ThreadEdit> {
    let mut v = Vec::new();
    if archived {
        v.push(unarchive_edit(!lock));
    }
    v.push(ThreadEdit {
        locked: Some(lock),
        archived: Some(archived),
        ..Default::default()
    });
    v
}

pub fn pin_edit(flags: u64, archived: bool, pin: bool) -> ThreadEdit {
    let flags = if pin { flags | PINNED } else { flags & !PINNED };
    ThreadEdit {
        flags: Some(flags),
        archived: (pin && archived).then_some(false),
        ..Default::default()
    }
}

pub fn mute_patch(window: i64, now: chrono::DateTime<chrono::Utc>) -> ThreadMemberPatch {
    let end_time = (window > 0).then(|| {
        (now + chrono::Duration::seconds(window))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    });
    ThreadMemberPatch::MuteFor { window, end_time }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::rest::guild_manage::AdminCall;
    use phoenix_api::rest::guild_manage::{build, thread_body};
    use phoenix_model::ThreadInfo;
    use serde_json::json;

    #[test]
    fn archive_bodies_follow_the_client() {
        assert_eq!(thread_body(&archive_edit(false)), json!({"archived": true}));
        assert_eq!(
            thread_body(&archive_edit(true)),
            json!({"archived": true, "locked": true})
        );
        assert_eq!(
            thread_body(&unarchive_edit(false)),
            json!({"archived": false})
        );
        assert_eq!(
            thread_body(&unarchive_edit(true)),
            json!({"archived": false, "locked": false})
        );
    }

    #[test]
    fn lock_unarchives_first() {
        let open: Vec<_> = lock_steps(false, false).iter().map(thread_body).collect();
        assert_eq!(open, vec![json!({"locked": false, "archived": false})]);
        let locked: Vec<_> = lock_steps(false, true).iter().map(thread_body).collect();
        assert_eq!(locked, vec![json!({"locked": true, "archived": false})]);
        let closed: Vec<_> = lock_steps(true, true).iter().map(thread_body).collect();
        assert_eq!(
            closed,
            vec![
                json!({"archived": false}),
                json!({"locked": true, "archived": true})
            ]
        );
        let closed: Vec<_> = lock_steps(true, false).iter().map(thread_body).collect();
        assert_eq!(
            closed,
            vec![
                json!({"archived": false, "locked": false}),
                json!({"locked": false, "archived": true})
            ]
        );
    }

    #[test]
    fn forum_post_writes() {
        assert_eq!(thread_body(&pin_edit(0, false, true)), json!({"flags": 2}));
        assert_eq!(
            thread_body(&pin_edit(2 | 16, true, true)),
            json!({"flags": 18, "archived": false})
        );
        assert_eq!(
            thread_body(&pin_edit(18, true, false)),
            json!({"flags": 16})
        );
        let r = build(&AdminCall::JoinThread {
            thread: sf(Id(5)),
            location: Place::ForumToolbar.location().into(),
        });
        assert_eq!(
            r.path,
            "/channels/5/thread-members/@me?location=Forum%20Toolbar"
        );
        let r = build(&AdminCall::EditThread {
            thread: sf(Id(5)),
            edit: ThreadEdit {
                applied_tags: Some(vec![sf(Id(8)), sf(Id(9))]),
                ..Default::default()
            },
        });
        assert_eq!(r.body.unwrap(), json!({"applied_tags": ["8", "9"]}));
    }

    #[test]
    fn timed_mute_matches_the_client_body() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-25T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let r = build(&AdminCall::ThreadMemberSettings {
            thread: sf(Id(5)),
            patch: mute_patch(900, now),
        });
        assert_eq!(
            r.body.unwrap(),
            json!({"muted": true, "mute_config": {"selected_time_window": 900, "end_time": "2026-11-25T12:15:00.000Z"}})
        );
        let r = build(&AdminCall::ThreadMemberSettings {
            thread: sf(Id(5)),
            patch: mute_patch(-1, now),
        });
        assert_eq!(
            r.body.unwrap(),
            json!({"muted": true, "mute_config": {"selected_time_window": -1, "end_time": null}})
        );
    }

    #[test]
    fn locations() {
        assert_eq!(Place::ContextMenu.location(), "Context Menu");
        assert_eq!(Place::Toolbar.location(), "Toolbar Overflow");
        assert_eq!(Place::Sidebar.location(), "Sidebar Overflow");
    }

    #[test]
    fn notify_level_reads_the_member_flags() {
        let mut i = ThreadInfo {
            member_flags: 1 | 2,
            ..Default::default()
        };
        assert_eq!(i.notify_level(), 2);
        i.member_flags = 1 | 4;
        assert_eq!(i.notify_level(), 4);
        i.member_flags = 8;
        assert_eq!(i.notify_level(), 8);
        i.member_flags = 0;
        assert_eq!(i.notify_level(), 2);
    }
}
