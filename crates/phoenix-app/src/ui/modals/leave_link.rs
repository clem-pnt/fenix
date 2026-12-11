use gpui::Context;

pub use phoenix_modals_ui::leave_link::*;

use super::Modal;
use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
};

impl LeaveLinkHost for PhoenixApp {
    fn toggle_leave_link_trust(&mut self, cx: &mut Context<Self>) {
        with_modal(|m| {
            if let Some(Modal::LeaveLink(s)) = m {
                s.trust = !s.trust;
            }
        });
        cx.notify();
    }

    fn confirm_leave_link(&mut self, cx: &mut Context<Self>) {
        let taken = with_modal(|m| match m.take() {
            Some(Modal::LeaveLink(s)) => Some(s),
            other => {
                *m = other;
                None
            }
        });
        if let Some(s) = taken {
            confirm(self, &s);
            cx.open_url(&s.url);
        }
        close_modal();
        cx.notify();
    }
}

pub fn trusted(app: &PhoenixApp, text: &str, url: &str) -> bool {
    let Some(p) = parts(url) else { return false };
    let web = p.protocol == "http:" || p.protocol == "https:";
    let local = &app.prefs.local;
    if !web {
        return local.trusted_protocols.contains(&p.protocol);
    }
    let shown = crate::markdown::link_title_attr(text, url).unwrap_or_else(|| text.to_owned());
    let shown_as_is = shown == url && !dm_with_stranger(app);
    shown_as_is || discord_host(&p.host) || local.trusted_domains.contains(&p.host.to_lowercase())
}

pub fn dm_with_stranger(app: &PhoenixApp) -> bool {
    let Some(ch) = app.sel.channel.and_then(|c| app.channels.get(&c)) else {
        return false;
    };
    if ch.guild.is_some() || crate::ui::dm_profile_panel::is_group_dm(app, ch.id) {
        return false;
    }
    let peer = ch.voice_users.first().copied();
    !peer.is_some_and(|u| {
        app.nav
            .relationships
            .iter()
            .any(|r| r.user == u && r.kind == crate::ui::home::data::RelationshipKind::Friend)
    })
}

pub fn click(
    app: &mut PhoenixApp,
    text: &str,
    url: &str,
    window: &mut gpui::Window,
    cx: &mut Context<PhoenixApp>,
) {
    if crate::deeplink::open_in_app_link(app, url, cx) {
        window.refresh();
        return;
    }
    if crate::markdown::attachment_link(url).is_some()
        && crate::media::attachment_link_stale(url, chrono::Utc::now().timestamp())
    {
        app.parity_request(
            crate::commands::ParityRequest::RefreshAttachmentUrl(url.to_owned()),
            cx,
            {
                let url = url.to_owned();
                move |_, r, cx| match r {
                    Ok(crate::commands::ParityReply::Url(u)) => cx.open_url(&u),
                    _ => cx.open_url(&url),
                }
            },
        );
        return;
    }
    if trusted(app, text, url) {
        cx.open_url(url);
        return;
    }
    let protocol = parts(url).is_some_and(|p| p.protocol != "http:" && p.protocol != "https:");
    open_modal(
        Modal::LeaveLink(State {
            url: url.to_owned(),
            protocol,
            trust: false,
        }),
        Some(window),
    );
    cx.notify();
}

fn confirm(app: &mut PhoenixApp, s: &State) {
    if !s.trust {
        return;
    }
    let Some(p) = parts(&s.url) else { return };
    let local = &mut app.prefs.local;
    if s.protocol {
        local.trusted_protocols.insert(p.protocol);
    } else {
        local.trusted_domains.insert(p.host.to_lowercase());
    }
    local.save();
}
