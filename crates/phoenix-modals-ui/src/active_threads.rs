use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*,
};

use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::{Channel, Id};
use phoenix_theme::z;
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::card::{card, close_action};

pub trait ActiveThreadsHost: AppHost {
    fn active_threads(&self, guild: Id) -> Vec<Channel>;
    fn thread_browser_row(
        &self,
        thread: &Channel,
        parent: Option<SharedString>,
    ) -> gpui::Stateful<gpui::Div>;
    fn open_active_thread(&mut self, thread: Id, cx: &mut Context<Self>);
}

pub fn render<H: ActiveThreadsHost>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let mut list = div()
        .id("active-threads")
        .max_h(z(560.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(z(8.));
    for t in app.active_threads(guild) {
        let tid = t.id;
        let parent = t
            .parent
            .and_then(|p| app.channel(p))
            .map(|p| SharedString::from(format!("#{}", p.name)));
        list = list.child(
            app.thread_browser_row(&t, parent)
                .on_click(cx.listener(move |a, _, _, cx| a.open_active_thread(tid, cx))),
        );
    }
    let close = close_action(cx);
    let footer = div().w_full().flex().child(
        button("active-threads-close", t!("common.close"), BtnKind::Primary)
            .flex_1()
            .on_click(move |_, w, cx| close(w, cx)),
    );
    card(
        480.,
        t!("threads.all_active"),
        None,
        list.into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}
