//! GPUI desktop views rendering the shared `beatseam-viewmodel` screens. No business logic lives here: every
//! screen receives derived view-model data and dispatches canonical actions back to a [`UiHost`].

pub mod app_view;
pub mod icons;
pub mod screens;
pub mod slider;
pub mod text_input;
pub mod theme;
pub mod widgets;

pub use app_view::{BeatseamAppView, UiHost};
pub use slider::Slider;
pub use text_input::TextInput;
