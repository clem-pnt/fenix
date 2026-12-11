use std::cell::{Cell, RefCell};

use gpui::{
    AnyElement, Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Size, Styled,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use phoenix_model::{Id, Role};
use phoenix_theme::{c, generated::idx, tok, z};

use crate::roles::{RolesHost, role_dot};

pub const PICKER_W: f32 = 268.;
pub const ROW_H: f32 = 40.;
pub const VISIBLE_ROWS: usize = 5;
const FIELD_H: f32 = 40.;
const GAP: f32 = 8.;

struct Picker {
    guild: Id,
    user: Id,
    input: Entity<InputState>,
    _subs: [Subscription; 2],
}

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
    static ANCHOR: Cell<Option<(Bounds<Pixels>, Size<Pixels>)>> = const { Cell::new(None) };
}

pub fn is_open_for(user: Id) -> bool {
    PICKER.with_borrow(|p| p.as_ref().is_some_and(|p| p.user == user))
}

pub fn close() -> bool {
    PICKER.with_borrow_mut(|p| p.take().is_some())
}

pub fn note_anchor(b: Bounds<Pixels>, viewport: Size<Pixels>) {
    ANCHOR.with(|a| a.set(Some((b, viewport))));
}

pub fn fuzzy(needle: &str, hay: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|n| it.by_ref().any(|h| h == n))
}

pub fn assignable<H: RolesHost>(app: &H, guild: Id, user: Id) -> Vec<Role> {
    let have = app.member_role_ids(guild, user);
    let mut roles: Vec<Role> = app
        .guild_roles(guild)
        .map(|rs| {
            rs.iter()
                .filter(|r| {
                    r.id != guild
                        && !have.contains(&r.id)
                        && !r.connection
                        && grantable(app, guild, r)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    roles.sort_by(|a, b| {
        if crate::parts::sorts_before(guild, a, b) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    });
    roles
}

fn grantable<H: RolesHost>(app: &H, guild: Id, role: &Role) -> bool {
    if role.managed || !app.can_manage_roles(guild) {
        return false;
    }
    let me = app.me().id;
    if app
        .guilds()
        .iter()
        .any(|g| g.id == guild && g.owner == Some(me))
    {
        return true;
    }
    let mine = app.member_role_ids(guild, me);
    let guild_roles = app.guild_roles(guild).unwrap_or_default();
    let top = guild_roles
        .iter()
        .filter(|r| mine.contains(&r.id))
        .reduce(|b, r| {
            if crate::parts::sorts_before(guild, r, b) {
                r
            } else {
                b
            }
        });
    top.is_some_and(|t| crate::parts::sorts_before(guild, t, role))
}

pub fn matches(roles: Vec<Role>, query: &str) -> Vec<Role> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return roles;
    }
    roles
        .into_iter()
        .filter(|r| fuzzy(&q, &r.name.to_lowercase()))
        .collect()
}

pub fn open<H: RolesHost>(guild: Id, user: Id, window: &mut Window, cx: &mut Context<H>) {
    if is_open_for(user) {
        close();
        cx.notify();
        return;
    }
    let input = cx
        .new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("profile.role_search")));
    let observe = cx.observe(&input, |_, _, cx| cx.notify());
    let enter = cx.subscribe_in(
        &input,
        window,
        move |a: &mut H, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let q = input.read(cx).value().to_string();
                if let Some(r) = matches(assignable(a, guild, user), &q).into_iter().next() {
                    close();
                    a.add_profile_role(guild, user, &r, cx);
                }
            }
        },
    );
    input.update(cx, |i, cx| i.focus(window, cx));
    PICKER.with_borrow_mut(|p| {
        *p = Some(Picker {
            guild,
            user,
            input,
            _subs: [observe, enter],
        })
    });
    cx.notify();
}

pub fn height(rows: usize) -> f32 {
    2. + 16. + FIELD_H + 8. + ROW_H * rows.min(VISIBLE_ROWS) as f32
}

pub fn place(button: Bounds<Pixels>, viewport: Size<Pixels>, h: f32) -> (f32, f32) {
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let w = f32::from(z(PICKER_W));
    let h = f32::from(z(h));
    let gap = f32::from(z(GAP));
    let cx = f32::from(button.center().x);
    let x = (cx - w / 2.).min(vw - w - gap).max(gap);
    let below = f32::from(button.bottom()) + gap;
    let y = if below + h <= vh - gap {
        below
    } else {
        (f32::from(button.top()) - gap - h).max(gap)
    };
    (x, y)
}

pub fn render<H: RolesHost>(app: &H, user: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let (guild, input) = PICKER.with_borrow(|p| {
        p.as_ref()
            .filter(|p| p.user == user)
            .map(|p| (p.guild, p.input.clone()))
    })?;
    let (button, viewport) = ANCHOR.with(Cell::get)?;
    let query = input.read(cx).value().to_string();
    let hits = matches(assignable(app, guild, user), &query);
    let (x, y) = place(button, viewport, height(hits.len()));
    let rows: Vec<AnyElement> = hits
        .into_iter()
        .map(|r| {
            let role = r.clone();
            div()
                .id(("role-picker-row", r.id.0))
                .h(z(ROW_H))
                .flex_none()
                .flex()
                .items_center()
                .pl(z(8.))
                .pr(z(4.))
                .rounded(z(4.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                .on_click(cx.listener(move |a, _, _, cx| {
                    cx.stop_propagation();
                    close();
                    a.add_profile_role(guild, user, &role, cx);
                }))
                .child(
                    div()
                        .w(z(28.))
                        .h(z(32.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .child(role_dot(&r)),
                )
                .child(div().flex_1().min_w_0().truncate().child(r.name.clone()))
                .child(div().w(z(24.)).flex_none())
                .into_any_element()
        })
        .collect();
    let pop = div()
        .id("role-picker")
        .occlude()
        .w(z(PICKER_W))
        .p(z(8.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .on_mouse_down_out(cx.listener(|_, _, _, cx| {
            close();
            cx.notify();
        }))
        .on_key_down(cx.listener(|_, ev: &gpui::KeyDownEvent, _, cx| {
            if ev.keystroke.key == "escape" {
                cx.stop_propagation();
                close();
                cx.notify();
            }
        }))
        .child(
            div()
                .h(z(FIELD_H))
                .flex_none()
                .pl(z(12.))
                .pr(z(8.))
                .flex()
                .items_center()
                .rounded(z(8.))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .border_1()
                .border_color(c(tok(idx::INPUT_BORDER_ACTIVE)))
                .child(
                    Input::new(&input)
                        .appearance(false)
                        .bordered(false)
                        .px_0()
                        .text_size(z(16.)),
                ),
        )
        .child(
            div()
                .id("role-picker-list")
                .flex()
                .flex_col()
                .p(z(4.))
                .max_h(z(ROW_H * VISIBLE_ROWS as f32 + 8.))
                .overflow_y_scroll()
                .children(rows),
        );
    Some(
        phoenix_media::lru::deferred(
            gpui::anchored()
                .position(gpui::point(px(x), px(y)))
                .child(pop),
        )
        .with_priority(3)
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_subsequences_like_the_client() {
        assert!(fuzzy("mod", "moderator"));
        assert!(fuzzy("mdr", "moderator"));
        assert!(!fuzzy("rdm", "moderator"));
        assert!(fuzzy("", "x"));
    }

    #[test]
    fn opens_below_and_flips_above_near_the_bottom() {
        let vp = gpui::size(px(1280.), px(800.));
        let b = |y: f32| Bounds::new(gpui::point(px(600.), px(y)), gpui::size(px(24.), px(24.)));
        let h = height(5);
        let (x, y) = place(b(100.), vp, h);
        assert_eq!(x, 612. - f32::from(z(PICKER_W)) / 2.);
        assert_eq!(y, 132.);
        let (_, y) = place(b(700.), vp, h);
        assert_eq!(y, 700. - 8. - f32::from(z(h)));
    }

    #[test]
    fn list_shows_at_most_five_rows() {
        assert_eq!(height(9), height(5));
        assert_eq!(height(5), 2. + 16. + 40. + 8. + 200.);
    }
}
