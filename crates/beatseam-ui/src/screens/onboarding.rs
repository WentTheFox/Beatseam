//! First-run onboarding: connect to a server or use local folders.

use beatseam_viewmodel::{AppViewModel, Icon, OnboardingModel};
use gpui::{AnyElement, Entity, IntoElement, WeakEntity, div, prelude::*, px};

use crate::app_view::{BeatseamAppView, UiHost, button};
use crate::text_input::TextInput;
use crate::theme::Palette;
use crate::widgets::*;

use super::server::render_sign_in_form;

pub(crate) fn render_onboarding<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    address_input: &Entity<TextInput>,
) -> AnyElement {
    let Some(onboarding) = &model.onboarding else {
        return div().into_any_element();
    };
    render_onboarding_screen(onboarding, palette, weak, address_input)
}

fn render_onboarding_screen<H: UiHost + 'static>(
    model: &OnboardingModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
    address_input: &Entity<TextInput>,
) -> AnyElement {
    let mut card: Vec<AnyElement> = Vec::new();
    card.push(
        div()
            
            .text_size(px(18.0))
            .line_height(px(24.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(model.card_title)
            .into_any_element(),
    );
    if let Some(setup) = &model.setup_required {
        card.push(body_text(setup.hint, palette.text_alpha(0.75)));
        card.push(button(
            weak,
            "onboarding-create-account",
            &setup.create_account.label,
            None,
            Some(setup.create_account.action.clone()),
            setup.create_account.enabled,
            palette,
            true,
        ));
    }
    if let Some(sign_in) = &model.sign_in {
        card.push(render_sign_in_form(sign_in, palette, weak, address_input));
    }
    if let Some(link) = &model.create_account_link {
        card.push(button(
            weak,
            "onboarding-create-link",
            &link.label,
            None,
            Some(link.action.clone()),
            link.enabled,
            palette,
            false,
        ));
    }

    div()
        .id("onboarding-scroll")
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .overflow_y_scroll()
        .child(
            div()
                .w_full()
                .max_w(px(440.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .p(px(beatseam_viewmodel::tokens::spacing::ONBOARDING_PADDING))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon_element(Icon::MusicNote, palette.accent, 36.0))
                        .child(
                            div()
                                
                                .text_size(px(beatseam_viewmodel::tokens::font::XXL))
                                .line_height(px(beatseam_viewmodel::tokens::line_height::DISPLAY))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(model.title),
                        )
                        .child(div().text_center().text_color(palette.text_alpha(0.75)).child(model.lead)),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(16.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(palette.border)
                        .bg(palette.surface)
                        .children(card),
                )
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(button(
                            weak,
                            "onboarding-local",
                            &model.use_local_folders.label,
                            None,
                            Some(model.use_local_folders.action.clone()),
                            model.use_local_folders.enabled,
                            palette,
                            false,
                        )),
                )
                .child(div().text_center().text_color(palette.text_alpha(0.55)).text_size(px(12.0)).child(model.footnote)),
        )
        .into_any_element()
}
