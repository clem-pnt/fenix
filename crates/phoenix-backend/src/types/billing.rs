use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub brand: String,
    pub sub: String,
    pub default: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReceiptIcon {
    Nitro,
    NitroBasic,
    #[default]
    Shop,
    Application,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Payment {
    pub id: String,
    pub date: String,
    pub description: String,
    pub amount: String,
    pub orbs: bool,
    pub icon: ReceiptIcon,
    pub gift: bool,
    pub subtotal: Option<String>,
    pub tax: String,
    pub total: String,
    pub refunded: Option<String>,
    pub source: Option<String>,
    pub refund: Option<Refund>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refund {
    pub policy: u64,
    pub eligible: bool,
    pub window: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    pub receipts: Vec<Payment>,
    pub cursor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Billing {
    pub country: Option<String>,
    pub sources: Vec<Source>,
    pub payments: Vec<Payment>,
    pub cursor: Option<String>,
    pub failed: bool,
}

pub const FIRST_PAGE: u32 = 30;

pub fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

pub fn parse_sources(v: &Value) -> Vec<Source> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let ty = p.get("type").and_then(Value::as_u64).unwrap_or(0);
            let (brand, sub) = if ty == 2 {
                ("PayPal".to_owned(), s(p, "email"))
            } else {
                let mut b = s(p, "brand");
                if let Some(f) = b.get(0..1) {
                    b = f.to_uppercase() + &b[1..];
                }
                (b, format!("•••• {}", s(p, "last_4")))
            };
            Source {
                brand,
                sub,
                default: p.get("default").and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .collect()
}

pub fn source_country(v: &Value, fallback: Option<String>) -> Option<String> {
    let arr = v.as_array()?;
    let pick = arr
        .iter()
        .find(|p| p.get("default").and_then(Value::as_bool) == Some(true))
        .or(arr.first());
    pick.and_then(|p| {
        p.get("billing_address")?
            .get("country")?
            .as_str()
            .map(str::to_owned)
    })
    .or(fallback)
}

pub fn mark_default(mut v: Vec<Source>) -> Vec<Source> {
    if v.len() == 1 {
        v[0].default = true;
    }
    v
}

pub fn parse_history(v: &Value) -> History {
    let receipts = v
        .get("receipts")
        .and_then(Value::as_array)
        .or_else(|| v.as_array())
        .into_iter()
        .flatten()
        .map(parse_receipt)
        .collect();
    let cursor = v.get("cursor").and_then(Value::as_str).map(str::to_owned);
    History { receipts, cursor }
}

pub fn history_path(before: Option<&str>, limit: u32) -> String {
    match before {
        Some(c) => format!("/users/@me/billing/history?before={c}&limit={limit}"),
        None => format!("/users/@me/billing/history?limit={limit}"),
    }
}

pub fn money(amount: i64, cur: &str) -> String {
    if cur.len() != 3 {
        return if amount < 0 {
            format!("-{}", group(amount.unsigned_abs()))
        } else {
            group(amount as u64)
        };
    }
    let sign = if amount < 0 { "-" } else { "" };
    let a = amount.unsigned_abs();
    match cur {
        "eur" => format!("{sign}{},{:02}\u{a0}€", a / 100, a % 100),
        "gbp" => format!("{sign}£{}.{:02}", a / 100, a % 100),
        _ => format!("{sign}${}.{:02}", a / 100, a % 100),
    }
}

pub fn int(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

pub fn source_label(p: &Value) -> Option<String> {
    let src = p.get("payment_source")?;
    if src.get("type").and_then(Value::as_u64) == Some(2) {
        return Some("PayPal".to_owned());
    }
    let mut b = s(src, "brand");
    if let Some(f) = b.get(0..1) {
        b = f.to_uppercase() + &b[1..];
    }
    Some(b)
}

pub fn parse_receipt(p: &Value) -> Payment {
    let date = chrono::DateTime::parse_from_rfc3339(&s(p, "created_at"))
        .map(|d| d.format("%m/%d/%Y").to_string())
        .unwrap_or_default();
    let cur = s(p, "currency").to_lowercase();
    let orbs = cur.len() != 3;
    let net = p
        .get("net")
        .map(|_| int(p, "net"))
        .unwrap_or_else(|| int(p, "amount") - int(p, "amount_refunded"));
    let total = p
        .get("total")
        .map(|_| int(p, "total"))
        .unwrap_or_else(|| int(p, "amount"));
    let refunded = int(p, "amount_refunded");
    let icon = match p.get("icon").and_then(Value::as_u64) {
        Some(1) => ReceiptIcon::Nitro,
        Some(2) => ReceiptIcon::NitroBasic,
        Some(4 | 5) => ReceiptIcon::Application,
        _ => ReceiptIcon::Shop,
    };
    let description = if p
        .get("guild_product")
        .and_then(|g| g.get("delisted"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        phoenix_i18n::t!("sp.bl.delisted").to_string()
    } else {
        let d = s(p, "description");
        if d.is_empty() {
            p.get("sku")
                .and_then(|k| k.get("name"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        } else {
            d
        }
    };
    let id = s(p, "id");
    let source = p
        .get("payments")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().find(|x| s(x, "id") == id).or(l.first()))
        .and_then(source_label);
    let gift = p.get("is_gift").and_then(Value::as_bool) == Some(true)
        || p.get("subscription")
            .and_then(|x| x.get("type"))
            .and_then(Value::as_u64)
            == Some(2);
    Payment {
        date,
        description,
        amount: money(net, &cur),
        orbs,
        icon,
        gift,
        subtotal: p
            .get("subtotal")
            .and_then(Value::as_i64)
            .map(|v| money(v, &cur)),
        tax: money(int(p, "tax"), &cur),
        total: money(total, &cur),
        refunded: (refunded > 0).then(|| money(-refunded, &cur)),
        source,
        refund: parse_refund(p),
        id,
    }
}

pub fn group(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

pub fn parse_refund(v: &Value) -> Option<Refund> {
    let r = v.get("refund").filter(|r| r.is_object())?;
    let window = r.get("window").filter(|w| w.is_object()).map(|w| {
        (
            w.get("days").and_then(Value::as_u64).unwrap_or(0),
            w.get("days_since_purchase")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        )
    });
    Some(Refund {
        policy: r.get("policy").and_then(Value::as_u64).unwrap_or(0),
        eligible: r.get("eligible").and_then(Value::as_bool) == Some(true),
        window,
    })
}
