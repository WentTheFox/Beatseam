//! The notification bell badge and its drop-down panel.

use beatseam_viewmodel::{Action, AppViewModel, Icon, NotificationBellModel, NotificationsModel};
use gpui::{AnyElement, IntoElement, Role, Rgba, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, icon_button};
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_bell<H: UiHost + 'static>(
    bell: &NotificationBellModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let badge = bell.badge_text.clone();
    let badge_color = if bell.badge_color == beatseam_viewmodel::tokens::ERROR { palette.error } else { palette.muted_badge };
    let mut button = div()
        .id("notification-bell")
        .role(Role::Button)
        .aria_label(bell.label.to_owned())
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.0))
        .rounded(px(8.0))
        .cursor_pointer()
        .relative()
        .child(icon_element(bell.icon, palette.text, 20.0));
    if let Some(text) = badge {
        button = button.child(
            div()
                .absolute()
                .top(px(2.0))
                .right(px(0.0))
                .min_w(px(14.0))
                .h(px(14.0))
                .px(px(3.0))
                .rounded(px(7.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(badge_color)
                .text_color(gpui::white())
                .text_size(px(9.0))
                .line_height(px(12.0))
                .font_weight(gpui::FontWeight::BOLD)
                .child(text),
        );
    }
    button.on_click(crate::app_view::click_bell(weak)).into_any_element()
}

pub(crate) fn render_notifications_panel<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let notifications = &model.notifications;
    render_panel(notifications, palette, weak)
}

fn render_panel<H: UiHost + 'static>(
    model: &NotificationsModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mut rows = Vec::new();
    if model.rows.is_empty() {
        rows.push(
            div()
                .py(px(18.0))
                .text_center()
                .text_color(palette.text_alpha(0.6))
                .child(model.empty_message)
                .into_any_element(),
        );
    }
    for row in &model.rows {
        let icon_color = if row.is_error { palette.error } else { palette.text_alpha(0.75) };
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .flex_1()
            .min_w(px(0.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(18.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette.text)
                    .child(row.title.clone()),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(palette.text_alpha(0.6))
                    .child(row.meta_label.clone()),
            );
        if let Some(detail) = &row.detail {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(palette.text_alpha(0.7))
                    .child(detail.clone()),
            );
        }
        if row.show_progress_bar {
            let width = row.progress_bar_width_percent.unwrap_or(0);
            body = body.child(
                div().w_full().h(px(4.0)).rounded(px(2.0)).bg(palette.text_alpha(0.15)).child(
                    div()
                        .h(px(4.0))
                        .w(gpui::relative((width as f32 / 100.0).clamp(0.0, 1.0)))
                        .rounded(px(2.0))
                        .bg(palette.accent),
                ),
            );
        }
        let mut row_el = div()
            .id(format!("notification-{}", row.id))
            .role(Role::ListItem)
            .aria_label(row.title.clone())
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(palette.border)
            .child(icon_element(row.icon, icon_color, 18.0))
            .child(body);
        let mut actions: Vec<AnyElement> = Vec::new();
        if let Some(action) = &row.action {
            actions.push(button(
                weak,
                format!("notification-action-{}", row.id),
                &action.label,
                None,
                Some(action.action.clone()),
                action.enabled,
                palette,
                false,
            ));
        }
        actions.push(icon_button(
            weak,
            format!("notification-dismiss-{}", row.id),
            &row.dismiss.label,
            Icon::Close,
            Some(row.dismiss.action.clone()),
            row.dismiss.enabled,
            palette,
            14.0,
            Some(palette.text_alpha(0.6)),
        ));
        if !actions.is_empty() {
            row_el = row_el.child(div().flex().flex_row().items_center().gap(px(4.0)).children(actions));
        }
        rows.push(row_el.into_any_element());
    }

    div()
        .absolute()
        .top(px(56.0))
        .right(px(16.0))
        .w(px(360.0))
        .max_h(px(460.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(palette.border)
        .bg(palette.bg)
        .overflow_hidden()
        .flex()
        .flex_col()
        .shadow_lg()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(palette.border)
                .child(
                    div()
                        
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_size(px(15.0))
                        .child(model.panel_title),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(button(
                            weak,
                            "notifications-clear",
                            &model.clear_all.label,
                            None,
                            Some(model.clear_all.action.clone()),
                            model.clear_all.enabled,
                            palette,
                            false,
                        ))
                        .child(icon_button(
                            weak,
                            "notifications-close",
                            &model.close.label,
                            Icon::Close,
                            Some(model.close.action.clone()),
                            model.close.enabled,
                            palette,
                            16.0,
                            None,
                        )),
                ),
        )
        .child(div().id("notifications-list").role(Role::List).aria_label("Notifications").overflow_y_scroll().children(rows))
        .into_any_element()
}

#[allow(dead_code)]
fn _unused(_: Action, _: Rgba) {}
