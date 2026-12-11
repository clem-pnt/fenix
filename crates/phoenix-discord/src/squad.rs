use phoenix_backend::types::subscriptions::OWNER;
use phoenix_backend::types::subscriptions::{Member, Squad};
use serde_json::Value;

pub fn parse_members(v: &Value, me: u64) -> Squad {
    let mut members: Vec<Member> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let u: phoenix_api::models::User =
                serde_json::from_value(m.get("user")?.clone()).ok()?;
            let owner = m.get("member_type").and_then(Value::as_u64) == Some(OWNER);
            let me = u.id.0 == me;
            Some(Member {
                user: crate::convert::user(&u),
                owner,
                me,
            })
        })
        .collect();
    members.sort_by_key(|m| !m.owner);
    Squad { members }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn members_owner_first() {
        let u = |id: &str, n: &str| json!({"id": id, "username": n, "discriminator": "0", "avatar": null, "global_name": n});
        let v = json!([
            {"user": u("10", "a"), "member_type": 2},
            {"user": u("11", "b"), "member_type": 1},
            {"user": u("12", "me"), "member_type": 2}
        ]);
        let s = super::parse_members(&v, 12);
        assert_eq!(s.members.len(), 3);
        assert!(s.members[0].owner);
        assert_eq!(s.owner().map(|m| m.user.id.0), Some(11));
        assert!(s.members[2].me);
        assert!(!s.me_owner());
    }
}
