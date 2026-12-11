use gpui::{AnyElement, Context, Pixels, Point, Window};

use crate::app::PhoenixApp;
pub use phoenix_shop_ui::host::QuestHost;
pub use phoenix_shop_ui::quests::*;

impl QuestHost for PhoenixApp {
    fn run_quest_cta(&mut self, cta: &Cta, cx: &mut Context<Self>) {
        match cta {
            Cta::Enroll(id) => self.quest_enroll(*id, QUEST_HOME_DESKTOP, cx),
            Cta::Open(url) => cx.open_url(url),
            Cta::Preview(l) => self.stub(l, cx),
            Cta::Video { quest: id, enroll } => {
                if *enroll {
                    self.quest_enroll(*id, QUEST_HOME_DESKTOP, cx);
                }
                if let Some(q) = quest(*id) {
                    self.open_quest_video(q, cx);
                }
            }
        }
    }

    fn open_quest_menu(quest: Quest, at: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(
            crate::ui::extra_menus::Target::QuestMore(Box::new(quest)),
            at,
            window,
        );
    }

    fn verified_check_badge() -> AnyElement {
        crate::ui::discovery::verified_check_badge()
    }

    fn quest_enroll(&mut self, id: u64, location: u8, cx: &mut Context<Self>) {
        self.blocked_write(
            crate::actions::guard::GuardedWrite::quest_enroll(id, location),
            cx,
        );
    }

    fn quest_claim(&mut self, id: u64, location: u8, cx: &mut Context<Self>) {
        self.blocked_write(
            crate::actions::guard::GuardedWrite::quest_claim(id, location),
            cx,
        );
    }

    fn quest_video_progress(&mut self, id: u64, progress: f64, cx: &mut Context<Self>) {
        self.blocked_write(
            crate::actions::guard::GuardedWrite::quest_video_progress(id, progress),
            cx,
        );
    }

    fn open_quest_bar_menu(quest: Quest, at: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(
            crate::ui::extra_menus::Target::QuestBarMore(Box::new(quest)),
            at,
            window,
        );
    }

    fn quest_bar_menu_open() -> bool {
        matches!(
            crate::ui::extra_menus::opened(),
            Some(crate::ui::extra_menus::Target::QuestBarMore(_))
        )
    }

    fn close_quest_modal() {
        crate::actions::close_modal();
    }
}
