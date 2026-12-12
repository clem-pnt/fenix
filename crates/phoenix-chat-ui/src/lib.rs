pub mod actions;
pub mod announce;
pub mod announce_view;
pub mod attach;
pub mod autocomplete;
pub mod autocomplete_flow;
pub mod autocomplete_state;
pub mod autocomplete_view;
pub mod automod;
pub mod automod_view;
pub mod avatar_color;
pub mod bars;

pub mod burst_tip;
pub mod channel_unread_bar;
pub mod command_msg;
pub mod components_state;
pub mod components_view;
pub mod composer;
pub mod composer_bars;
pub mod composer_input;
pub mod composer_view;
pub mod confirm;
pub mod detached;
pub mod drop_zone;
pub mod embed;
pub mod embed_rules;
pub mod emoji_popout;
pub mod favorites;
pub mod files;
pub mod format_bar;
pub mod forward;
pub mod header;
pub mod history;
pub mod history_cache;
pub mod host;
pub mod icons;
pub mod interaction_modal;
pub mod intro;
pub mod invite_cards;
pub mod invite_embed;
pub mod invite_kit;
pub mod locale_inputs;
pub mod media_actions;
pub mod mention;
pub mod menu_targets;
pub mod message_bits;
pub mod message_components;
pub mod message_ext;
pub mod message_menu;
pub mod message_view;
pub mod mosaic;
pub mod page_scroll;
pub mod panels;
pub mod panels_view;
pub mod pending;
pub mod plaintext;
pub mod poll_view;
pub mod popout_host;
pub mod reaction_emoji;
pub mod reactions;
pub mod reply;
pub mod rich_body;
pub mod rich_emoji;
pub mod rich_input;
pub mod rich_text_view;
pub mod row;
pub mod rows;
pub mod safety_notice;
pub mod scheduled;
pub mod scheduled_view;
pub mod selection;
pub mod skeleton;
pub mod slash;
pub mod slash_state;
pub mod slash_view;
pub mod spoiler;
pub mod state;
pub mod sticker_popout;
pub mod summaries;
pub mod system;
pub mod system_view;
pub mod text_commands;
pub mod text_runs;
pub mod thread_chip;
pub mod thread_panel;
pub mod toolbar;
pub mod upload_preview;
pub mod uploads;
pub mod video_player;
pub mod voice_message;
pub mod voice_msg_view;
pub mod wave;
pub mod welcome;

pub fn tk(i: usize) -> gpui::Hsla {
    phoenix_theme::c(phoenix_theme::tok(i))
}

pub fn frac_in(b: gpui::Bounds<gpui::Pixels>, x: gpui::Pixels) -> f32 {
    (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.)
}

#[cfg(all(test, target_os = "linux"))]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_i18n::use_test_defaults();
    }
    arm_before_main
};

/// `12345` -> `12 345`, with narrow no-break spaces between thousands.
pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}
