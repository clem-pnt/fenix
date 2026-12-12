use super::*;

thread_local! {
    static TICKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl PhoenixApp {
    fn wants_second_tick(&self) -> bool {
        self.composing.typing.values().any(|v| !v.is_empty()) || crate::voice::start_time::ticking()
    }

    pub(super) fn arm_second_tick(&self, cx: &mut Context<Self>) {
        if TICKING.get() {
            return;
        }
        let e = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = e.update(cx, |a, cx| a.ensure_second_tick(cx));
        });
    }

    pub(super) fn ensure_second_tick(&self, cx: &mut Context<Self>) {
        if TICKING.get() || !self.wants_second_tick() {
            return;
        }
        TICKING.set(true);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let more = this.update(cx, |this, cx| {
                    this.expire_typing(cx);
                    if crate::voice::start_time::ticking() {
                        cx.notify();
                    }
                    this.wants_second_tick()
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
            TICKING.set(false);
        })
        .detach();
    }
}
