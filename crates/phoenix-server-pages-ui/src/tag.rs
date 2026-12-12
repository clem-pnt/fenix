use std::cell::RefCell;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};
use phoenix_api::rest::guild_server::{ProfilePatch, ServerCall};
use serde_json::Value;

use super::{fetch, label, page, sf, t, text, title};
use phoenix_backend::backend::Backend as _;
use phoenix_model::Id;
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::controls::{BtnKind, button, switch};

pub const MAX_LEN: usize = 4;
pub const PLACEHOLDER: &str = "WUMP";
const TAG_INPUT_W: f32 = 80.;

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub tag: Option<String>,
}

#[derive(Default)]
struct Draft {
    guild: Option<Id>,
    enabled: Option<bool>,
    error: Option<SharedString>,
    saving: bool,
}

thread_local! {
    static DRAFT: RefCell<Draft> = RefCell::new(Draft::default());
}

fn draft<R>(guild: Id, f: impl FnOnce(&mut Draft) -> R) -> R {
    DRAFT.with_borrow_mut(|d| {
        if d.guild != Some(guild) {
            *d = Draft {
                guild: Some(guild),
                ..Draft::default()
            };
        }
        f(d)
    })
}

pub fn original(prof: &Value) -> Profile {
    Profile {
        tag: prof.get("tag").and_then(Value::as_str).map(str::to_owned),
    }
}

pub fn clamp_tag(v: &str) -> String {
    v.chars().take(MAX_LEN).collect()
}

fn effective_with(orig: &Profile, enabled: Option<bool>, typed: Option<String>) -> Profile {
    let on = enabled.unwrap_or(orig.tag.is_some());
    Profile {
        tag: on.then(|| {
            typed
                .map(|t| clamp_tag(&t))
                .unwrap_or_else(|| orig.tag.clone().unwrap_or_default())
        }),
    }
}

fn effective(guild: Id, orig: &Profile, cx: &gpui::App) -> Profile {
    let typed = super::value(guild, "tag", cx);
    draft(guild, |d| effective_with(orig, d.enabled, typed))
}

pub fn patch(orig: &Profile, eff: &Profile) -> Option<ProfilePatch> {
    (orig != eff).then(|| ProfilePatch {
        tag: Some(eff.tag.clone()),
        ..Default::default()
    })
}

fn forget(guild: Id) {
    super::forget_input(guild, "tag");
    DRAFT.with_borrow_mut(|d| {
        if d.guild == Some(guild) {
            *d = Draft::default();
        }
    });
}

fn save<H: crate::Host>(app: &mut H, guild: Id, orig: Profile, eff: Profile, cx: &mut Context<H>) {
    if let Some(tag) = eff.tag.as_deref()
        && !valid_tag(tag)
    {
        draft(guild, |d| d.error = Some(phoenix_i18n::t!("gs2.tag_rules")));
        return;
    }
    let Some(patch) = patch(&orig, &eff) else {
        return;
    };
    draft(guild, |d| {
        d.saving = true;
        d.error = None;
    });
    app.admin(
        phoenix_api::rest::guild_manage::AdminCall::Server(ServerCall::SetProfile {
            guild: sf(guild),
            patch,
        }),
        cx,
        move |_, r, cx| {
            match r {
                Ok(v) => {
                    let key = phoenix_api::rest::guild_server::build(&ServerCall::Profile {
                        guild: sf(guild),
                    })
                    .path;
                    super::with(|s| {
                        if let Some(super::Load::Ready(cur)) = s.data.get_mut(&(guild, key)) {
                            if v.is_object() {
                                *cur = v;
                            } else if let Some(o) = cur.as_object_mut() {
                                o.insert(
                                    "tag".into(),
                                    eff.tag.clone().map_or(Value::Null, Value::from),
                                );
                            }
                        }
                    });
                    forget(guild);
                }
                Err(e) => draft(guild, |d| {
                    d.saving = false;
                    d.error = Some(e.into());
                }),
            }
            cx.notify();
        },
    );
}

pub fn notice<H: crate::Host>(app: &H, guild: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let prof = fetch(app, guild, ServerCall::Profile { guild: sf(guild) }, cx)?;
    let orig = original(&prof);
    let eff = effective(guild, &orig, cx);
    let (error, saving) = draft(guild, |d| (d.error.clone(), d.saving));
    if orig == eff && error.is_none() {
        return None;
    }
    let reset: phoenix_modals_ui::settings_layout::Act<H> =
        std::rc::Rc::new(move |_, _, _| forget(guild));
    let save: phoenix_modals_ui::settings_layout::Act<H> = std::rc::Rc::new(move |a, _, cx| {
        let Some(prof) = fetch(a, guild, ServerCall::Profile { guild: sf(guild) }, cx) else {
            return;
        };
        let orig = original(&prof);
        let eff = effective(guild, &orig, cx);
        save(a, guild, orig, eff, cx);
    });
    let text = phoenix_modals_ui::settings_layout::BarText {
        error,
        save_disabled: saving,
        ..Default::default()
    };
    Some(phoenix_modals_ui::settings_layout::unsaved_bar_with(
        text,
        reset,
        Some(save),
        cx,
    ))
}

pub fn valid_tag(s: &str) -> bool {
    let n = s.chars().count();
    (2..=4).contains(&n) && s.chars().all(|c| c.is_alphanumeric())
}

pub fn has_tags(features: &[String]) -> bool {
    features.iter().any(|f| f == "GUILD_TAGS")
}

fn lead<H: crate::Host>(cx: &mut Context<H>) -> AnyElement {
    let body = phoenix_i18n::t!("gs2.tag_lead");
    let words = [
        (phoenix_i18n::t!("gs2.tag_lead_profile"), "menu.gs.profile"),
        (phoenix_i18n::t!("gs2.tag_lead_apply"), "menu.gs.access"),
    ];
    let mut spans = Vec::new();
    let mut targets = Vec::new();
    for (w, key) in words {
        if let Some(at) = body.find(w.as_ref()).filter(|_| !w.is_empty()) {
            spans.push(at..at + w.len());
            targets.push(key);
        }
    }
    let highlights = spans
        .iter()
        .map(|r| {
            (
                r.clone(),
                gpui::HighlightStyle {
                    color: Some(t(idx::TEXT_LINK)),
                    ..Default::default()
                },
            )
        })
        .collect::<Vec<_>>();
    let styled = gpui::StyledText::new(body).with_highlights(highlights);
    let e = cx.entity();
    div()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t(idx::TEXT_SUBTLE))
        .child(gpui::InteractiveText::new("gs2-tag-lead", styled).on_click(
            spans,
            move |ix, _, cx| {
                let key = targets[ix];
                e.update(cx, |a, cx| {
                    phoenix_modals_ui::server_settings::pick(
                        phoenix_modals_ui::server_settings::section_index(key),
                        a,
                        cx,
                    )
                });
            },
        ))
        .into_any_element()
}

fn current<H: crate::Host>(app: &H, guild: Id, tag: &str, cx: &mut Context<H>) -> gpui::Div {
    let using = app.tag_adopted(guild);
    let name: SharedString = app
        .member_nick_in(Some(guild), app.me().id)
        .or_else(|| (!app.me().display_name.is_empty()).then(|| app.me().display_name.clone()))
        .unwrap_or_else(|| app.me().name.clone());
    let chip = H::tag_chip(tag, None);
    let row = H::tag_message_row(
        phoenix_ui_kit::avatar::avatar(Some(app.me()), 40.),
        name,
        idx::TEXT_STRONG,
        phoenix_i18n::t!("gs2.tag_s6"),
        Some(chip.into_any_element()),
        true,
    );
    let use_btn = button(
        "gs2-tag-use",
        phoenix_i18n::t!("gs2.tag_use"),
        BtnKind::Primary,
    )
    .w_full();
    let use_btn = if using {
        use_btn.opacity(0.5).cursor_not_allowed().into_any_element()
    } else {
        use_btn
            .on_click(cx.listener(move |a, _, _, cx| {
                a.blocked_write(
                    phoenix_backend::guard::GuardedWrite::set_guild_identity(guild.0, true),
                    cx,
                );
                cx.notify();
            }))
            .into_any_element()
    };
    div()
        .py(z(16.))
        .rounded(z(4.))
        .bg(t(idx::BACKGROUND_BASE_LOWEST))
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(div().px(z(16.)).child(text(
            12.,
            16.,
            FontWeight::MEDIUM,
            idx::TEXT_MUTED,
            if using {
                phoenix_i18n::t!("gs2.tag_current")
            } else {
                phoenix_i18n::t!("gs2.tag_not_using")
            },
        )))
        .child(div().h(z(1.)).bg(t(idx::BACKGROUND_BASE_LOW)))
        .child(
            div()
                .px(z(16.))
                .flex()
                .flex_col()
                .gap(z(12.))
                .child(row)
                .child(use_btn),
        )
}

pub fn render<H: crate::Host>(app: &H, guild: Id, cx: &mut Context<H>) -> AnyElement {
    let prof = fetch(app, guild, ServerCall::Profile { guild: sf(guild) }, cx);
    let Some(prof) = prof else {
        return page()
            .child(title(phoenix_i18n::t!("menu.gs.tag")))
            .child(super::loading())
            .into_any_element();
    };
    let orig = original(&prof);
    let eff = effective(guild, &orig, cx);
    let enabled = eff.tag.is_some();
    let unlocked = has_tags(&app.backend().guild_features(guild));
    let locked = !unlocked || !enabled;
    let tag_s = eff.tag.clone().unwrap_or_default();
    let orig_tag = orig.tag.clone().unwrap_or_default();
    let tag_changed = orig.tag.is_some() && eff.tag.is_some() && eff.tag != orig.tag;
    let toggle = if unlocked {
        div()
            .mt(z(24.))
            .px(z(16.))
            .py(z(12.))
            .rounded(z(4.))
            .bg(t(idx::BACKGROUND_BASE_LOWER))
            .flex()
            .items_center()
            .justify_between()
            .child(text(
                16.,
                20.,
                FontWeight::SEMIBOLD,
                idx::TEXT_STRONG,
                phoenix_i18n::t!("gs2.tag_enable"),
            ))
            .child(
                switch("gs2-tag-enable", enabled).on_click(cx.listener(move |_, _, _, cx| {
                    draft(guild, |d| d.enabled = Some(!enabled));
                    cx.notify();
                })),
            )
    } else {
        div().mt(z(24.)).mb(z(8.)).flex().child(
            phoenix_ui_kit::controls::button_icon(
                "gs2-tag-unlock",
                "boost",
                phoenix_i18n::t!("gs2.tag_unlock"),
                BtnKind::Expressive,
            )
            .on_click(cx.listener(move |a, _, _, cx| {
                a.close_modal(cx);
                H::open_boost_layer(guild);
                cx.notify();
            })),
        )
    };
    let form = div()
        .relative()
        .flex()
        .flex_col()
        .when(locked, |d| d.opacity(0.3))
        .child(
            div()
                .mt(z(if unlocked { 40. } else { 18. }))
                .mb(z(12.))
                .child(label(phoenix_i18n::t!("gs2.tag_name"))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .id("gs2-tag-input")
                        .flex_none()
                        .px(z(16.))
                        .py(z(12.))
                        .rounded(z(4.))
                        .border_1()
                        .border_color(t(if locked {
                            idx::BORDER_SUBTLE
                        } else {
                            idx::BRAND_400
                        }))
                        .when(locked, |d| {
                            d.hover(|s| s.border_color(t(idx::BORDER_SUBTLE)))
                        })
                        .bg(t(idx::BACKGROUND_BASE_LOWEST))
                        .flex()
                        .items_center()
                        .child(
                            div().ml(z(8.)).w(z(TAG_INPUT_W)).child(
                                match (!locked)
                                    .then(|| super::input(guild, "tag", &orig_tag, cx))
                                    .flatten()
                                {
                                    Some(e) => gpui_component::input::Input::new(&e)
                                        .appearance(false)
                                        .bordered(false)
                                        .px(z(0.))
                                        .py(z(0.))
                                        .h(z(30.))
                                        .text_size(z(24.))
                                        .line_height(z(30.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t(idx::TEXT_DEFAULT))
                                        .into_any_element(),
                                    None => text(
                                        24.,
                                        30.,
                                        FontWeight::SEMIBOLD,
                                        idx::TEXT_DEFAULT,
                                        tag_s.clone(),
                                    )
                                    .into_any_element(),
                                },
                            ),
                        ),
                )
                .child(div().ml(z(12.)).flex_1().min_w_0().child(text(
                    12.,
                    16.,
                    FontWeight::MEDIUM,
                    idx::TEXT_MUTED,
                    phoenix_i18n::t!("gs2.tag_rules"),
                ))),
        )
        .when(tag_changed, |d| {
            d.child(
                div()
                    .mt(z(12.))
                    .child(phoenix_ui_kit::modal::info_notice_link(
                        "tag-change-info",
                        phoenix_i18n::t!("gs2.tag_change_info"),
                        &phoenix_i18n::t!("gs2.tag_change_learn"),
                        format!(
                            "https://support.discord.com/hc/{}/articles/31444248479639",
                            phoenix_i18n::locale().to_lowercase()
                        ),
                    )),
            )
        })
        .when(locked, |d| {
            d.child(div().id("gs2-tag-locked").absolute().inset_0().occlude())
        });
    let left = div()
        .w(z(332.))
        .max_w(z(352.))
        .mr(z(40.))
        .flex_none()
        .flex()
        .flex_col()
        .child(div().mt(z(24.)).child(lead(cx)))
        .child(toggle)
        .child(form);
    let shown = if tag_s.is_empty() {
        PLACEHOLDER
    } else {
        tag_s.as_str()
    };
    let lily = H::tag_chip(shown, None);
    let saved_on = unlocked && orig.tag.is_some();
    let right = div()
        .w(z(288.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(H::tag_preview(lily.into_any_element()))
        .when(saved_on, |d| d.child(current(app, guild, &orig_tag, cx)));
    page()
        .child(title(phoenix_i18n::t!("menu.gs.tag")))
        .child(div().flex().child(left).child(right))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn tags() {
        assert!(super::valid_tag("GLAD"));
        assert!(!super::valid_tag("GLADOS"));
        assert!(!super::valid_tag("G!"));
        assert!(super::has_tags(&["COMMUNITY".into(), "GUILD_TAGS".into()]));
        assert!(!super::has_tags(&["GUILD_TAGS_BADGE_PACK_PETS".into()]));
    }

    fn orig() -> super::Profile {
        super::original(
            &serde_json::json!({"tag": "GLAD", "badge": 3, "badge_color_primary": "#FF1C90", "badge_color_secondary": null}),
        )
    }

    #[test]
    fn untouched_draft_is_clean() {
        let o = orig();
        let e = super::effective_with(&o, None, Some("GLAD".into()));
        assert_eq!(e, o);
        assert!(super::patch(&o, &e).is_none());
    }

    #[test]
    fn draft_changes_go_out_in_one_patch() {
        let o = orig();
        let e = super::effective_with(&o, None, Some("ZZZZZZ".into()));
        assert_eq!(e.tag.as_deref(), Some("ZZZZ"));
        let p = super::patch(&o, &e).unwrap();
        assert_eq!(p.tag, Some(Some("ZZZZ".into())));
        assert_eq!(p.badge, None);
        assert_eq!(p.badge_color_primary, None);
        assert_eq!(p.badge_color_secondary, None);
        assert_eq!(p.icon, None);
    }

    #[test]
    fn disabling_sends_a_null_tag() {
        let o = orig();
        let e = super::effective_with(&o, Some(false), Some("GLAD".into()));
        assert_eq!(e.tag, None);
        assert_eq!(super::patch(&o, &e).unwrap().tag, Some(None));
        let none = super::original(&serde_json::json!({"tag": null}));
        let on = super::effective_with(&none, Some(true), None);
        assert_eq!(on.tag.as_deref(), Some(""));
    }

    #[test]
    fn input_is_clamped_to_four_characters() {
        assert_eq!(super::clamp_tag("ABCDE"), "ABCD");
        assert_eq!(super::clamp_tag("ÉTÉS!"), "ÉTÉS");
    }
}
