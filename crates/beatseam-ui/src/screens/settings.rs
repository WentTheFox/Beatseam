//! Settings overlay: server row, theme/accent choices, playback + volume sliders, toggles, about and reset.

use beatseam_viewmodel::{AppViewModel, Icon, SettingsModel, SettingsToggle};
use gpui::{AnyElement, Entity, IntoElement, Role, Toggled, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action};
use crate::slider::Slider;
use crate::theme::{Palette, color as parse_color};
use crate::widgets::*;

use super::server::overlay_page;

pub(crate) fn render_settings<H: UiHost + 'static>(
    model: &SettingsModel,
    reset_confirm_open: bool,
    app: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    crossfade_slider: &Entity<Slider>,
    volume_slider: &Entity<Slider>,
) -> AnyElement {
    let _ = app;
    let mut sections: Vec<AnyElement> = Vec::new();

    if let Some(server) = &model.server_row {
        sections.push(nav_row(weak, "settings-server", server.label, server.value.clone(), server.action.clone(), palette, server.action_label_hint()));
        if let Some(hint) = model.server_hint {
            sections.push(caption_text(hint, palette.text_alpha(0.6)));
        }
        sections.push(top_bar_divider(palette));
    }

    // Theme choices.
    let mut theme_buttons: Vec<AnyElement> = Vec::new();
    for choice in &model.theme_choices {
        theme_buttons.push(
            div()
                .id(format!("theme-{}", choice.id))
                .role(Role::RadioButton)
                .aria_label(choice.label.clone())
                .aria_toggled(toggled(choice.selected))
                .px(px(14.0))
                .py(px(8.0))
                .rounded_full()
                .border_1()
                .border_color(if choice.selected { palette.accent } else { palette.border })
                .bg(if choice.selected { palette.accent.alpha(0.16) } else { palette.surface })
                .text_color(palette.text)
                .cursor_pointer()
                .on_click(click_action(weak, choice.action.clone()))
                .child(choice.label.clone())
                .into_any_element(),
        );
    }
    sections.push(section_block(model.theme_title, vec![div().flex().flex_row().flex_wrap().gap(px(8.0)).children(theme_buttons).into_any_element()], palette));

    // Accent swatches.
    let mut swatches: Vec<AnyElement> = Vec::new();
    for swatch in &model.accent_swatches {
        let hex = parse_color(swatch.hex);
        let mut sw = div()
            .id(format!("accent-{}", swatch.id))
            .role(Role::RadioButton)
            .aria_label(swatch.id.to_owned())
            .aria_toggled(toggled(swatch.selected))
            .size(px(28.0))
            .rounded_full()
            .bg(hex)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(click_action(weak, swatch.action.clone()));
        if swatch.selected {
            sw = sw.border_2().border_color(palette.accent).child(icon_element(Icon::Check, gpui::white().into(), 14.0));
        }
        swatches.push(sw.into_any_element());
    }
    sections.push(section_block(model.accent_title, vec![div().flex().flex_row().flex_wrap().gap(px(8.0)).children(swatches).into_any_element()], palette));

    // Playback.
    sections.push(
        section_block(
            model.playback_title,
            vec![
                toggle_row(weak, "toggle-normalization", &model.volume_normalization, palette),
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().flex_1().child(model.crossfade_label))
                    .child(div().flex_none().text_color(palette.text_alpha(0.65)).child(model.crossfade_value_label.clone()))
                    .into_any_element(),
                div().w_full().child(crossfade_slider.clone()).into_any_element(),
                toggle_row(weak, "toggle-volume-button", &model.show_volume_button, palette),
            ],
            palette,
        ),
    );

    // Volume.
    sections.push(
        section_block(
            model.volume_title,
            vec![
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().flex_1().child(model.volume_label))
                    .child(div().flex_none().text_color(palette.text_alpha(0.65)).child(model.volume_value_label.clone()))
                    .into_any_element(),
                div().w_full().child(volume_slider.clone()).into_any_element(),
            ],
            palette,
        ),
    );

    // Lyrics.
    sections.push(section_block(model.lyrics_title, vec![toggle_row(weak, "toggle-lyrics", &model.lyrics_enabled, palette)], palette));

    // Connections.
    sections.push(
        section_block(
            model.connections_title,
            vec![
                nav_row(weak, "settings-external", model.external_connections.label, None, model.external_connections.action.clone(), palette, ""),
                toggle_row(weak, "toggle-discord", &model.discord_rich_presence, palette),
            ],
            palette,
        ),
    );

    // About.
    let mut about_rows: Vec<AnyElement> = Vec::new();
    for link in &model.about_links {
        about_rows.push(
            div()
                .id(format!("about-{}", link.label))
                .role(Role::Button)
                .aria_label(link.label)
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(palette.surface)
                .cursor_pointer()
                .on_click(click_action(weak, beatseam_viewmodel::Action::OpenUrl { url: link.url.clone() }))
                .child(div().child(link.label))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .text_color(palette.text_alpha(0.65))
                        .child(link.value)
                        .child(icon_element(Icon::ExternalLink, palette.text_alpha(0.65), 16.0)),
                )
                .into_any_element(),
        );
    }
    sections.push(section_block(model.about_title, about_rows, palette));

    // Reset.
    sections.push(
        div()
            .flex()
            .justify_center()
            .child(button(
                weak,
                "settings-reset",
                &model.reset_button.label,
                None,
                Some(model.reset_button.action.clone()),
                model.reset_button.enabled,
                palette,
                false,
            ))
            .into_any_element(),
    );
    if reset_confirm_open {
        let confirm = &model.reset_confirm;
        sections.push(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(palette.error.alpha(0.5))
                .bg(palette.error.alpha(0.08))
                .child(
                    div()
                        
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(confirm.title),
                )
                .child(body_text(confirm.message, palette.text_alpha(0.8)))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .justify_end()
                        .child(button(weak, "reset-cancel", &confirm.cancel.label, None, Some(confirm.cancel.action.clone()), confirm.cancel.enabled, palette, false))
                        .child(button(
                            weak,
                            "reset-confirm",
                            &confirm.confirm.label,
                            None,
                            Some(confirm.confirm.action.clone()),
                            confirm.confirm.enabled,
                            palette,
                            true,
                        )),
                )
                .into_any_element(),
        );
    }

    overlay_page(Some(super::server::render_page_header(&model.back, model.title, Some(Icon::Back), palette, weak)), sections, palette)
}

fn section_block(title: &str, body: Vec<AnyElement>, palette: &Palette) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(section_title(title, palette))
        .child(div().w_full().flex().flex_col().gap(px(8.0)).children(body))
        .into_any_element()
}

fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

fn toggle_row<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    id: &str,
    toggle: &SettingsToggle,
    palette: &Palette,
) -> AnyElement {
    let action = toggle.action.clone();
    div()
        .id(id.to_owned())
        .role(Role::Switch)
        .aria_label(toggle.label)
        .aria_toggled(toggled(toggle.value))
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .bg(palette.surface)
        .cursor_pointer()
        .on_click(click_action(weak, action))
        .child(div().child(toggle.label))
        .child(switch(toggle.value, palette))
        .into_any_element()
}

fn switch(on: bool, palette: &Palette) -> AnyElement {
    div()
        .w(px(44.0))
        .h(px(24.0))
        .rounded_full()
        .bg(if on { palette.accent } else { palette.surface_strong })
        .flex()
        .items_center()
        .px(px(3.0))
        .when(on, |d| d.justify_end())
        .when(!on, |d| d.justify_start())
        .child(div().size(px(18.0)).rounded_full().bg(gpui::white()))
        .into_any_element()
}

fn nav_row<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    id: &str,
    label: &str,
    value: Option<String>,
    action: beatseam_viewmodel::Action,
    palette: &Palette,
    _hint: &str,
) -> AnyElement {
    div()
        .id(id.to_owned())
        .role(Role::Button)
        .aria_label(label.to_owned())
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(12.0))
        .py(px(12.0))
        .rounded(px(8.0))
        .bg(palette.surface)
        .cursor_pointer()
        .on_click(click_action(weak, action))
        .child(div().child(label.to_owned()))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_color(palette.text_alpha(0.65))
                .when_some(value, |d, v| d.child(v))
                .child(icon_element(Icon::ChevronDown, palette.text_alpha(0.65), 16.0)),
        )
        .into_any_element()
}

trait HintLabel {
    fn action_label_hint(&self) -> &'static str {
        ""
    }
}

impl HintLabel for beatseam_viewmodel::SettingsNavRow {}
