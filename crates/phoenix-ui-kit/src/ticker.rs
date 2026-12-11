use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::Context;

thread_local! {
    static TICK_WANTED: Cell<Option<Instant>> = const { Cell::new(None) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}

pub fn keep_ticking<T: 'static>(cx: &mut Context<T>) {
    TICK_WANTED.with(|w| w.set(Some(Instant::now())));
    if TICKING.with(|t| t.replace(true)) {
        return;
    }
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let fresh = TICK_WANTED.with(|w| {
                w.get()
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(2500))
            });
            if !fresh || this.update(cx, |_, cx| cx.notify()).is_err() {
                TICKING.with(|t| t.set(false));
                break;
            }
        }
    })
    .detach();
}
