pub mod a11y;
pub mod channel_dnd;
pub mod channel_list;
pub mod channel_row;
pub mod channel_row_parts;
pub mod dm_list;
pub mod favorites;
pub mod favorites_ops;
pub mod favorites_view;
pub mod guild_badge;
pub mod header_menu;
pub mod rail;
pub mod rail_dnd;
pub mod rail_host;
pub mod rail_model;
pub mod rail_view;
pub mod server_header;
pub mod sidebar_list;
pub mod sidebar_resize;
pub mod sidebar_rows;
pub mod sidebar_view;
pub mod switcher;
pub mod switcher_rank;
pub mod switcher_view;
pub mod thread_more;
pub mod user_panel;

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
