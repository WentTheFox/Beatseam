//! The startup restoring checklist.

use beatseam_viewmodel::{AppViewModel, RestoringModel, StepVisualState};
use gpui::{AnyElement, IntoElement, div, prelude::*, px};

use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_restoring(model: &AppViewModel, palette: &Palette) -> AnyElement {
    let Some(restoring) = &model.restoring else {
        return div().into_any_element();
    };
    render_restoring_screen(restoring, palette)
}

fn render_restoring_screen(restoring: &RestoringModel, palette: &Palette) -> AnyElement {
    let mut rows = Vec::new();
    for step in &restoring.steps {
        let (icon, color) = match step.state {
            StepVisualState::Done => (beatseam_viewmodel::Icon::Check, palette.accent),
            StepVisualState::Current => (beatseam_viewmodel::Icon::ProgressClock, palette.text),
            StepVisualState::Pending => (beatseam_viewmodel::Icon::ProgressClock, palette.text_alpha(0.35)),
        };
        rows.push(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(icon_element(icon, color, 18.0))
                .child(
                    div()
                        .text_color(if step.state == StepVisualState::Pending { palette.text_alpha(0.45) } else { palette.text })
                        .text_size(px(15.0))
                        .line_height(px(21.0))
                        .child(step.label),
                )
                .into_any_element(),
        );
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .bg(palette.bg)
        .child(
            div()
                .w_full()
                .max_w(px(beatseam_viewmodel::tokens::spacing::MAX_CONTENT_WIDTH))
                .px(px(24.0))
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(
                    div()
                        
                        .text_size(px(beatseam_viewmodel::tokens::font::XXL))
                        .line_height(px(beatseam_viewmodel::tokens::line_height::DISPLAY))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(palette.text)
                        .child(restoring.app_title),
                )
                .child(div().flex().flex_col().gap(px(10.0)).children(rows)),
        )
        .into_any_element()
}
