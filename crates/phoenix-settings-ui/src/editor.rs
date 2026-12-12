use std::path::PathBuf;

use gpui::{Entity, SharedString};
use gpui_component::input::{InputState, TextareaState};
use phoenix_backend::types::{presence::Profile, profile_editor::ProfilePatch};
use phoenix_model::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    pub theme: Option<(u32, u32)>,
}

pub fn diff(
    orig: &Draft,
    cur: &Draft,
    avatar: Option<Option<&str>>,
    banner: Option<Option<&str>>,
) -> ProfilePatch {
    let ch = |a: &String, b: &String| (a != b).then(|| b.clone());
    ProfilePatch {
        display_name: ch(&orig.name, &cur.name),
        pronouns: ch(&orig.pronouns, &cur.pronouns),
        bio: ch(&orig.bio, &cur.bio),
        avatar: avatar.map(|a| a.map(str::to_string)),
        banner: banner.map(|b| b.map(str::to_string)),
        theme_colors: if orig.theme != cur.theme {
            cur.theme
        } else {
            None
        },
    }
}

pub struct EditorState {
    pub scope: Option<Id>,
    pub modal: bool,
    pub collapsed: bool,
    pub slide: Option<std::time::Instant>,
    pub switcher_open: bool,
    pub notice_hidden: bool,
    pub tab: usize,
    pub profile: Option<Profile>,
    pub original: Draft,
    pub theme: Option<(u32, u32)>,
    pub palette: Option<u8>,
    pub name: Option<Entity<InputState>>,
    pub pronouns: Option<Entity<InputState>>,
    pub bio: Option<Entity<TextareaState>>,
    pub subs: Vec<gpui::Subscription>,
    pub avatar: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub avatar_cleared: bool,
    pub banner_cleared: bool,
    pub saving: bool,
    pub error: Option<SharedString>,
    pub rebuild: bool,
    pub generation: u32,
}

impl EditorState {
    pub fn new(scope: Option<Id>) -> Self {
        Self {
            scope,
            modal: false,
            collapsed: false,
            slide: None,
            switcher_open: false,
            notice_hidden: false,
            tab: 0,
            profile: None,
            original: Draft::default(),
            theme: None,
            palette: None,
            name: None,
            pronouns: None,
            bio: None,
            subs: Vec::new(),
            avatar: None,
            banner: None,
            avatar_cleared: false,
            banner_cleared: false,
            saving: false,
            error: None,
            rebuild: true,
            generation: 0,
        }
    }

    pub fn current(&self, cx: &gpui::App) -> Draft {
        Draft {
            name: self
                .name
                .as_ref()
                .map(|i| i.read(cx).value().to_string())
                .unwrap_or_else(|| self.original.name.clone()),
            pronouns: self
                .pronouns
                .as_ref()
                .map(|i| i.read(cx).value().to_string())
                .unwrap_or_else(|| self.original.pronouns.clone()),
            bio: self
                .bio
                .as_ref()
                .map(|i| i.read(cx).value().to_string())
                .unwrap_or_else(|| self.original.bio.clone()),
            theme: self.theme,
        }
    }

    pub fn dirty(&self, cx: &gpui::App) -> bool {
        self.avatar.is_some()
            || self.banner.is_some()
            || self.avatar_cleared
            || self.banner_cleared
            || self.current(cx) != self.original
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_only_sends_changed_fields() {
        let o = Draft {
            name: "Rox".into(),
            pronouns: "".into(),
            bio: "hi".into(),
            theme: None,
        };
        let mut c = o.clone();
        assert!(diff(&o, &c, None, None).is_empty());
        c.pronouns = "il/lui".into();
        c.theme = Some((1, 2));
        let p = diff(&o, &c, Some(Some("data:x")), None);
        assert_eq!(p.pronouns.as_deref(), Some("il/lui"));
        assert_eq!(p.display_name, None);
        assert_eq!(p.bio, None);
        assert_eq!(p.theme_colors, Some((1, 2)));
        assert_eq!(p.avatar, Some(Some("data:x".into())));
    }

    #[test]
    fn diff_sends_null_for_a_removed_image() {
        let o = Draft::default();
        let p = diff(&o, &o, Some(None), Some(None));
        assert_eq!(p.avatar, Some(None));
        assert_eq!(p.banner, Some(None));
        assert!(!p.is_empty());
    }
}
