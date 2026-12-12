pub(super) fn init(_: &std::path::Path) {}

pub fn ember() -> std::sync::Arc<gpui::Image> {
    static IMAGE: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    IMAGE
        .get_or_init(|| {
            std::sync::Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Svg,
                include_bytes!("../../assets/art/ember.svg").to_vec(),
            ))
        })
        .clone()
}
