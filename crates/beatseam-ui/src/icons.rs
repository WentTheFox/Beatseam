//! MDI icon paths for the [`Icon`] enum, extracted from `@mdi/js` 7.4.47 (Pictogrammers Free license).

use beatseam_viewmodel::Icon;
pub use beatseam_viewmodel::icon_path as path;


/// Renders an icon to a small self-contained SVG document in the given colour (a `#rrggbb` string).
pub fn svg_bytes(icon: Icon, color: &str, size_px: f32) -> Vec<u8> {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"{size_px}\" height=\"{size_px}\" fill=\"{color}\"><path d=\"{}\"/></svg>",
        path(icon)
    )
    .into_bytes()
}
