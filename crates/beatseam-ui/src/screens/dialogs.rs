//! The desktop's modal dialogs: naming a playlist, confirming its deletion and editing its file.

use beatseam_viewmodel::RawPlaylist;
use gpui::{AnyElement, Entity, FocusHandle, FontWeight, IntoElement, Role, WeakEntity, div, prelude::*, px, rgba};

use crate::app_view::{BeatseamAppView, UiHost};
use crate::text_input::{Enter, Escape, TextInput};
use crate::theme::Palette;

pub(crate) enum Dialog {
    NewPlaylist(Entity<TextInput>),
    RenamePlaylist(Entity<TextInput>),
    DeletePlaylist(String),
    EditRaw { playlist: RawPlaylist, input: Entity<TextInput>, saving: bool, error: Option<String> },
}

fn dialog_button<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    label: &'static str,
    palette: &Palette,
    primary: bool,
    enabled: bool,
    run: fn(&mut BeatseamAppView<H>, &mut gpui::Context<BeatseamAppView<H>>),
) -> AnyElement {
    let weak = weak.clone();
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .px(px(14.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(if primary { palette.accent } else { palette.surface })
        .text_color(if primary { palette.bg } else { palette.text })
        .font_weight(FontWeight::MEDIUM)
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| {
            d.cursor_pointer().on_click(move |_, _, cx| {
                let _ = weak.update(cx, run);
            })
        })
        .child(label)
        .into_any_element()
}

fn field(input: &Entity<TextInput>, palette: &Palette) -> gpui::Div {
    div().w_full().px(px(10.0)).rounded(px(8.0)).border_1().border_color(palette.border).bg(palette.surface).child(input.clone())
}

pub(crate) fn render_dialog<H: UiHost + 'static>(
    dialog: &Dialog,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    focus: &FocusHandle,
) -> AnyElement {
    let (title, confirm, enabled) = match dialog {
        Dialog::NewPlaylist(_) => ("New playlist", "Create", true),
        Dialog::RenamePlaylist(_) => ("Rename playlist", "Rename", true),
        Dialog::DeletePlaylist(_) => ("Delete playlist?", "Delete", true),
        Dialog::EditRaw { saving, .. } => ("Edit raw", "Save", !saving),
    };
    let editor = matches!(dialog, Dialog::EditRaw { .. });
    let body = match dialog {
        Dialog::NewPlaylist(input) | Dialog::RenamePlaylist(input) => field(input, palette).h(px(38.0)).flex().items_center().into_any_element(),
        Dialog::DeletePlaylist(name) => {
            div().child(format!("\"{name}\" will be deleted from your account, on every device. The songs in it are not deleted.")).into_any_element()
        }
        Dialog::EditRaw { playlist, input, error, .. } => div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text_size(px(12.0)).text_color(palette.text_alpha(0.6)).child(playlist.relative_path.clone()))
            .child(field(input, palette).flex_1().min_h(px(0.0)).py(px(8.0)))
            .children(error.clone().map(|e| div().text_color(palette.error).child(e)))
            .into_any_element(),
    };
    let confirm_weak = weak.clone();
    let cancel_weak = weak.clone();
    div()
        .id("dialog-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        // Nothing behind the dialog takes clicks or scrolls.
        .occlude()
        .bg(rgba(0x00000080))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(
            div()
                .id("dialog")
                .role(Role::Dialog)
                .aria_label(title)
                .when(matches!(dialog, Dialog::DeletePlaylist(_)), |d| d.key_context("Dialog").track_focus(focus))
                .w_full()
                .max_w(px(if editor { 720.0 } else { 380.0 }))
                .when(editor, |d| d.h_full())
                .flex()
                .flex_col()
                .gap(px(14.0))
                .p(px(18.0))
                .rounded(px(12.0))
                .bg(palette.bg)
                .border_1()
                .border_color(palette.border)
                .on_action(move |_: &Enter, _, cx| {
                    let _ = confirm_weak.update(cx, |view, cx| view.confirm_dialog(cx));
                })
                .on_action(move |_: &Escape, _, cx| {
                    let _ = cancel_weak.update(cx, |view, cx| view.dismiss_dialog(cx));
                })
                .child(div().text_size(px(18.0)).font_weight(FontWeight::BOLD).child(title))
                .child(body)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(dialog_button(weak, "Cancel", palette, false, true, BeatseamAppView::close_dialog))
                        .child(dialog_button(weak, confirm, palette, true, enabled, BeatseamAppView::confirm_dialog)),
                ),
        )
        .into_any_element()
}
