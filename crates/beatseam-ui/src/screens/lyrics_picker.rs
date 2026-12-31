//! Choosing the current track's lyrics file from the ones the server has.

use beatseam_viewmodel::{Action, Icon, LyricsPickerModel};
use gpui::{AnyElement, Entity, FontWeight, IntoElement, Role, SharedString, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action, icon_button};
use crate::text_input::{Escape, TextInput};
use crate::theme::Palette;
use crate::widgets::*;

/// `search` narrows the list here only; the model always carries every file.
pub(crate) fn render_lyrics_picker<H: UiHost + 'static>(
    picker: &LyricsPickerModel,
    search: &Entity<TextInput>,
    query: &str,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let needle = query.trim().to_lowercase();
    let shown: Vec<_> = picker.candidates.iter().filter(|c| c.name.to_lowercase().contains(&needle)).collect();
    let note =
        picker.busy_message.or_else(|| shown.is_empty().then_some(if picker.candidates.is_empty() { picker.empty_message } else { picker.no_match_message }));
    let rows: Vec<AnyElement> = shown
        .into_iter()
        .enumerate()
        .map(|(index, candidate)| {
            div()
                .id(SharedString::from(format!("lyrics-candidate-{index}")))
                .role(Role::Button)
                .aria_label(candidate.name.clone())
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(if candidate.current { palette.accent.alpha(0.2) } else { palette.surface })
                .cursor_pointer()
                .on_click(click_action(weak, candidate.select.clone()))
                .child(icon_element(Icon::Subtitles, palette.text_alpha(0.7), 16.0))
                .child(div().flex_1().min_w(px(0.0)).truncate().child(candidate.name.clone()))
                .into_any_element()
        })
        .collect();
    let close = weak.clone();
    div()
        .id("lyrics-picker")
        .role(Role::Dialog)
        .aria_label(picker.title)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .bg(palette.bg)
        .flex()
        .flex_col()
        .items_center()
        .on_action(move |_: &Escape, _, cx| {
            let _ = close.update(cx, |view, cx| view.act(Action::CloseLyricsPicker, cx));
        })
        .child(
            div()
                .w_full()
                .max_w(px(720.0))
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .px(px(24.0))
                .py(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(px(19.0)).font_weight(FontWeight::BOLD).child(picker.title))
                        .child(icon_button(
                            weak,
                            "lyrics-picker-close",
                            &picker.close.label,
                            Icon::Close,
                            Some(picker.close.action.clone()),
                            true,
                            palette,
                            18.0,
                            None,
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(38.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.surface)
                        .child(search.clone()),
                )
                .children(
                    picker
                        .remove
                        .as_ref()
                        .map(|c| div().flex().child(button(weak, "lyrics-picker-remove", &c.label, c.icon, Some(c.action.clone()), c.enabled, palette, false))),
                )
                .children(note.map(|text| div().text_color(palette.text_alpha(0.6)).child(text)))
                .child(div().id("lyrics-picker-list").flex_1().min_h(px(0.0)).overflow_y_scroll().flex().flex_col().gap(px(4.0)).children(rows)),
        )
        .into_any_element()
}
