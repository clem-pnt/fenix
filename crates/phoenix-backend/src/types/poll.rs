use phoenix_api::rest::forum::Poll;
use serde_json::Value;

fn snowflake(v: &Value) -> Option<u64> {
    match v {
        Value::String(s) => s.parse().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Emoji {
    pub name: String,
    pub id: Option<u64>,
    pub animated: bool,
}

impl Emoji {
    pub fn from_value(v: Option<&Value>) -> Option<Self> {
        let v = v?;
        let name = v
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let id = v.get("id").and_then(snowflake);
        (id.is_some() || !name.is_empty()).then_some(Self {
            name,
            id,
            animated: v.get("animated").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    pub fn token(&self) -> String {
        match self.id {
            Some(id) => format!(
                "<{}:{}:{}>",
                if self.animated { "a" } else { "" },
                self.name,
                id
            ),
            None => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PollAnswer {
    pub id: u32,
    pub text: String,
    pub emoji: Option<Emoji>,
    pub count: u32,
    pub me: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PollView {
    pub question: String,
    pub answers: Vec<PollAnswer>,
    pub multi: bool,
    pub expiry: Option<i64>,
    pub finalized: bool,
}

impl PollView {
    pub fn from_value(v: &Value) -> Option<Self> {
        let p = Poll::from_value(v)?;
        Some(Self {
            question: p.question.text.clone().unwrap_or_default(),
            answers: p
                .answers
                .iter()
                .map(|a| {
                    let (count, me) = p.count(a.answer_id);
                    PollAnswer {
                        id: a.answer_id,
                        text: a.poll_media.text.clone().unwrap_or_default(),
                        emoji: Emoji::from_value(a.poll_media.emoji.as_ref()),
                        count,
                        me,
                    }
                })
                .collect(),
            multi: p.allow_multiselect,
            expiry: p
                .expiry
                .as_deref()
                .and_then(|e| chrono::DateTime::parse_from_rfc3339(e).ok())
                .map(|d| d.timestamp()),
            finalized: p.results.as_ref().is_some_and(|r| r.is_finalized),
        })
    }

    pub fn total(&self) -> u32 {
        self.answers.iter().map(|a| a.count).sum()
    }

    pub fn voted(&self) -> bool {
        self.answers.iter().any(|a| a.me)
    }

    pub fn ended(&self, now: i64) -> bool {
        self.finalized || self.expiry.is_some_and(|e| e <= now)
    }

    pub fn apply_vote(&mut self, answer: u32, add: bool, mine: bool) {
        if let Some(a) = self.answers.iter_mut().find(|a| a.id == answer) {
            a.count = if add {
                a.count + 1
            } else {
                a.count.saturating_sub(1)
            };
            if mine {
                a.me = add;
            }
        }
    }

    pub fn apply_gateway_vote(&mut self, answer: u32, add: bool, mine: bool) {
        if mine && self.answers.iter().any(|a| a.id == answer && a.me == add) {
            return;
        }
        self.apply_vote(answer, add, mine);
    }
}

pub fn apply_own_vote(p: &mut PollView, answers: &[u32]) {
    let old: Vec<u32> = p.answers.iter().filter(|a| a.me).map(|a| a.id).collect();
    for id in old {
        p.apply_vote(id, false, true);
    }
    for id in answers {
        p.apply_vote(*id, true, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_vote_replaces_previous() {
        let a = |id, count, me| PollAnswer {
            id,
            text: String::new(),
            emoji: None,
            count,
            me,
        };
        let mut p = PollView {
            question: "q".into(),
            answers: vec![a(1, 2, true), a(2, 0, false)],
            multi: false,
            expiry: None,
            finalized: false,
        };
        apply_own_vote(&mut p, &[2]);
        assert_eq!((p.answers[0].count, p.answers[0].me), (1, false));
        assert_eq!((p.answers[1].count, p.answers[1].me), (1, true));
        apply_own_vote(&mut p, &[]);
        assert_eq!(p.total(), 1);
        assert!(!p.voted());
    }
}
