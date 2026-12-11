pub fn keep_hidden_muted_category(
    followed_by_channel: bool,
    collapsed: bool,
    children_muted: &[bool],
) -> bool {
    followed_by_channel
        || children_muted.is_empty()
        || (collapsed && children_muted.iter().any(|m| !m))
}
