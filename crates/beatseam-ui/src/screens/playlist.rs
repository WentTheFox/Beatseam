//! The playlist pane: back/title header, search box, toolbar and the track rows.

use beatseam_viewmodel::{AppViewModel, Icon, PlaylistScreenModel};
use gpui::{AnyElement, Entity, IntoElement, Role, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action, icon_button};
use crate::text_input::TextInput;
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_playlist_pane<H: UiHost + 'static>(
    playlist: &PlaylistScreenModel,
    model: &AppViewModel,
    palette: &Palette,
    search_input: &Entity<TextInput>,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mut column: Vec<AnyElement> = Vec::new();
    column.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .px(px(16.0))
            .py(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .min_w(px(0.0))
                    .flex_1()
                    .child(icon_button(
                        weak,
                        "playlist-back",
                        &playlist.back.label,
                        Icon::Back,
                        Some(playlist.back.action.clone()),
                        playlist.back.enabled,
                        palette,
                        20.0,
                        None,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    
                                    .text_size(px(19.0))
                                    .line_height(px(24.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .truncate()
                                    .child(playlist.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.text_alpha(0.6))
                                    .child(format!("{} - {} track(s)", playlist.root_name, playlist.track_count)),
                            ),
                    ),
            )
            .child(super::header::render_header_actions(model, palette, weak))
            .into_any_element(),
    );

    // The margin is the outer element's padding: a full-width box with margins of its own overflows the pane.
    column.push(
        div()
            .w_full()
            .px(px(16.0))
            .child(
                div()
                    .w_full()
                    .h(px(38.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.surface)
                    .flex()
                    .items_center()
                    .child(search_input.clone()),
            )
            .into_any_element(),
    );

    let mut toolbar: Vec<AnyElement> = Vec::new();
    for control in playlist.track_list.toolbar.iter().chain(playlist.toolbar_extra.iter()) {
        toolbar.push(button(
            weak,
            format!("toolbar-{}", control.label),
            &control.label,
            control.icon,
            Some(control.action.clone()),
            control.enabled,
            palette,
            false,
        ));
    }
    if let Some(label) = &playlist.track_list.selected_count_label {
        toolbar.push(
            div()
                .flex()
                .items_center()
                .h(px(34.0))
                .px(px(8.0))
                .text_color(palette.text_alpha(0.7))
                .child(label.clone())
                .into_any_element(),
        );
    }
    if !toolbar.is_empty() {
        column.push(
            div()
                .w_full()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .px(px(16.0))
                .pt(px(10.0))
                .children(toolbar)
                .into_any_element(),
        );
    }
    if let Some(notice) = &playlist.notice {
        column.push(
            div()
                .px(px(16.0))
                .pt(px(10.0))
                .text_color(palette.text_alpha(0.7))
                .child(notice.clone())
                .into_any_element(),
        );
    }

    let mut rows: Vec<AnyElement> = Vec::new();
    for (index, row) in playlist.track_list.rows.iter().enumerate() {
        let bg = if row.is_selected {
            palette.accent.alpha(0.22)
        } else if row.is_current {
            palette.accent.alpha(0.14)
        } else if index % 2 == 1 {
            palette.surface
        } else {
            palette.bg
        };
        let mut indicators: Vec<AnyElement> = Vec::new();
        if row.is_loading {
            indicators.push(icon_element(Icon::ProgressClock, palette.accent, 16.0));
        } else if row.is_playing {
            indicators.push(icon_element(Icon::Play, palette.accent, 16.0));
        } else if row.is_current {
            indicators.push(icon_element(Icon::MusicNote, palette.accent, 16.0));
        }
        if row.has_lyrics {
            indicators.push(icon_element(Icon::Subtitles, palette.text_alpha(0.55), 15.0));
        }
        if row.offline_available {
            indicators.push(icon_element(Icon::Download, palette.text_alpha(0.55), 15.0));
        }
        if row.is_missing {
            indicators.push(icon_element(Icon::Alert, palette.error, 16.0));
        }
        if row.is_selected {
            indicators.push(icon_element(Icon::Check, palette.accent, 16.0));
        }
        let mut row_el = div()
            .id(format!("track-{index}-{}", row.file_id))
            .role(Role::ListItem)
            .aria_label(row.title.clone())
            .aria_selected(row.is_current)
            .w_full()
            .h(px(beatseam_viewmodel::tokens::control::TRACK_ROW_HEIGHT))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .bg(bg)
            .cursor_pointer()
            .on_click(click_action(weak, row.primary_action.clone()))
            .child(cover_art(row.art_uri.as_deref(), 40.0, false, palette))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(18.0))
                            .font_weight(if row.is_current { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                            .text_color(if row.is_missing { palette.text_alpha(0.5) } else { palette.text })
                            .truncate()
                            .child(row.title.clone()),
                    )
                    .when_some(row.subtitle.clone(), |d, subtitle| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(palette.text_alpha(0.6))
                                .truncate()
                                .child(subtitle),
                        )
                    }),
            );
        if !indicators.is_empty() {
            row_el = row_el.child(div().flex().flex_row().items_center().gap(px(4.0)).flex_none().children(indicators));
        }
        if let Some(duration) = &row.duration_label {
            row_el = row_el.child(
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(palette.text_alpha(0.6))
                    .child(duration.clone()),
            );
        }
        let mut row_actions: Vec<AnyElement> = Vec::new();
        if let Some(before) = &row.insert_before {
            row_actions.push(icon_button(
                weak,
                format!("insert-before-{index}-{}", row.file_id),
                &before.label,
                Icon::ChevronUp,
                Some(before.action.clone()),
                before.enabled,
                palette,
                16.0,
                None,
            ));
        }
        if let Some(add) = &row.add_to_playlist {
            row_actions.push(icon_button(
                weak,
                format!("add-to-playlist-{index}-{}", row.file_id),
                &add.label,
                Icon::PlaylistPlus,
                Some(add.action.clone()),
                add.enabled,
                palette,
                16.0,
                None,
            ));
        }
        if let Some(after) = &row.insert_after {
            row_actions.push(icon_button(
                weak,
                format!("insert-after-{index}-{}", row.file_id),
                &after.label,
                Icon::ChevronDown,
                Some(after.action.clone()),
                after.enabled,
                palette,
                16.0,
                None,
            ));
        }
        if !row_actions.is_empty() {
            row_el = row_el.child(div().flex().flex_row().items_center().flex_none().children(row_actions));
        }
        rows.push(row_el.into_any_element());
    }

    if let Some(empty) = &playlist.empty_message {
        column.push(
            div()
                .w_full()
                .py(px(28.0))
                .text_center()
                .text_color(palette.text_alpha(0.6))
                .child(empty.clone())
                .into_any_element(),
        );
    }
    if let Some(action) = &playlist.add_track_dialog_action {
        column.push(
            div()
                .flex()
                .justify_center()
                .pb(px(12.0))
                .child(button(weak, "add-track-dialog-action", "Add to playlist", None, Some(action.clone()), true, palette, true))
                .into_any_element(),
        );
    }

    div()
        .w_full()
        .max_w(px(beatseam_viewmodel::tokens::spacing::MAX_CONTENT_WIDTH))
        .flex_1()
        .min_h(px(0.0))
        .flex()
        .flex_col()
        .children(column)
        .child(
            div()
                .id("playlist-scroll")
                .role(Role::List)
                .aria_label(playlist.title.clone())
                .aria_size_of_set(playlist.track_list.rows.len())
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(16.0))
                .pb(px(16.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .pt(px(8.0))
                .children(rows),
        )
        .into_any_element()
}

#[allow(dead_code)]
fn _unused(_: &AppViewModel) {}
