use std::{cell::RefCell, collections::HashSet};

use gpui::Context;
use phoenix_api::rest::members::VoiceMod;
use phoenix_backend::{reducers::members, types::actions::ActionRequest};
use phoenix_i18n::t;
use phoenix_model::Id;

use crate::ActionHost;

thread_local! {
    static IGNORED: RefCell<HashSet<Id>> = RefCell::new(HashSet::new());
}

pub fn is_ignored(u: Id) -> bool {
    IGNORED.with(|s| s.borrow().contains(&u))
}

pub fn toggle_ignore<H: ActionHost>(h: &mut H, user: Id, cx: &mut Context<H>) {
    let ignored = IGNORED.with(|s| {
        let mut s = s.borrow_mut();
        if s.remove(&user) {
            false
        } else {
            s.insert(user);
            true
        }
    });
    let ok = if ignored {
        t!("ignore.done")
    } else {
        t!("ignore.undone")
    };
    h.send_action(ActionRequest::Ignore { user, ignored }, Some(ok), cx);
}

pub fn set_member_role<H: ActionHost>(
    h: &mut H,
    guild: Id,
    user: Id,
    role: Id,
    add: bool,
    cx: &mut Context<H>,
) {
    if let Some(roles) = h.member_roles_mut(guild, user) {
        members::toggle_role(roles, role, add);
    }
    h.send_action(
        ActionRequest::SetRole {
            guild,
            user,
            role,
            add,
        },
        None,
        cx,
    );
    cx.notify();
}

pub fn set_local_role<H: ActionHost>(h: &mut H, guild: Id, user: Id, role: Id, on: bool) {
    if let Some(roles) = h.member_roles_mut(guild, user) {
        members::set_role(roles, role, on);
    }
    if let Some(p) = h.profile_mut(user) {
        members::set_role(&mut p.roles, role, on);
    }
}

pub fn voice_moderate<H: ActionHost>(
    h: &mut H,
    guild: Id,
    user: Id,
    op: VoiceMod,
    cx: &mut Context<H>,
) {
    h.send_action(ActionRequest::VoiceMod { guild, user, op }, None, cx);
}
