use std::cell::{Cell, RefCell};

use gpui::{Context, KeyDownEvent, KeyUpEvent};

use super::VoiceControl;
use super::prefs::{InputMode, prefs, update};
use crate::app::PhoenixApp;

pub(crate) use phoenix_desktop::keybinds::stroke_string;
pub use phoenix_voice_session::ptt::{base_key, label};

thread_local! {
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    static HELD: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn is_recording() -> bool {
    RECORDING.with(Cell::get)
}

pub fn set_recording(on: bool) {
    RECORDING.with(|r| r.set(on));
}

pub fn on_key_down(app: &mut PhoenixApp, ev: &KeyDownEvent, cx: &mut Context<PhoenixApp>) {
    if is_recording() {
        if ev.keystroke.key == "escape" {
            set_recording(false);
        } else {
            let k = stroke_string(&ev.keystroke);
            set_recording(false);
            update(|p| p.ptt_key = Some(k), true);
        }
        cx.stop_propagation();
        cx.notify();
        return;
    }
    if ev.is_held {
        return;
    }
    let (mode, key) = {
        let p = prefs().lock();
        (p.input_mode, p.ptt_key.clone())
    };
    let Some(key) = key.filter(|_| mode == InputMode::PushToTalk) else {
        return;
    };
    if stroke_string(&ev.keystroke) == key {
        HELD.with(|h| *h.borrow_mut() = Some(key));
        super::call::manager().apply_control(None, VoiceControl::SetPttPressed(true));
        crate::sounds::watch::on_ptt(app, true);
    }
}

pub fn on_key_up(app: &mut PhoenixApp, ev: &KeyUpEvent, _cx: &mut Context<PhoenixApp>) {
    let released = HELD.with(|h| {
        let mut h = h.borrow_mut();
        let hit = h
            .as_deref()
            .is_some_and(|k| base_key(k) == ev.keystroke.key);
        if hit {
            *h = None;
        }
        hit
    });
    if released {
        super::call::manager().apply_control(None, VoiceControl::SetPttPressed(false));
        crate::sounds::watch::on_ptt(app, false);
    }
}
