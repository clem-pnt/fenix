use crate::ui::chat::state::ChatActionsHost;
use std::rc::Rc;

use gpui::Context;
use phoenix_api::rest::guild_manage::AdminCall;

use super::open_modal;
use crate::{
    app::PhoenixApp,
    model::{Id, ThreadRef},
    ui::modals::{Form, Modal},
};

pub use phoenix_actions::thread::*;

impl PhoenixApp {
    pub fn confirm_delete_thread(&mut self, thread: Id, post: bool, cx: &mut Context<Self>) {
        let name = self
            .channels
            .get(&thread)
            .or_else(|| self.nav.find_thread(thread))
            .map(|c| c.name.to_string())
            .unwrap_or_default();
        let key = if post {
            "menu.post.delete"
        } else {
            "thread.delete"
        };
        open_modal(
            Modal::Form(Form {
                title: crate::t!(key),
                subtitle: Some(crate::t!("thread.delete_body", name = name)),
                fields: Vec::new(),
                choices: Vec::new(),
                choice: None,
                check: None,
                submit: crate::t!(key),
                danger: true,
                on_submit: Rc::new(move |a, _, _, cx| a.delete_thread(thread, cx)),
                preview: None,
                width: 440.,
            }),
            None,
        );
        cx.notify();
    }

    pub fn delete_thread(&mut self, thread: Id, cx: &mut Context<Self>) {
        let parent = self
            .thread_state(thread)
            .parent
            .or_else(|| self.nav.thread_parent(thread));
        self.admin(
            AdminCall::DeleteChannel {
                channel: sf(thread),
            },
            cx,
            move |a, r, cx| match r {
                Ok(_) => {
                    if crate::actions::with_modal(
                        |m| matches!(m, Some(Modal::ChannelSettings(s)) if s.channel == thread),
                    ) {
                        crate::actions::close_modal();
                    }
                    a.nav
                        .apply(crate::ui::home::data::NavEvent::ThreadDelete(thread));
                    a.channels.remove(&thread);
                    if a.chat
                        .thread
                        .as_ref()
                        .is_some_and(|p| p.thread.id == thread)
                    {
                        a.close_thread(cx);
                    }
                    if a.sel.channel == Some(thread)
                        && let Some(p) = parent
                    {
                        a.select_channel(p, cx);
                    }
                    a.rebuild_sidebar();
                    cx.notify();
                }
                Err(e) => a.parity_toast(e, cx),
            },
        );
    }

    pub fn open_thread_settings(&mut self, thread: Id, cx: &mut Context<Self>) {
        let Some(ch) = self
            .channels
            .get(&thread)
            .or_else(|| self.nav.find_thread(thread))
            .cloned()
        else {
            return;
        };
        let info = self.thread_state(thread);
        open_modal(
            Modal::ChannelSettings(Box::new(
                crate::ui::modals::channel_settings::State::for_thread(&ch, &info),
            )),
            None,
        );
        cx.notify();
    }

    pub fn jump_thread_top(&mut self, thread: Id, cx: &mut Context<Self>) {
        let start = self.messages.get(&thread).is_some_and(|e| e.reached_start);
        if start && self.sel.channel == Some(thread) {
            self.lists.message_list.scroll_to_reveal_item(0);
            cx.notify();
        } else {
            self.jump_to_message(thread, thread, cx);
        }
    }

    pub fn open_thread_split(
        &mut self,
        thread: Id,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let parent = self
            .thread_state(thread)
            .parent
            .or_else(|| self.nav.thread_parent(thread))
            .or_else(|| self.channels.get(&thread).and_then(|c| c.parent));
        let Some(parent) = parent else { return };
        let name = self
            .channels
            .get(&thread)
            .or_else(|| self.nav.find_thread(thread))
            .map(|c| c.name.clone())
            .unwrap_or_default();
        self.select_channel(parent, cx);
        self.open_thread(
            ThreadRef {
                id: thread,
                name,
                message_count: 0,
            },
            window,
            cx,
        );
    }

    pub fn open_thread_link(
        &mut self,
        thread: ThreadRef,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        if self.prefs.synced.flag("split-threads") {
            self.open_thread(thread, window, cx);
        } else {
            self.open_thread_full(thread.id, cx);
        }
    }

    pub fn open_thread_full(&mut self, thread: Id, cx: &mut Context<Self>) {
        self.close_thread(cx);
        if self.channels.contains_key(&thread) {
            self.select_channel(thread, cx);
        } else if self.nav.find_thread(thread).is_some() {
            self.select_thread(thread, cx);
        } else {
            crate::ui::forum::open_by_id(self, thread, cx);
        }
    }
}
