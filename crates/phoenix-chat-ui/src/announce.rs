use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::Arc,
};

use phoenix_model::Id;

use crate::state::PendingFile;

pub const TITLE_MAX: usize = 140;
pub const THREAD_NAME_MAX: usize = 100;
pub const HEADER_H: f32 = 122.;
pub const HEADER_PAD: f32 = 16.;
pub const HERO: f32 = 78.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Exp {
    Unknown,
    Fetching,
    Off,
    On,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendOptions {
    pub create_thread: bool,
    pub thread_name: String,
    pub publish: bool,
}

thread_local! {
    static EXP: Cell<Exp> = const { Cell::new(Exp::Unknown) };
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
    static TITLES: RefCell<HashMap<Id, String>> = RefCell::new(HashMap::new());
    static HERO_FILE: RefCell<HashMap<Id, usize>> = RefCell::new(HashMap::new());
    static NEXT: RefCell<Option<SendOptions>> = const { RefCell::new(None) };
    static PENDING: RefCell<HashMap<u64, SendOptions>> = RefCell::new(HashMap::new());
}

pub fn force(on: bool) {
    FORCED.with(|f| f.set(Some(on)));
}

pub fn set_assignments(list: &[(u32, i64)]) {
    let on = phoenix_backend::experiments::bucket(
        list,
        phoenix_backend::experiments::ANNOUNCEMENT_COMPOSER,
    ) == 1;
    EXP.with(|e| e.set(if on { Exp::On } else { Exp::Off }));
}

pub fn enabled() -> bool {
    FORCED
        .with(Cell::get)
        .unwrap_or_else(|| EXP.with(Cell::get) == Exp::On)
}

pub fn begin_fetch() -> bool {
    if FORCED.with(Cell::get).is_some() || EXP.with(Cell::get) != Exp::Unknown {
        return false;
    }
    EXP.with(|e| e.set(Exp::Fetching));
    true
}

pub fn fetch_failed() {
    EXP.with(|e| e.set(Exp::Off));
}

pub fn title(channel: Id) -> String {
    TITLES.with(|t| t.borrow().get(&channel).cloned().unwrap_or_default())
}

pub fn set_title(channel: Id, value: String) {
    TITLES.with(|t| t.borrow_mut().insert(channel, value));
}

pub fn clear_draft(channel: Id) {
    TITLES.with(|t| t.borrow_mut().remove(&channel));
    HERO_FILE.with(|h| h.borrow_mut().remove(&channel));
}

pub fn file_key(f: &PendingFile) -> usize {
    Arc::as_ptr(&f.bytes) as usize
}

pub fn hero_key(channel: Id) -> Option<usize> {
    HERO_FILE.with(|h| h.borrow().get(&channel).copied())
}

pub fn set_hero_key(channel: Id, key: usize) {
    HERO_FILE.with(|h| h.borrow_mut().insert(channel, key));
}

pub fn take_hero_key(channel: Id) -> Option<usize> {
    HERO_FILE.with(|h| h.borrow_mut().remove(&channel))
}

pub fn hero(uploads: &[PendingFile], channel: Id) -> Option<&PendingFile> {
    let key = hero_key(channel)?;
    uploads.iter().find(|f| file_key(f) == key)
}

pub fn is_hero(channel: Option<Id>, f: &PendingFile) -> bool {
    channel.is_some_and(|ch| hero_key(ch) == Some(file_key(f)))
}

pub fn clamp_title(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
        .chars()
        .take(TITLE_MAX)
        .collect()
}

pub fn compose(title: &str, body: &str) -> String {
    if title.is_empty() {
        body.to_owned()
    } else {
        format!("# {title}\n{body}")
    }
}

pub fn thread_name(title: &str, body: &str, fallback: &str) -> String {
    let base = if !title.is_empty() {
        title
    } else if !body.is_empty() {
        body
    } else {
        fallback
    };
    base.chars().take(THREAD_NAME_MAX).collect()
}

pub fn send_disabled(body: &str, title: &str) -> bool {
    body.is_empty() && title.is_empty()
}

pub fn set_next(opts: SendOptions) {
    NEXT.with(|n| *n.borrow_mut() = Some(opts));
}

pub fn clear_next() {
    NEXT.with(|n| n.borrow_mut().take());
}

pub fn take_next(nonce: u64) {
    if let Some(o) = NEXT.with(|n| n.borrow_mut().take()) {
        PENDING.with(|p| p.borrow_mut().insert(nonce, o));
    }
}

pub fn take_pending(nonce: u64) -> Option<SendOptions> {
    PENDING.with(|p| p.borrow_mut().remove(&nonce))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_is_the_title_heading_then_the_body() {
        assert_eq!(compose("", "hello"), "hello");
        assert_eq!(compose("News", "hello"), "# News\nhello");
        assert_eq!(compose("News", ""), "# News\n");
    }

    #[test]
    fn thread_name_falls_back_like_the_client() {
        assert_eq!(thread_name("Patch", "body", "Thread"), "Patch");
        assert_eq!(thread_name("", "body", "Thread"), "body");
        assert_eq!(thread_name("", "", "Thread"), "Thread");
        assert_eq!(
            thread_name(&"x".repeat(150), "", "Thread").chars().count(),
            THREAD_NAME_MAX
        );
    }

    #[test]
    fn title_is_one_line_and_capped() {
        assert_eq!(clamp_title("a\nb"), "a b");
        assert_eq!(clamp_title(&"y".repeat(200)).chars().count(), TITLE_MAX);
    }

    #[test]
    fn send_needs_a_body_or_a_title() {
        assert!(send_disabled("", ""));
        assert!(!send_disabled("hi", ""));
        assert!(!send_disabled("", "News"));
    }

    #[test]
    fn experiment_bucket_one_turns_the_composer_on() {
        set_assignments(&[(
            phoenix_backend::experiments::murmur3(
                phoenix_backend::experiments::ANNOUNCEMENT_COMPOSER,
            ),
            1,
        )]);
        assert!(enabled());
        set_assignments(&[]);
        assert!(!enabled());
    }
}
