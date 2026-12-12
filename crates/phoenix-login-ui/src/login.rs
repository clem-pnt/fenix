use gpui::{
    AnyElement, App, Context, Entity, Focusable, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px, rgba,
};
use gpui_component::input::{Input, InputState};

pub use phoenix_modals_ui::fields::field_label;
use phoenix_theme::{Palette, c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::host::{LoginAction, LoginHost};

pub fn toggle_token<H: LoginHost>(a: &mut H, cx: &mut Context<H>) {
    let l = a.login_mut();
    l.with_token = !l.with_token;
    l.mfa_step = false;
    l.error = None;
    cx.notify();
}

const CARD_W: f32 = 784.;

pub fn label(text: SharedString) -> gpui::Div {
    div()
        .mb(z(8.))
        .flex()
        .items_start()
        .text_size(z(16.))
        .line_height(z(20.))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(text),
        )
        .child(
            div()
                .ml(z(4.))
                .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                .child("*"),
        )
}

pub fn error_line(error: Option<&str>) -> Option<impl IntoElement> {
    error.map(|e| {
        div()
            .w_full()
            .min_w_0()
            .mt(z(4.))
            .flex()
            .items_start()
            .gap(z(4.))
            .child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("settings/circle-error"))
                    .flex_none()
                    .mt(z(2.))
                    .size(z(12.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child(SharedString::from(e.to_owned())),
            )
    })
}

pub fn field(
    state: &Entity<InputState>,
    h: f32,
    pad: f32,
    error: bool,
    trailing: Option<AnyElement>,
    window: &Window,
    cx: &App,
) -> gpui::Div {
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    let border = if error {
        idx::INPUT_BORDER_ERROR_DEFAULT
    } else if focused {
        idx::INPUT_BORDER_ACTIVE
    } else {
        idx::INPUT_BORDER_DEFAULT
    };
    div()
        .h(z(h))
        .pl(z(pad))
        .pr(z(if trailing.is_some() { 4. } else { pad }))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(border)))
        .when(focused || error, |d| d.border_2())
        .when(!error && !focused, |d| {
            d.hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        })
        .bg(c(tok(if error {
            idx::INPUT_BACKGROUND_ERROR_DEFAULT
        } else {
            idx::INPUT_BACKGROUND_DEFAULT
        })))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(16.))
        .text_color(c(tok(if error {
            idx::INPUT_TEXT_ERROR_DEFAULT
        } else {
            idx::INPUT_TEXT_DEFAULT
        })))
        .child(
            div().flex_1().min_w_0().child(
                Input::new(state)
                    .appearance(false)
                    .bordered(false)
                    .px_0()
                    .py_0()
                    .text_size(z(16.))
                    .line_height(z(20.)),
            ),
        )
        .children(trailing)
}

pub fn text_link(id: &'static str, text: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_LINK)))
        .cursor_pointer()
        .hover(|s| s.underline())
        .child(text)
}

pub(crate) fn backdrop() -> gpui::Div {
    div()
        .relative()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(c(0x3A0D2E), 0.),
            gpui::linear_color_stop(c(0xD4483A), 1.),
        ))
        .child(
            div()
                .absolute()
                .top(z(44.))
                .left(z(48.))
                .flex()
                .items_center()
                .gap(z(10.))
                .child(
                    gpui::svg()
                        .path("fenix-logo.svg")
                        .size(z(32.))
                        .text_color(gpui::white()),
                )
                .child(
                    div()
                        .text_size(z(22.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::white())
                        .child("Fenix"),
                )
                .tag(|| "login-logo".into()),
        )
}

pub fn reveal_button<H: LoginHost>(revealed: bool, cx: &mut Context<H>) -> AnyElement {
    div()
        .id("login-reveal")
        .tag(|| "login-reveal".into())
        .size(z(32.))
        .flex_none()
        .rounded(z(4.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .on_click(cx.listener(|a, _, w, cx| {
            let ui = a.login_ui_mut();
            ui.reveal_password = !ui.reveal_password;
            let masked = !ui.reveal_password;
            a.login()
                .password
                .update(cx, |s, cx| s.set_masked(masked, w, cx));
            cx.notify();
        }))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path(if revealed {
                    "eye-slash"
                } else {
                    "eye"
                }))
                .size(z(16.))
                .text_color(c(tok(idx::TEXT_STRONG))),
        )
        .into_any_element()
}

pub fn render<H: LoginHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if let Some(form) = app.login_ui().register.as_ref()
        && !app.login().with_token
    {
        return backdrop()
            .child(crate::register::render(form, window, cx))
            .into_any_element();
    }
    if app.login().mfa_step && !app.login().with_token {
        return backdrop()
            .child(crate::mfa::render(app, window, cx))
            .into_any_element();
    }
    if let Some(status) = app.login().account
        && !app.login().with_token
    {
        return match status {
            phoenix_backend::backend::AccountStatus::PhoneAuthorization => backdrop()
                .child(crate::gate::phone_form(app, window, cx))
                .into_any_element(),
            phoenix_backend::backend::AccountStatus::Suspended => {
                crate::gate::suspended_page(app, cx)
            }
            _ => backdrop()
                .child(account_status(app, status, cx))
                .into_any_element(),
        };
    }
    let err: Option<&str> = app.login().error.as_ref().map(AsRef::<str>::as_ref);
    let (err_login, err_password) =
        match err.and_then(phoenix_backend::backend::BackendError::field_errors) {
            Some(fields) => fields,
            None => (err, err),
        };
    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(phoenix_i18n::t!("login.welcome"))
                .tag(|| "login-title".into()),
        )
        .child(
            div()
                .mt(z(8.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(if app.login().with_token {
                    phoenix_i18n::t!("login.paste_token")
                } else {
                    phoenix_i18n::t!("login.excited")
                })
                .tag(|| "login-subtitle".into()),
        );
    let server = div()
        .mb(z(20.))
        .flex()
        .flex_col()
        .child(label(phoenix_i18n::t!("login.server")).tag(|| "login-server-label".into()))
        .child(
            field(&app.login().server, 44., 10., false, None, window, cx)
                .tag(|| "login-server".into()),
        )
        .child(
            div()
                .mt(z(8.))
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::t!("login.server_hint")),
        );
    let fields = if app.login().with_token {
        div()
            .flex()
            .flex_col()
            .mb(z(20.))
            .child(label(phoenix_i18n::t!("login.token")))
            .child(field(
                &app.login().token,
                44.,
                10.,
                err.is_some(),
                None,
                window,
                cx,
            ))
            .children(error_line(err))
            .child(
                div()
                    .mt(z(8.))
                    .text_size(z(12.))
                    .line_height(z(16.))
                    .text_color(c(tok(idx::TEXT_MUTED)))
                    .child(phoenix_i18n::t!("login.token_note")),
            )
    } else {
        let reveal = reveal_button(app.login_ui().reveal_password, cx);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(z(20.))
                    .flex()
                    .flex_col()
                    .child(
                        label(phoenix_i18n::t!("login.handle")).tag(|| "login-email-label".into()),
                    )
                    .child(
                        field(
                            &app.login().email,
                            44.,
                            10.,
                            err_login.is_some(),
                            None,
                            window,
                            cx,
                        )
                        .tag(|| "login-email".into()),
                    )
                    .children(error_line(err_login)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        label(phoenix_i18n::t!("login.password"))
                            .tag(|| "login-password-label".into()),
                    )
                    .child(
                        field(
                            &app.login().password,
                            40.,
                            12.,
                            err_password.is_some(),
                            Some(reveal),
                            window,
                            cx,
                        )
                        .tag(|| "login-password".into()),
                    )
                    .children(error_line(err_password)),
            )
            .child(
                div().mt(z(4.)).mb(z(20.)).flex().child(
                    text_link("login-forgot", phoenix_i18n::t!("login.forgot"))
                        .tag(|| "login-forgot".into()),
                ),
            )
    };
    let submit = div()
        .id("login-btn")
        .tag(|| "login-btn".into())
        .mb(z(8.))
        .h(z(40.))
        .rounded(z(8.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .bg(c(Palette::BLURPLE))
        .hover(|s| s.bg(c(0x4752C4)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Submit, w, cx)))
        .child(if app.login().busy {
            SharedString::from("…")
        } else {
            phoenix_i18n::t!("login.login")
        });
    let footer = div()
        .mt(z(4.))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::t!("login.need_account"))
                .tag(|| "login-need-account".into()),
        )
        .child(
            text_link("login-register", phoenix_i18n::t!("login.register"))
                .tag(|| "login-register".into())
                .on_click(cx.listener(|a, _, w, cx| {
                    a.login_action(
                        LoginAction::Register(crate::register::RegisterAction::Open),
                        w,
                        cx,
                    )
                })),
        );
    let toggle = text_link(
        "toggle-token",
        if app.login().with_token {
            phoenix_i18n::t!("login.with_email")
        } else {
            phoenix_i18n::t!("login.with_token")
        },
    )
    .mt(z(4.))
    .on_click(cx.listener(|a, _, _, cx| toggle_token(a, cx)));
    let show_toggle = app.login().with_token;
    let form = div()
        .tag(|| "login-form".into())
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .justify_center()
        .child(header)
        .child(
            div()
                .w_full()
                .min_w_0()
                .mt(z(20.))
                .flex()
                .flex_col()
                .child(server)
                .child(fields)
                .child(submit)
                .child(footer)
                .when(show_toggle, |d| d.child(div().flex().child(toggle))),
        );

    backdrop()
        .child(
            div()
                .tag(|| "login-card".into())
                .w(z(CARD_W))
                .max_w_full()
                .p(z(32.))
                .rounded(z(8.))
                .bg(c(tok(idx::MODAL_BACKGROUND)))
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.2),
                    offset: gpui::point(px(0.), z(2.)),
                    blur_radius: z(10.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .flex()
                .items_center()
                .gap(z(64.))
                .child(form),
        )
        .into_any_element()
}

pub fn card() -> gpui::Div {
    div()
        .rounded(z(8.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.2),
            offset: gpui::point(px(0.), z(2.)),
            blur_radius: z(10.),
            spread_radius: px(0.),
            inset: false,
        }])
}

pub fn account_status<H: LoginHost>(
    app: &H,
    status: phoenix_backend::backend::AccountStatus,
    cx: &mut Context<H>,
) -> AnyElement {
    let disabled = status == phoenix_backend::backend::AccountStatus::Disabled;
    let (title, body) = if disabled {
        (
            phoenix_i18n::t!("login.account.disabled_title"),
            phoenix_i18n::t!("login.account.disabled_body"),
        )
    } else {
        (
            phoenix_i18n::t!("login.account.deletion_title"),
            phoenix_i18n::t!("login.account.deletion_body"),
        )
    };
    let button = div()
        .id("login-account-return")
        .w_full()
        .h(z(40.))
        .rounded(z(8.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .bg(c(Palette::BLURPLE))
        .hover(|s| s.bg(c(0x4752C4)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::ReturnToLogin, w, cx)))
        .child(phoenix_i18n::t!("login.account.return"));
    let restore = div()
        .mt(z(4.))
        .flex()
        .items_center()
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_MUTED)))
                .child(phoenix_i18n::t!("login.account.change_mind")),
        )
        .child(
            text_link(
                "login-account-restore",
                if app.login().busy {
                    SharedString::from("…")
                } else {
                    phoenix_i18n::t!("login.account.restore")
                },
            )
            .on_click(
                cx.listener(|a, _, w, cx| a.login_action(LoginAction::RestoreAccount, w, cx)),
            ),
        );
    card()
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(title),
        )
        .child(
            div()
                .mb(z(20.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .text_center()
                .child(body),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(button)
                .child(restore),
        )
        .into_any_element()
}
