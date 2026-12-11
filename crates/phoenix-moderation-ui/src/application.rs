use std::collections::HashMap;

use serde_json::{Value, json};

pub const TEXT_MAX: usize = 150;
pub const PARAGRAPH_MAX: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Terms,
    Text,
    Paragraph,
    Choice,
}

impl Kind {
    pub fn of(f: &Value) -> Option<Self> {
        match f.get("field_type").and_then(Value::as_str)? {
            "TERMS" => Some(Self::Terms),
            "TEXT_INPUT" => Some(Self::Text),
            "PARAGRAPH" => Some(Self::Paragraph),
            "MULTIPLE_CHOICE" => Some(Self::Choice),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Text(String),
    Choice(usize),
    Agree(bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub version: String,
    pub description: String,
    pub fields: Vec<Value>,
}

pub fn parse_form(v: &Value) -> Form {
    Form {
        version: v
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        description: v
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        fields: v
            .get("form_fields")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|f| Kind::of(f).is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub fn has_manual_fields(fields: &[Value]) -> bool {
    fields.iter().any(|f| Kind::of(f) != Some(Kind::Terms))
}

pub fn field_valid(f: &Value, a: Option<&Answer>) -> bool {
    let required = f.get("required").and_then(Value::as_bool).unwrap_or(false)
        || Kind::of(f) == Some(Kind::Terms);
    if !required {
        return true;
    }
    match (Kind::of(f), a) {
        (Some(Kind::Terms), Some(Answer::Agree(on))) => *on,
        (Some(Kind::Text | Kind::Paragraph), Some(Answer::Text(t))) => !t.trim().is_empty(),
        (Some(Kind::Choice), Some(Answer::Choice(i))) => f
            .get("choices")
            .and_then(Value::as_array)
            .is_some_and(|c| *i < c.len()),
        _ => false,
    }
}

pub fn invalid(fields: &[Value], answers: &HashMap<usize, Answer>) -> (bool, bool) {
    let mut any = false;
    let mut terms = false;
    for (i, f) in fields.iter().enumerate() {
        if !field_valid(f, answers.get(&i)) {
            any = true;
            terms |= Kind::of(f) == Some(Kind::Terms);
        }
    }
    (any, terms)
}

pub fn submit_body(form: &Form, answers: &HashMap<usize, Answer>) -> Value {
    let fields: Vec<Value> = form
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut f = f.clone();
            let response = match answers.get(&i) {
                Some(Answer::Text(t)) => json!(t),
                Some(Answer::Choice(k)) => json!(k),
                Some(Answer::Agree(on)) => json!(on),
                None => Value::Null,
            };
            if let Some(o) = f.as_object_mut() {
                o.insert("response".into(), response);
            }
            f
        })
        .collect();
    json!({ "version": form.version, "form_fields": fields })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn form() -> Form {
        parse_form(&json!({
            "version": "2026-11-30T10:00:00+00:00",
            "description": "Tell us about you",
            "form_fields": [
                {"field_type": "TERMS", "label": "Read and agree to the server rules", "values": ["Be kind"], "required": true},
                {"field_type": "TEXT_INPUT", "label": "Where did you find us?", "required": true},
                {"field_type": "PARAGRAPH", "label": "Why do you want to join?", "required": false},
                {"field_type": "MULTIPLE_CHOICE", "label": "Pick one", "choices": ["A", "B"], "required": true},
                {"field_type": "VERIFICATION", "label": "ignored"}
            ]
        }))
    }

    #[test]
    fn parses_the_form_and_validates_like_the_client() {
        let f = form();
        assert_eq!(f.fields.len(), 4);
        assert!(has_manual_fields(&f.fields));
        assert!(!has_manual_fields(&f.fields[..1]));
        let mut a = HashMap::new();
        assert_eq!(invalid(&f.fields, &a), (true, true));
        a.insert(0, Answer::Agree(true));
        assert_eq!(invalid(&f.fields, &a), (true, false));
        a.insert(1, Answer::Text("   ".into()));
        a.insert(3, Answer::Choice(1));
        assert_eq!(invalid(&f.fields, &a), (true, false));
        a.insert(1, Answer::Text("A friend".into()));
        assert_eq!(invalid(&f.fields, &a), (false, false));
        a.insert(3, Answer::Choice(5));
        assert!(invalid(&f.fields, &a).0);
    }

    #[test]
    fn submit_body_carries_every_response() {
        let f = form();
        let a: HashMap<usize, Answer> = [
            (0, Answer::Agree(true)),
            (1, Answer::Text("A friend".into())),
            (3, Answer::Choice(1)),
        ]
        .into_iter()
        .collect();
        let b = submit_body(&f, &a);
        assert_eq!(b["version"], json!("2026-11-30T10:00:00+00:00"));
        assert_eq!(b["form_fields"][0]["response"], json!(true));
        assert_eq!(b["form_fields"][1]["response"], json!("A friend"));
        assert_eq!(b["form_fields"][2]["response"], Value::Null);
        assert_eq!(b["form_fields"][3]["response"], json!(1));
        assert_eq!(b["form_fields"][3]["choices"], json!(["A", "B"]));
    }
}
