//! The library home pane: roots with their playlists/automatic rows, lyrics scopes and continue cards.

use beatseam_viewmodel::{AppViewModel, Icon};
use gpui::{AnyElement, IntoElement, Role, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action, icon_button};
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_library_pane<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let Some(library) = &model.library else {
        return div().into_any_element();
    };
    let mut sections: Vec<AnyElement> = Vec::new();

    if let Some(error) = &library.error {
        sections.push(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(palette.error.alpha(0.12))
                .text_color(palette.error)
                .child(error.clone())
                .into_any_element(),
        );
    }
    if library.is_loading_roots {
        sections.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .text_color(palette.text_alpha(0.7))
                .child(icon_element(Icon::ProgressClock, palette.text_alpha(0.7), 18.0))
                .child(library.loading_message)
                .into_any_element(),
        );
    }
    if let Some(error) = &library.continue_error {
        sections.push(body_text(error.clone(), palette.error));
    }
    for card in &library.continue_elsewhere {
        sections.push(
            div()
                .id(format!("continue-{}", card.device_id))
                .role(Role::Button)
                .aria_label(format!("{}: {}", card.heading, card.title))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(palette.accent.alpha(0.14))
                .cursor_pointer()
                .on_click(click_action(weak, card.action.clone()))
                .child(icon_element(if card.is_playing_now { Icon::Play } else { Icon::ProgressClock }, palette.accent, 20.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.0))
                        .child(div().text_size(px(12.0)).text_color(palette.text_alpha(0.7)).child(card.heading.clone()))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .line_height(px(20.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(card.title.clone()),
                        )
                        .child(div().text_size(px(12.0)).text_color(palette.text_alpha(0.6)).child(card.meta.clone())),
                )
                .into_any_element(),
        );
    }

    for root in &library.roots {
        let mut rows: Vec<AnyElement> = Vec::new();
        for automatic in &root.automatic {
            let bg = if automatic.highlighted { palette.accent.alpha(0.18) } else { palette.surface };
            let icon = if automatic.loading { Icon::ProgressClock } else { automatic.icon };
            rows.push(
                div()
                    .id(format!("automatic-{}-{}", root.root_id, automatic.label))
                    .role(Role::Button)
                    // No `aria_selected`: on a button it takes away the Invoke action on Windows.
                    .aria_label(if automatic.highlighted { format!("{}, selected", automatic.label) } else { automatic.label.to_string() })
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(9.0))
                    .rounded(px(8.0))
                    .bg(bg)
                    .cursor_pointer()
                    .on_click(click_action(weak, automatic.action.clone()))
                    .child(icon_element(icon, palette.text, 18.0))
                    .child(div().flex_1().child(automatic.label.clone()))
                    .into_any_element(),
            );
        }
        for playlist in &root.playlists {
            let bg = if playlist.is_now_playing { palette.accent.alpha(0.18) } else { palette.surface };
            rows.push(
                div()
                    .id(format!("playlist-{}", playlist.playlist_id))
                    .role(Role::Button)
                    .aria_label(format!("{} ({}){}", playlist.name, playlist.track_count_label, if playlist.is_now_playing { ", now playing" } else { "" }))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(9.0))
                    .rounded(px(8.0))
                    .bg(bg)
                    .cursor_pointer()
                    .on_click(click_action(weak, playlist.action.clone()))
                    .child(icon_element(Icon::PlaylistMusic, palette.text_alpha(0.75), 18.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_col()
                            .child(div().font_weight(gpui::FontWeight::MEDIUM).truncate().child(playlist.name.clone()))
                            .child(div().text_size(px(12.0)).text_color(palette.text_alpha(0.6)).child(playlist.track_count_label.clone())),
                    )
                    .when(playlist.is_now_playing, |d| d.child(icon_element(Icon::Play, palette.accent, 16.0)))
                    .into_any_element(),
            );
        }
        if let Some(message) = root.no_playlists_message {
            rows.push(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .text_color(palette.text_alpha(0.55))
                    .child(message)
                    .into_any_element(),
            );
        }
        let mut header_actions: Vec<AnyElement> = Vec::new();
        header_actions.push(icon_button(
            weak,
            format!("rescan-{}", root.root_id),
            &root.rescan.label,
            Icon::Refresh,
            Some(root.rescan.action.clone()),
            root.rescan.enabled,
            palette,
            16.0,
            None,
        ));
        if let Some(create) = &root.create_playlist {
            header_actions.push(icon_button(
                weak,
                format!("create-playlist-{}", root.root_id),
                &create.label,
                Icon::PlaylistPlus,
                Some(create.action.clone()),
                create.enabled,
                palette,
                16.0,
                None,
            ));
        }
        if let Some(remove) = &root.remove_root {
            header_actions.push(icon_button(
                weak,
                format!("remove-root-{}", root.root_id),
                &remove.label,
                Icon::Delete,
                Some(remove.action.clone()),
                remove.enabled,
                palette,
                16.0,
                Some(palette.error),
            ));
        }
        sections.push(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                
                                .text_size(px(16.0))
                                .line_height(px(21.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(root.display_name.clone()),
                        )
                        .child(div().flex().flex_row().items_center().gap(px(2.0)).children(header_actions)),
                )
                .child(div().flex().flex_col().gap(px(4.0)).children(rows))
                .into_any_element(),
        );
    }

    if !library.lyrics_scopes.is_empty() {
        let mut scope_rows: Vec<AnyElement> = Vec::new();
        for scope in &library.lyrics_scopes {
            scope_rows.push(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(8.0))
                    .bg(palette.surface)
                    .child(icon_element(Icon::Subtitles, palette.text_alpha(0.7), 16.0))
                    .child(div().flex_1().min_w(px(0.0)).truncate().child(scope.label.clone()))
                    .child(icon_button(
                        weak,
                        format!("remove-scope-{}-{}", scope.root_id, scope.relative_path),
                        &scope.remove.label,
                        Icon::Close,
                        Some(scope.remove.action.clone()),
                        scope.remove.enabled,
                        palette,
                        14.0,
                        None,
                    ))
                    .into_any_element(),
            );
        }
        sections.push(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(section_title("Lyrics folders", palette))
                .child(div().flex().flex_col().gap(px(4.0)).children(scope_rows))
                .into_any_element(),
        );
    }

    let mut column: Vec<AnyElement> = Vec::new();
    column.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    
                    .text_size(px(22.0))
                    .line_height(px(28.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(library.title),
            )
            .child(super::header::render_header_actions(model, palette, weak))
            .into_any_element(),
    );
    column.extend(sections);
    if library.roots.is_empty() && !library.is_loading_roots && library.error.is_none() && library.continue_elsewhere.is_empty() {
        column.push(
            div()
                .w_full()
                .py(px(24.0))
                .text_center()
                .text_color(palette.text_alpha(0.6))
                .child("No folders yet. Add one to start listening.")
                .into_any_element(),
        );
    }
    if let Some(add) = &library.add_folder {
        let label = if library.add_folder_busy { library.add_folder_busy_label } else { add.label.as_str() };
        column.push(
            div()
                .flex()
                .justify_center()
                .child(button(
                    weak,
                    "add-folder",
                    label,
                    Some(Icon::FolderMusic),
                    Some(add.action.clone()),
                    add.enabled && !library.add_folder_busy,
                    palette,
                    true,
                ))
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
        .child(
            div()
                .id("library-scroll")
                .role(Role::List)
                .aria_label("Library")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(16.0))
                .pb(px(16.0))
                .flex()
                .flex_col()
                .gap(px(18.0))
                .children(column),
        )
        .into_any_element()
}
