pub use phoenix_text::fonts::*;

pub fn name_text(
    text: gpui::SharedString,
    user: Option<&crate::model::User>,
    size: f32,
) -> gpui::AnyElement {
    name_text_moving(text, user, size, Motion::Still)
}

fn name_text_moving(
    text: gpui::SharedString,
    user: Option<&crate::model::User>,
    size: f32,
    motion: Motion,
) -> gpui::AnyElement {
    let fill = name_style(user).and_then(|(_, effect, colors)| dns_fill(*effect, colors, &text));
    paint_name(text, size, fill, motion)
}

pub fn role_name_text(
    text: gpui::SharedString,
    user: Option<&crate::model::User>,
    size: f32,
    in_guild: bool,
    gradient: Option<[u32; 3]>,
    show_effect: bool,
) -> gpui::AnyElement {
    role_name_text_moving(
        text,
        user,
        size,
        in_guild,
        gradient,
        show_effect,
        Motion::Still,
    )
}

pub fn role_name_text_moving(
    text: gpui::SharedString,
    user: Option<&crate::model::User>,
    size: f32,
    in_guild: bool,
    gradient: Option<[u32; 3]>,
    show_effect: bool,
    motion: Motion,
) -> gpui::AnyElement {
    if in_guild {
        name_text_with_motion(text, user, size, gradient, motion)
    } else if show_effect {
        name_text_moving(text, user, size, motion)
    } else {
        paint_name(text, size, None, Motion::Still)
    }
}

pub fn name_text_with(
    text: gpui::SharedString,
    user: Option<&crate::model::User>,
    size: f32,
    stops: Option<[u32; 3]>,
) -> gpui::AnyElement {
    name_text_with_motion(text, user, size, stops, Motion::Still)
}

pub fn name_text_with_motion(
    text: gpui::SharedString,
    _user: Option<&crate::model::User>,
    size: f32,
    stops: Option<[u32; 3]>,
    motion: Motion,
) -> gpui::AnyElement {
    let dim = crate::theme::is_light();
    let fill = stops.map(|s| {
        role_fill(
            s.map(|c| if dim { dim_gradient_stop(c) } else { c }),
            crate::theme::z(100.),
        )
    });
    paint_name(text, size, fill, motion)
}

fn paint_name(
    text: gpui::SharedString,
    size: f32,
    fill: Option<name_paint::NameFill>,
    motion: Motion,
) -> gpui::AnyElement {
    use gpui::IntoElement;
    if fill.is_none() {
        return crate::ui::emoji_text::label(text, size);
    }
    name_paint::NameText::new(text, gpui::px(0.), fill)
        .motion(motion)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn ui_text_never_names_a_font_directly() {
        fn walk(d: &Path, bad: &mut Vec<String>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if !p.ends_with("fonts") {
                        walk(&p, bad);
                    }
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let src = std::fs::read_to_string(&p).unwrap_or_default();
                let src = src.split("#[cfg(test)]").next().unwrap_or("");
                for (i, l) in src.lines().enumerate() {
                    if l.contains(".font_family(\"") || l.contains("gpui::font(\"") {
                        bad.push(format!("{}:{}", p.display(), i + 1));
                    }
                }
            }
        }
        let mut bad = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut bad);
        assert!(
            bad.is_empty(),
            "use fonts::ui_family / mono_family / display_family: {bad:?}"
        );
        let tip = include_str!("../../phoenix-ui-kit/src/tooltip.rs");
        assert!(
            tip.contains("phoenix_text::fonts::ui_root(div())"),
            "window-level tooltips are laid out outside the app root"
        );
        let popout = include_str!("../../phoenix-voice-ui/src/call_popout.rs");
        assert!(
            popout.contains("phoenix_text::fonts::ui_root(div())"),
            "the call popout is its own window"
        );
    }
}
