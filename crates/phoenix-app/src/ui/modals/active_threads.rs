use gpui::{Context, SharedString};

pub use phoenix_modals_ui::active_threads::{ActiveThreadsHost, render};

use crate::{
    app::PhoenixApp,
    model::{Channel, Id},
};

pub fn active_threads(app: &PhoenixApp, guild: Id) -> Vec<Channel> {
    let mut out: Vec<Channel> = app
        .guild_channels
        .get(&guild)
        .into_iter()
        .flatten()
        .filter_map(|ch| app.nav.threads.get(ch))
        .flatten()
        .filter(|t| app.backend.thread_info(t.id).is_none_or(|i| !i.archived))
        .cloned()
        .collect();
    out.sort_by_key(|t| {
        std::cmp::Reverse(
            crate::thread_recent::get(t.id)
                .map_or(((t.id.0 >> 22) / 1000 + 1_420_070_400) as i64, |r| r.ts),
        )
    });
    out
}

impl ActiveThreadsHost for PhoenixApp {
    fn active_threads(&self, guild: Id) -> Vec<Channel> {
        active_threads(self, guild)
    }

    fn thread_browser_row(
        &self,
        thread: &Channel,
        parent: Option<SharedString>,
    ) -> gpui::Stateful<gpui::Div> {
        phoenix_inbox_ui::threads_view::thread_browser_row(self, thread, parent)
    }

    fn open_active_thread(&mut self, thread: Id, cx: &mut Context<Self>) {
        crate::actions::close_modal();
        self.open_thread_full(thread, cx);
    }
}

impl PhoenixApp {
    pub fn open_active_threads(&mut self, guild: Id, cx: &mut Context<Self>) {
        super::simple(guild, |a, g, cx| render(a, *g, cx)).open(None);
        cx.notify();
    }
}
