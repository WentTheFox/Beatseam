//! Icons and buttons shared by every screen.

use beatseam_viewmodel::{Action, Control, Icon, icon_path};
use leptos::prelude::*;

use crate::bridge::act;

pub fn icon(icon: Icon) -> impl IntoView {
    view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
            <path d=icon_path(icon)></path>
        </svg>
    }
}

/// A control with its icon and its label.
pub fn button(control: &Control, class: &'static str) -> impl IntoView + use<> {
    let Control { label, icon: glyph, action, enabled } = control.clone();
    view! {
        <button class=class disabled=!enabled on:click=move |_| act(action.clone())>
            {glyph.map(icon)}
            <span>{label}</span>
        </button>
    }
}

/// A control shown as its icon alone, named for screen readers and on hover.
pub fn icon_button(glyph: Icon, label: String, action: Action, enabled: bool, pressed: Option<bool>) -> impl IntoView {
    let title = label.clone();
    view! {
        <button
            class="icon-button"
            class:active=pressed.unwrap_or(false)
            aria-label=label
            aria-pressed=pressed.map(|p| p.to_string())
            title=title
            disabled=!enabled
            on:click=move |_| act(action.clone())
        >
            {icon(glyph)}
        </button>
    }
}

pub fn control_icon_button(control: &Control, fallback: Icon) -> impl IntoView + use<> {
    icon_button(control.icon.unwrap_or(fallback), control.label.clone(), control.action.clone(), control.enabled, None)
}

/// A slice of the view model: redraws only when that part of it changes.
pub fn part<T>(model: RwSignal<beatseam_viewmodel::AppViewModel>, pick: impl Fn(&beatseam_viewmodel::AppViewModel) -> T + Send + Sync + 'static) -> Memo<T>
where
    T: PartialEq + Send + Sync + 'static,
{
    Memo::new(move |_| model.with(|m| pick(m)))
}
