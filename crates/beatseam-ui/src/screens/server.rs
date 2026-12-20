//! The Beatseam server sign-in form and the "Beatseam server" settings sub-screen.

use beatseam_viewmodel::{AppViewModel, Icon, ServerScreenModel, ServerSignInModel};
use gpui::{AnyElement, Entity, IntoElement, Role, SharedString, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action};
use crate::text_input::TextInput;
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_server_screen<H: UiHost + 'static>(
    model: &ServerScreenModel,
    app: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    address_input: &Entity<TextInput>,
) -> AnyElement {
    let _ = app;
    let mut body: Vec<AnyElement> = Vec::new();
    if let Some(account) = &model.active {
        let mut info = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .rounded(px(12.0))
            .bg(palette.surface)
            .child(caption_text(account.signed_in_label, palette.text_alpha(0.65)))
            .child(
                div()
                    .text_size(px(18.0))
                    .line_height(px(24.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(account.user_name.clone()),
            )
            .child(caption_text(account.url_label.clone(), palette.text_alpha(0.65)))
            .child(body_text(account.sync_status.clone(), palette.text));
        if let Some(error) = &account.error {
            info = info.child(body_text(error.clone(), palette.error));
        }
        body.push(info.into_any_element());
        let mut actions = vec![button(
            weak,
            "server-sync-now",
            &account.sync_now.label,
            None,
            Some(account.sync_now.action.clone()),
            account.sync_now.enabled,
            palette,
            true,
        )];
        if let Some(manage) = &account.manage_account {
            actions.push(button(
                weak,
                "server-manage",
                &manage.label,
                None,
                Some(manage.action.clone()),
                manage.enabled,
                palette,
                false,
            ));
        }
        actions.push(button(
            weak,
            "server-sign-out",
            &account.sign_out.label,
            None,
            Some(account.sign_out.action.clone()),
            account.sign_out.enabled,
            palette,
            false,
        ));
        body.push(div().flex().flex_row().flex_wrap().gap(px(8.0)).children(actions).into_any_element());
    }
    if let Some(sign_in) = &model.sign_in {
        body.push(render_sign_in_form(sign_in, palette, weak, address_input).into_any_element());
    }
    overlay_page(Some(render_page_header(&model.back, model.title, model.back.icon, palette, weak)), body, palette)
}

pub(crate) fn overlay_page(header: Option<AnyElement>, body: Vec<AnyElement>, palette: &Palette) -> AnyElement {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .bg(palette.bg)
        .child(
            div()
                .w_full()
                .max_w(px(beatseam_viewmodel::tokens::spacing::MAX_CONTENT_WIDTH))
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .px(px(beatseam_viewmodel::tokens::spacing::SETTINGS_PADDING))
                .when_some(header, |d, h| d.child(h))
                .child(div().id("overlay-scroll").w_full().flex_1().min_h(px(0.0)).overflow_y_scroll().flex().flex_col().gap(px(14.0)).pb(px(24.0)).children(body)),
        )
        .into_any_element()
}

pub(crate) fn render_page_header<H: UiHost + 'static>(
    back: &beatseam_viewmodel::Control,
    title: &str,
    _icon: Option<Icon>,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let label = back.label.clone();
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .py(px(12.0))
        .child(
            div()
                .id("page-back")
                .role(Role::Button)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .justify_center()
                .size(px(36.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .child(icon_element(Icon::Back, palette.text, 20.0))
                .on_click(click_action(weak, back.action.clone())),
        )
        .child(
            div()
                
                .text_size(px(beatseam_viewmodel::tokens::font::XL))
                .line_height(px(beatseam_viewmodel::tokens::line_height::HEADING))
                .font_weight(gpui::FontWeight::BOLD)
                .child(title.to_owned()),
        )
        .into_any_element()
}

pub(crate) fn render_sign_in_form<H: UiHost + 'static>(
    model: &ServerSignInModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    address_input: &Entity<TextInput>,
) -> AnyElement {
    let mut children: Vec<AnyElement> = Vec::new();
    if let Some(error) = &model.status_error {
        children.push(body_text(error.clone(), palette.error));
    }
    children.push(body_text(model.hint, palette.text_alpha(0.75)));
    if let Some(placeholder) = model.address_placeholder {
        let address_editable = model.address_editable;
        let field = div()
            .w_full()
            .h(px(38.0))
            .px(px(10.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface)
            .flex()
            .items_center()
            .when(address_editable, |d| d.child(address_input.clone()))
            .when(!address_editable, |d| d.child(div().text_color(palette.text_alpha(0.7)).child(model.address.clone().unwrap_or_default())));
        children.push(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(caption_text("Server address", palette.text_alpha(0.65)))
                .child(field)
                .child(caption_text(format!("Example: {placeholder}"), palette.text_alpha(0.5)))
                .into_any_element(),
        );
    }
    if let Some(awaiting) = &model.awaiting {
        children.push(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .p(px(16.0))
                .rounded(px(12.0))
                .bg(palette.surface)
                .child(caption_text(awaiting.hint, palette.text_alpha(0.75)))
                .child(
                    div()
                        .text_size(px(beatseam_viewmodel::tokens::font::CODE))
                        .line_height(px(38.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(awaiting.user_code.clone()),
                )
                .child(body_text(awaiting.verification_uri.clone(), palette.text_alpha(0.7)))
                .child(button(
                    weak,
                    "device-open-page",
                    &awaiting.open_page.label,
                    None,
                    Some(awaiting.open_page.action.clone()),
                    awaiting.open_page.enabled,
                    palette,
                    true,
                ))
                .child(caption_text(awaiting.waiting_label, palette.text_alpha(0.65)))
                .into_any_element(),
        );
    }
    if let Some(label) = model.starting_label {
        children.push(body_text(label, palette.text_alpha(0.75)));
    }
    if let Some(error) = model.denied_error {
        children.push(body_text(error, palette.error));
    }
    if let Some(error) = model.expired_error {
        children.push(body_text(error, palette.error));
    }
    if let Some(error) = &model.error_message {
        children.push(body_text(error.clone(), palette.error));
    }
    let mut buttons = vec![button(
        weak,
        "sign-in-submit",
        &model.sign_in.label,
        None,
        Some(model.sign_in.action.clone()),
        model.sign_in.enabled,
        palette,
        true,
    )];
    if let Some(cancel) = &model.cancel {
        buttons.push(button(
            weak,
            "sign-in-cancel",
            &cancel.label,
            None,
            Some(cancel.action.clone()),
            cancel.enabled,
            palette,
            false,
        ));
    }
    children.push(div().flex().flex_row().flex_wrap().gap(px(8.0)).children(buttons).into_any_element());
    div().w_full().flex().flex_col().gap(px(12.0)).children(children).into_any_element()
}

#[allow(dead_code)]
fn _unused(_: SharedString) {}
