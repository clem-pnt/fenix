use std::cell::RefCell;
use std::time::{Duration, Instant};

use phoenix_model::{Attachment, Id, Message, SendState};

pub const MAX: usize = 3;
pub const LINGER: Duration = Duration::from_secs(10);
const STAGE_TYPES: [u8; 5] = [27, 28, 29, 30, 31];

#[derive(Default)]
struct Toasts {
    channel: Option<Id>,
    ids: Vec<Id>,
    msgs: Vec<Message>,
    born: Vec<(Id, Instant)>,
    leaving: Vec<(Message, Instant)>,
    fading: Option<(Vec<Message>, Instant)>,
    hide_at: Option<Instant>,
    frozen: bool,
}

thread_local! {
    static TOASTS: RefCell<Toasts> = RefCell::new(Toasts::default());
}

pub const SPRING_DONE: Duration = Duration::from_millis(600);

pub fn spring(t: Duration) -> f32 {
    let w = 170f32.sqrt();
    let x = t.as_secs_f32() * w;
    if t >= SPRING_DONE {
        1.
    } else {
        (1. - (1. + x) * (-x).exp()).clamp(0., 1.)
    }
}

pub fn accepts(m: &Message, voice: Option<Id>) -> bool {
    voice == Some(m.channel)
        && !STAGE_TYPES.contains(&m.type_id)
        && m.send_state != SendState::Sending
}

pub fn push(channel: Id, id: Id, now: Instant) {
    TOASTS.with_borrow_mut(|t| {
        if t.channel != Some(channel) {
            *t = Toasts {
                channel: Some(channel),
                ..Default::default()
            };
        }
        t.fading = None;
        t.ids.push(id);
        t.born.push((id, now));
        let extra = t.ids.len().saturating_sub(MAX);
        let gone: Vec<Id> = t.ids.drain(..extra).collect();
        for g in gone {
            if let Some(m) = t.msgs.iter().find(|m| m.id == g) {
                t.leaving.push((m.clone(), now));
            }
        }
        let keep = t.ids.clone();
        t.msgs.retain(|m| keep.contains(&m.id));
        t.born.retain(|(i, _)| keep.contains(i));
        t.hide_at = Some(now + LINGER);
    });
}

pub fn shown(channel: Id, now: Instant) -> Vec<Id> {
    TOASTS.with_borrow_mut(|t| {
        if t.channel != Some(channel) {
            return Vec::new();
        }
        if !t.frozen && t.hide_at.is_some_and(|h| now >= h) {
            let msgs = std::mem::take(&mut t.msgs);
            if !msgs.is_empty() {
                t.fading = Some((msgs, now));
            }
            t.ids.clear();
            t.born.clear();
            t.hide_at = None;
        }
        t.leaving
            .retain(|(_, at)| now.duration_since(*at) < SPRING_DONE);
        if t.fading
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at) >= SPRING_DONE)
        {
            t.fading = None;
        }
        t.ids.clone()
    })
}

pub fn set_frozen(on: bool) {
    TOASTS.with_borrow_mut(|t| t.frozen = on);
}

pub fn stickers(m: &Message) -> Vec<&Attachment> {
    m.attachments
        .iter()
        .filter(|a| {
            matches!(a.kind, phoenix_model::AttachmentKind::Sticker(_)) && !a.url.is_empty()
        })
        .collect()
}

pub fn est_height(m: &Message) -> f32 {
    if m.content.is_empty() && !stickers(m).is_empty() {
        136.
    } else {
        32.
    }
}

pub fn add_message(m: Message) {
    TOASTS.with_borrow_mut(|t| t.msgs.push(m));
}

pub struct Snapshot {
    pub msgs: Vec<Message>,
    pub born: Vec<(Id, Instant)>,
    pub leaving: Vec<(Message, Instant)>,
    pub fading: Option<(Vec<Message>, Instant)>,
}

pub fn snapshot() -> Snapshot {
    TOASTS.with_borrow(|t| Snapshot {
        msgs: t.msgs.clone(),
        born: t.born.clone(),
        leaving: t.leaving.clone(),
        fading: t.fading.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_three_and_hides_after_ten_seconds() {
        let (ch, t0) = (Id(1), Instant::now());
        for i in 0..5 {
            push(ch, Id(10 + i), t0);
        }
        assert_eq!(shown(ch, t0), vec![Id(12), Id(13), Id(14)]);
        push(ch, Id(20), t0 + Duration::from_secs(9));
        assert_eq!(shown(ch, t0 + Duration::from_secs(18)).len(), 3);
        assert!(shown(ch, t0 + Duration::from_secs(19)).is_empty());
        assert!(shown(Id(2), t0).is_empty());
    }

    #[test]
    fn previews_enter_and_leave_with_the_default_spring() {
        assert_eq!(spring(Duration::ZERO), 0.);
        assert!(
            spring(Duration::from_millis(100)) > 0.3 && spring(Duration::from_millis(100)) < 0.5
        );
        assert!(spring(Duration::from_millis(400)) > 0.95);
        assert_eq!(spring(SPRING_DONE), 1.);
        let (ch, t0) = (Id(40), Instant::now());
        for i in 0..3 {
            push(ch, Id(50 + i), t0);
            TOASTS.with_borrow_mut(|t| {
                t.msgs.push(Message {
                    id: Id(50 + i),
                    channel: ch,
                    ..Default::default()
                })
            });
        }
        push(ch, Id(60), t0);
        assert_eq!(
            TOASTS.with_borrow(|t| t.leaving.iter().map(|(m, _)| m.id).collect::<Vec<_>>()),
            vec![Id(50)]
        );
        assert_eq!(
            shown(ch, t0 + Duration::from_millis(700)),
            vec![Id(51), Id(52), Id(60)]
        );
        assert!(TOASTS.with_borrow(|t| t.leaving.is_empty()));
        assert!(shown(ch, t0 + LINGER).is_empty());
        assert!(TOASTS.with_borrow(|t| t.fading.as_ref().is_some_and(|(m, _)| m.len() == 2)));
        let _ = shown(ch, t0 + LINGER + SPRING_DONE);
        assert!(TOASTS.with_borrow(|t| t.fading.is_none()));
    }
}
