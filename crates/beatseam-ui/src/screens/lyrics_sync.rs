//! Tap-to-sync manual lyrics timing overlay (desktop keyboard + click layer over the shared model).

use beatseam_viewmodel::{Action, AppViewModel, Icon, LyricsSyncModel};
use gpui::{AnyElement, App, IntoElement, KeyBinding, Role, WeakEntity, actions, div, prelude::*, px};

actions!(
    lyrics_sync_keys,
    [SyncKeyMark, SyncKeyBack, SyncKeyBreak, SyncKeySkip, SyncKeySeekBack, SyncKeySeekForward, SyncKeySeekBackFar, SyncKeySeekForwardFar]
);

/// Desktop keyboard layer (arrow-key direction mirrors "scroll" semantics: Down = break, Up = back; Left/Right
/// seek the track; Delete/Backspace skips the line — the same scheme as the web sync screen).
pub fn bind_lyrics_sync_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", SyncKeyMark, Some("LyricsSync")),
        KeyBinding::new("space", SyncKeyMark, Some("LyricsSync")),
        KeyBinding::new("down", SyncKeyBreak, Some("LyricsSync")),
        KeyBinding::new("up", SyncKeyBack, Some("LyricsSync")),
        KeyBinding::new("left", SyncKeySeekBack, Some("LyricsSync")),
        KeyBinding::new("right", SyncKeySeekForward, Some("LyricsSync")),
        KeyBinding::new("shift-left", SyncKeySeekBackFar, Some("LyricsSync")),
        KeyBinding::new("shift-right", SyncKeySeekForwardFar, Some("LyricsSync")),
        KeyBinding::new("delete", SyncKeySkip, Some("LyricsSync")),
        KeyBinding::new("backspace", SyncKeySkip, Some("LyricsSync")),
    ]);
}


use crate::app_view::{BeatseamAppView, UiHost, button, click_action, icon_button};
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_lyrics_sync<H: UiHost + 'static>(
    sync: &LyricsSyncModel,
    _model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mut legend: Vec<AnyElement> = Vec::new();
    for item in &sync.legend {
        legend.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded_full()
                .bg(palette.surface)
                .child(icon_element(item.icon, palette.text_alpha(0.8), 16.0))
                .child(div().text_size(px(12.0)).child(item.label))
                .into_any_element(),
        );
    }

    let edge = |zone: &beatseam_viewmodel::EdgeZoneModel, left: bool| -> AnyElement {
        let label = zone.preview_label.clone().unwrap_or_else(|| zone.icon.mdi_name().to_owned());
        div()
            .id(if left { "sync-edge-backward" } else { "sync-edge-forward" })
            .role(Role::Button)
            .aria_label(zone.accessibility_label.to_owned())
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .when(left, |d| d.left(px(0.0)))
            .when(!left, |d| d.right(px(0.0)))
            .w(px(beatseam_viewmodel::screens::lyrics_sync::EDGE_ZONE_WIDTH_PX))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .when(zone.pressed, |d| d.bg(palette.accent.alpha(0.25)))
            .when(!zone.disabled, |d| d.cursor_pointer())
            .when(!zone.disabled, |d| {
                d.on_click(click_action(
                    weak,
                    Action::SyncSeekBy { delta_seconds: f64::from(zone.direction) * beatseam_viewmodel::screens::lyrics_sync::EDGE_SEEK_STEP_SECONDS },
                ))
            })
            .child(if zone.preview_label.is_some() {
                div().font_weight(gpui::FontWeight::BOLD).text_color(palette.accent).child(label).into_any_element()
            } else {
                icon_element(zone.icon, palette.text_alpha(0.7), 22.0)
            })
            .into_any_element()
    };

    let mut center: Vec<AnyElement> = Vec::new();
    center.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    
                    .text_size(px(19.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("Sync lyrics"),
            )
            .child(caption_text(sync.progress_label.clone(), palette.text_alpha(0.7)))
            .into_any_element(),
    );
    center.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(div().flex_none().text_color(palette.text_alpha(0.65)).child(sync.position_label.clone()))
            .child(div().flex_1().h(px(4.0)).rounded(px(2.0)).bg(palette.surface_strong))
            .child(div().flex_none().text_color(palette.text_alpha(0.65)).child(sync.duration_label.clone()))
            .into_any_element(),
    );

    let mut stage: Vec<AnyElement> = Vec::new();
    if sync.finished {
        stage.push(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .py(px(40.0))
                .child(icon_element(Icon::Check, palette.accent, 36.0))
                .child(div().text_size(px(22.0)).line_height(px(28.0)).font_weight(gpui::FontWeight::SEMIBOLD).child(sync.all_lines_synced_label))
                .into_any_element(),
        );
    } else {
        if let Some(previous) = &sync.previous_text {
            stage.push(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(16.0))
                    .text_color(palette.text_alpha(0.35))
                    .truncate()
                    .child(previous.clone())
                    .into_any_element(),
            );
        }
        stage.push(
            div()
                .id("sync-current-line")
                .role(Role::Button)
                .aria_label(format!("Current line: {}", sync.current_text))
                .w_full()
                .min_h(px(72.0))
                .flex()
                .items_center()
                .justify_center()
                .px(px(16.0))
                .py(px(14.0))
                .rounded(px(12.0))
                .border_2()
                .border_color(palette.accent)
                .bg(palette.accent.alpha(0.10))
                .cursor_pointer()
                .on_click(click_action(weak, Action::SyncMark))
                .child(
                    div()
                        .text_center()
                        .text_size(px(24.0))
                        .line_height(px(32.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(sync.current_text.clone()),
                )
                .into_any_element(),
        );
        if let Some(next) = &sync.next_text {
            stage.push(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(16.0))
                    .text_color(palette.text_alpha(0.6))
                    .truncate()
                    .child(next.clone())
                    .into_any_element(),
            );
        }
        for line in &sync.upcoming {
            stage.push(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(14.0))
                    .text_color(palette.text_alpha(0.45))
                    .truncate()
                    .child(line.clone())
                    .into_any_element(),
            );
        }
    }

    center.push(
        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .py(px(18.0))
            .child(edge(&sync.edge_backward, true))
            .child(div().w_full().max_w(px(560.0)).flex().flex_col().items_center().gap(px(10.0)).children(stage))
            .child(edge(&sync.edge_forward, false))
            .into_any_element(),
    );

    if let Some(tooltip) = sync.tooltip {
        center.push(div().w_full().text_center().text_color(palette.text_alpha(0.75)).child(tooltip).into_any_element());
    }
    center.push(div().w_full().flex().flex_row().flex_wrap().justify_center().gap(px(8.0)).children(legend).into_any_element());
    center.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_center()
            .gap(px(8.0))
            .child(button(weak, "sync-save", "Save", None, Some(Action::SyncSave), !sync.saving, palette, true))
            .child(button(weak, "sync-cancel", "Cancel", None, Some(Action::SyncCancel), !sync.saving, palette, false))
            .child(icon_button(weak, "sync-back", &sync.back.label, Icon::Undo, Some(sync.back.action.clone()), sync.back.enabled, palette, 18.0, None))
            .child(icon_button(weak, "sync-skip", &sync.skip_line.label, Icon::Delete, Some(sync.skip_line.action.clone()), sync.skip_line.enabled, palette, 18.0, None))
            .child(icon_button(
                weak,
                "sync-break",
                &sync.insert_break.label,
                Icon::PlaylistPlus,
                Some(sync.insert_break.action.clone()),
                sync.insert_break.enabled,
                palette,
                18.0,
                None,
            ))
            .into_any_element(),
    );

    div()
        .id("lyrics-sync-root")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .bg(palette.bg)
        .flex()
        .flex_col()
        .items_center()
        .key_context("LyricsSync")
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeyMark, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncMark, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeyBack, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncBack, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeyBreak, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncBreak, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeySkip, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncSkip, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |back: &SyncKeySeekBack, _, cx| {
                let _ = back;
                let _ = weak.update(cx, |view, cx| {
                    view.act(Action::SyncSeekBy { delta_seconds: -5.0 }, cx)
                });
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeySeekForward, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncSeekBy { delta_seconds: 5.0 }, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeySeekBackFar, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncSeekBy { delta_seconds: -10.0 }, cx));
            }
        })
        .on_action({
            let weak = weak.clone();
            move |_: &SyncKeySeekForwardFar, _, cx| {
                let _ = weak.update(cx, |view, cx| view.act(Action::SyncSeekBy { delta_seconds: 10.0 }, cx));
            }
        })
        .child(
            div()
                .w_full()
                .max_w(px(720.0))
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .px(px(24.0))
                .py(px(20.0))
                .children(center),
        )
        .into_any_element()
}
