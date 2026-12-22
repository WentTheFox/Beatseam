//! The always-visible bottom mini player bar.

use beatseam_viewmodel::{Action, AppViewModel};
use gpui::{AnyElement, IntoElement, Role, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, click_action, icon_button};
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_mini_player<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mini = &model.mini_player;
    let disabled = mini.disabled;
    div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(palette.border)
        .bg(palette.bg)
        .child(
            div()
                .w_full()
                .h(px(2.0))
                .bg(palette.text_alpha(0.25))
                .child(div().h(px(2.0)).w(gpui::relative(mini.progress.clamp(0.0, 1.0))).bg(palette.accent)),
        )
        .child(
            div()
                .w_full()
                .max_w(px(mini.max_width))
                .mx_auto()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(8.0))
                .child(
                    div()
                        .id("mini-info")
                        .role(Role::Button)
                        .aria_label(format!("Now playing: {}", mini.title))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .cursor_pointer()
                        .on_click(click_action(weak, mini.open_now_playing.clone()))
                        .child(cover_art(mini.art_uri.as_deref(), 40.0, false, palette))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w(px(0.0))
                                .flex_shrink(1.0)
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(18.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(palette.text)
                                        .truncate()
                                        .child(mini.title.clone()),
                                )
                                .when_some(mini.artist.clone(), |d, artist| {
                                    d.child(
                                        div()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .text_color(palette.subtle)
                                            .truncate()
                                            .child(artist),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .flex_none()
                        .when(disabled, |d| d.opacity(0.4))
                        .child(icon_element(mini.volume_icon, palette.text, 18.0))
                        .child(icon_button(
                            weak,
                            "mini-prev",
                            &mini.previous.label,
                            beatseam_viewmodel::Icon::SkipPrevious,
                            Some(mini.previous.action.clone()),
                            mini.previous.enabled,
                            palette,
                            22.0,
                            None,
                        ))
                        .child(icon_button(
                            weak,
                            "mini-play-pause",
                            &mini.play_pause.label,
                            if mini.is_playing { beatseam_viewmodel::Icon::Pause } else { beatseam_viewmodel::Icon::Play },
                            Some(mini.play_pause.action.clone()),
                            mini.play_pause.enabled,
                            palette,
                            26.0,
                            None,
                        ))
                        .child(icon_button(
                            weak,
                            "mini-next",
                            &mini.next.label,
                            beatseam_viewmodel::Icon::SkipNext,
                            Some(mini.next.action.clone()),
                            mini.next.enabled,
                            palette,
                            22.0,
                            None,
                        )),
                ),
        )
        .into_any_element()
}

#[allow(dead_code)]
fn _action(_: Action) {}
