use phoenix_model::User;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Member {
    pub user: User,
    pub owner: bool,
    pub me: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Squad {
    pub members: Vec<Member>,
}

impl Squad {
    pub fn owner(&self) -> Option<&Member> {
        self.members.iter().find(|m| m.owner)
    }
    pub fn me_owner(&self) -> bool {
        self.members.iter().any(|m| m.me && m.owner)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credit {
    pub plan: &'static str,
    pub tier: u8,
    pub months: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Subs {
    pub squad: Option<Squad>,
    pub credits: Vec<Credit>,
    pub personal: Option<Vec<Subscription>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub plan: &'static str,
    pub tier: u8,
    pub period_end: Option<chrono::DateTime<chrono::FixedOffset>>,
    pub canceled: bool,
}

pub const NITRO_APP: &str = "521842831262875670";

pub fn parse_credits(v: &Value) -> Vec<Credit> {
    let mut out: Vec<Credit> = Vec::new();
    for e in v.as_array().into_iter().flatten() {
        if e.get("consumed").and_then(Value::as_bool) == Some(true)
            || e.get("deleted").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let Some((key, tier, months)) = e
            .get("subscription_plan")
            .and_then(|p| p.get("id"))
            .and_then(Value::as_str)
            .and_then(plan)
        else {
            continue;
        };
        match out.iter_mut().find(|c| c.plan == key) {
            Some(c) => c.months += months,
            None => out.push(Credit {
                plan: key,
                tier,
                months,
            }),
        }
    }
    out
}

pub fn plan(id: &str) -> Option<(&'static str, u8, u32)> {
    Some(match id {
        "978380692553465866" => ("sp.su.plan_basic_month", 0, 1),
        "1024422698568122368" => ("sp.su.plan_basic_year", 0, 12),
        "511651880837840896" => ("sp.su.plan_nitro_month", 2, 1),
        "511651885459963904" => ("sp.su.plan_nitro_year", 2, 12),
        _ => return None,
    })
}

pub const OWNER: u64 = 1;

pub fn parse_subscriptions(value: &Value) -> Option<Vec<Subscription>> {
    let subscriptions = value
        .as_array()
        .or_else(|| value.get("subscriptions")?.as_array())?;
    Some(
        subscriptions
            .iter()
            .filter_map(|sub| {
                let status = sub.get("status")?.as_u64()?;
                if !matches!(status, 1..=3) {
                    return None;
                }
                let period_end = sub
                    .get("current_period_end")
                    .filter(|_| status != 2)
                    .and_then(Value::as_str)
                    .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok());
                if status == 3 && period_end.is_some_and(|date| date <= chrono::Utc::now()) {
                    return None;
                }
                let entry = sub
                    .get("items")
                    .and_then(Value::as_array)
                    .and_then(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.get("plan_id")?.as_str().and_then(plan))
                            .next()
                    })
                    .or_else(|| sub.get("plan_id")?.as_str().and_then(plan))?;
                Some(Subscription {
                    plan: entry.0,
                    tier: entry.1,
                    period_end,
                    canceled: status == 3,
                })
            })
            .collect(),
    )
}
