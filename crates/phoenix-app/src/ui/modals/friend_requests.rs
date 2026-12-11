use gpui::{Context, SharedString};

pub use phoenix_modals_ui::friend_requests::*;

use crate::{
    app::PhoenixApp,
    model::Id,
    ui::{
        home::data::{NavRequest, RelAction, Relationship},
        modals::Modal,
    },
};

impl FriendRequestsHost for PhoenixApp {
    fn relationships(&self) -> &[Relationship] {
        &self.nav.relationships
    }

    fn open_friend_profile(&mut self, user: Id, cx: &mut Context<Self>) {
        self.open_profile_modal(user, cx);
    }

    fn friend_action_button(
        id: (&'static str, u64),
        name: &str,
        accept: bool,
        tip: SharedString,
    ) -> gpui::Stateful<gpui::Div> {
        crate::ui::home::friends::action_button(id, name, accept, tip)
    }
}

pub fn open_stranger(user: Id) {
    super::simple(user, |_, u, cx| render_stranger(*u, cx)).open(None);
}

impl PhoenixApp {
    pub fn open_spam_requests(&mut self, cx: &mut Context<Self>) {
        crate::actions::open_modal(Modal::SpamRequests, None);
        cx.notify();
    }

    pub fn confirm_clear_pending(&mut self, count: usize, cx: &mut Context<Self>) {
        super::simple(count, |_, n, cx| render_clear(*n, cx)).open(None);
        cx.notify();
    }

    pub fn accept_friend_request(&mut self, user: Id, cx: &mut Context<Self>) {
        self.nav_request(
            NavRequest::Relationship {
                user,
                action: RelAction::Accept,
            },
            cx,
            move |_, res, cx| {
                if let Err(e) = res
                    && crate::ui::home::add_friend::Failure::decode(&e.0).is_some_and(|f| {
                        f.code == Some(crate::ui::home::add_friend::NO_CONFIRMATION)
                    })
                {
                    open_stranger(user);
                    cx.notify();
                }
            },
        );
    }
}
