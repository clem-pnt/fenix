use gpui::Context;
use serde_json::Value;

use crate::{
    app::PhoenixApp,
    ui::home::data::{NavReply, NavRequest, Overlay},
};
pub use phoenix_server_pages_ui::guild_template::*;

impl TemplateHost for PhoenixApp {
    fn default_server_name(&self) -> String {
        crate::ui::add_server::default_server_name(
            self.me.name.as_ref(),
            crate::i18n::locale() == "fr",
        )
    }

    fn submit_template_guild(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::submit_template_guild(self, cx)
    }
}

impl PhoenixApp {
    pub fn open_template_link(&mut self, code: String, cx: &mut Context<Self>) {
        begin(&code);
        self.nav_request(
            NavRequest::ResolveTemplate(code.clone()),
            cx,
            move |this, res, cx| {
                let r = match res {
                    Ok(NavReply::Json(v)) => parse(&code, &v),
                    Ok(_) => None,
                    Err(e) => {
                        tracing::info!(error = %e.0, "guild template request failed");
                        None
                    }
                };
                let current = is_current(&code);
                if !current {
                    return;
                }
                match r {
                    Some(t) => {
                        set_ready(t);
                        this.show_overlay(Overlay::GuildTemplate, cx);
                    }
                    None => {
                        tracing::info!("guild template link did not resolve");
                        reset();
                    }
                }
                cx.notify();
            },
        );
    }

    pub fn submit_template_guild(&mut self, cx: &mut Context<Self>) {
        let Some((code, name, icon)) = take_submit(cx) else {
            return;
        };
        self.nav_request(
            NavRequest::CreateFromTemplate {
                code,
                name: name.trim().to_owned(),
                icon,
            },
            cx,
            |this, res, cx| {
                match res {
                    Ok(NavReply::Json(guild)) => {
                        finish_submit(None);
                        if let Some(id) = guild
                            .get("id")
                            .and_then(Value::as_str)
                            .and_then(|id| id.parse().ok())
                        {
                            crate::ui::chat::welcome::record_creation(this, crate::model::Id(id));
                        }
                        reset();
                        this.close_overlay(cx);
                    }
                    Ok(_) => {
                        finish_submit(None);
                        reset();
                        this.close_overlay(cx);
                    }
                    Err(e) => finish_submit(Some(e.0.into())),
                }
                cx.notify();
            },
        );
        cx.notify();
    }
}
