use std::cell::Cell;

use gpui::{App, Keystroke, Window};
use phoenix_model::Id;

thread_local! {
    static FOCUSED: Cell<Option<(Id, Id)>> = const { Cell::new(None) };
}

pub fn focused() -> Option<(Id, Id)> {
    FOCUSED.with(Cell::get)
}

pub fn set_focused(v: Option<(Id, Id)>) {
    FOCUSED.with(|f| f.set(v));
}

pub fn speak(text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    if phoenix_base::paths::is_sandboxed() {
        return false;
    }
    let Some(bin) = tts_binary() else {
        return false;
    };
    std::process::Command::new(bin)
        .arg("--")
        .arg(text)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok()
}

fn tts_binary() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    ["spd-say", "espeak-ng"].iter().find_map(|b| {
        std::env::split_paths(&path)
            .map(|d| d.join(b))
            .find(|p| p.is_file())
    })
}

pub fn step_in(ids: &[Id], cur: Option<Id>, step: i32) -> Option<Id> {
    let last = ids.len().checked_sub(1)? as i32;
    let i = match cur.and_then(|c| ids.iter().position(|x| *x == c)) {
        Some(i) => (i as i32 + step).clamp(0, last),
        None => last,
    };
    Some(ids[i as usize])
}

pub fn passes_through_composer(ks: &Keystroke) -> bool {
    let mut m = ks.modifiers;
    m.control |= cfg!(target_os = "macos") && m.platform;
    let k = ks.key.as_str();
    if matches!(k, "pageup" | "pagedown") {
        return !m.control && !m.alt;
    }
    if m.alt && matches!(k, "up" | "down" | "left" | "right") {
        return true;
    }
    if m.control && m.alt {
        return true;
    }
    if m.control && m.shift {
        return !matches!(
            k,
            "z" | "left" | "right" | "home" | "end" | "up" | "down" | "v"
        );
    }
    m.control
        && matches!(
            k,
            "i" | "p" | "u" | "k" | "t" | "s" | "e" | "g" | "/" | "," | "tab"
        )
}

pub fn digit_target(rail: &[Option<Id>], key: &str) -> Option<Option<Id>> {
    let n: usize = key.parse().ok().filter(|n| (1..=9).contains(n))?;
    rail.get(n - 1).copied()
}

pub fn text_field_focused(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("Input"))
}

pub fn dispatch_global(ks: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    let action = {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        keymap
            .bindings()
            .rev()
            .find(|b| {
                let s = b.keystrokes();
                s.len() == 1
                    && s[0].inner().key == ks.key
                    && s[0].inner().modifiers == ks.modifiers
                    && b.action().name().starts_with("phoenix")
            })
            .map(|b| b.action().boxed_clone())
    };
    match action {
        Some(a) => {
            window.dispatch_action(a, cx);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_clamps_and_starts_at_newest() {
        let ids = [Id(1), Id(2), Id(3)];
        assert_eq!(step_in(&ids, None, 0), Some(Id(3)));
        assert_eq!(step_in(&ids, Some(Id(3)), 1), Some(Id(3)));
        assert_eq!(step_in(&ids, Some(Id(1)), -1), Some(Id(1)));
        assert_eq!(step_in(&ids, Some(Id(2)), -1), Some(Id(1)));
        assert_eq!(step_in(&[], None, 0), None);
    }

    #[test]
    fn composer_keeps_editing_keys() {
        let k = |s| Keystroke::parse(s).unwrap();
        assert!(passes_through_composer(&k("ctrl-i")));
        assert!(passes_through_composer(&k("alt-up")));
        assert!(passes_through_composer(&k("pageup")));
        assert!(passes_through_composer(&k("ctrl-shift-u")));
        assert!(passes_through_composer(&k("ctrl-alt-down")));
        assert!(passes_through_composer(&k("ctrl-t")));
        assert!(passes_through_composer(&k("ctrl-e")));
        assert!(passes_through_composer(&k("ctrl-g")));
        assert!(passes_through_composer(&k("shift-pagedown")));
        assert!(passes_through_composer(&k("ctrl-shift-a")));
        assert!(passes_through_composer(&k("ctrl-alt-left")));
        assert!(!passes_through_composer(&k("ctrl-a")));
        assert!(!passes_through_composer(&k("ctrl-c")));
        assert!(!passes_through_composer(&k("up")));
        assert!(!passes_through_composer(&k("ctrl-shift-z")));
        assert!(!passes_through_composer(&k("shift-left")));
    }

    #[test]
    fn digits_map_to_rail() {
        let rail = [None, Some(Id(5)), Some(Id(6))];
        assert_eq!(digit_target(&rail, "1"), Some(None));
        assert_eq!(digit_target(&rail, "3"), Some(Some(Id(6))));
        assert_eq!(digit_target(&rail, "4"), None);
        assert_eq!(digit_target(&rail, "0"), None);
        assert_eq!(digit_target(&rail, "x"), None);
    }
}
