//! Header actions (settings, lyrics menu, notification bell) shared across screens.

use beatseam_viewmodel::{AppViewModel, Icon, LyricsMenuModel};
use gpui::{AnyElement, IntoElement, Role, WeakEntity, div, prelude::*, px};

use super::notifications::render_bell;
use crate::app_view::{BeatseamAppView, UiHost, click_action, icon_button};
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_header_actions<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mut children: Vec<AnyElement> = Vec::new();
    if let Some(menu) = &model.header.lyrics_menu {
        let mut btn = div()
            .id("header-lyrics-menu")
            .role(Role::Button)
            .aria_label(menu.label.to_owned())
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .size(px(36.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .child(icon_element(menu.icon, palette.text, 20.0));
        let weak_open = weak.clone();
        btn = btn.on_click(move |_, _, cx| {
            let _ = weak_open.update(cx, |view, cx| {
                view.lyrics_menu_open = !view.lyrics_menu_open;
                cx.notify();
            });
        });
        children.push(btn.into_any_element());
    }
    children.push(render_bell(&model.header.bell, palette, weak));
    children.push(icon_button(
        weak,
        "header-settings",
        &model.header.settings.label,
        Icon::Settings,
        Some(model.header.settings.action.clone()),
        model.header.settings.enabled,
        palette,
        20.0,
        None,
    ));
    div().flex().flex_row().items_center().gap(px(4.0)).children(children).into_any_element()
}

pub(crate) fn render_lyrics_menu<H: UiHost + 'static>(
    menu: &LyricsMenuModel,
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let _ = model;
    let mut items = Vec::new();
    for item in &menu.items {
        items.push(
            div()
                .id(format!("lyrics-menu-{}", item.label))
                .role(Role::Button)
                .aria_label(item.label.clone())
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .cursor_pointer()
                .text_color(palette.text)
                .child(item.label.clone())
                .on_click(click_action(weak, item.action.clone()))
                .into_any_element(),
        );
    }
    div()
        .absolute()
        .top(px(56.0))
        .right(px(64.0))
        .w(px(220.0))
        .flex()
        .flex_col()
        .rounded(px(10.0))
        .border_1()
        .border_color(palette.border)
        .bg(palette.bg)
        .py(px(4.0))
        .shadow_lg()
        .children(items)
        .into_any_element()
}

