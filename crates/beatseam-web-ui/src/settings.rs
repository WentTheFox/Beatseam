//! Settings and the server screen, drawn over the panes.

use beatseam_viewmodel::{Action, AppViewModel, Icon, SettingsModel, SettingsToggle};
use leptos::prelude::*;

use crate::bridge::act;
use crate::player::volume;
use crate::widgets::{button, control_icon_button, icon, part};

#[component]
pub fn Settings(model: RwSignal<AppViewModel>) -> impl IntoView {
    let settings = part(model, |m| m.settings.clone());
    let confirming = RwSignal::new(false);
    view! {
        {move || settings.get().map(|s| {
            let title = s.title;
            view! { <div class="overlay" role="dialog" aria-label=title>{contents(s, confirming)}</div> }
        })}
    }
}

fn toggle(toggle: SettingsToggle) -> impl IntoView {
    let action = toggle.action.clone();
    view! {
        <label class="toggle">
            <span class="grow">{toggle.label}</span>
            <input type="checkbox" prop:checked=toggle.value on:change=move |_| act(action.clone())/>
        </label>
    }
}

fn contents(s: SettingsModel, confirming: RwSignal<bool>) -> impl IntoView {
    let themes = s
        .theme_choices
        .into_iter()
        .map(|choice| {
            let action = choice.action.clone();
            view! {
                <button class="small" class:active=choice.selected aria-pressed=choice.selected.to_string() on:click=move |_| act(action.clone())>
                    {choice.label}
                </button>
            }
        })
        .collect_view();
    let accents = s
        .accent_swatches
        .into_iter()
        .map(|swatch| {
            let action = swatch.action.clone();
            view! {
                <button class="swatch" class:active=swatch.selected aria-label=swatch.id aria-pressed=swatch.selected.to_string() style:background=swatch.hex on:click=move |_| act(action.clone())></button>
            }
        })
        .collect_view();
    let server = s.server_row.map(|row| {
        let action = row.action.clone();
        view! {
            <button class="row" on:click=move |_| act(action.clone())>
                <span class="grow">{row.label}</span>
                <span class="subtle">{row.value}</span>
            </button>
        }
    });
    let links = s
        .about_links
        .into_iter()
        .map(|link| view! { <a class="row" href=link.url target="_blank" rel="noreferrer"><span class="grow">{link.label}</span><span class="subtle">{link.value}</span></a> })
        .collect_view();
    let confirm = s.reset_confirm;
    view! {
        <div class="pane-header">
            {control_icon_button(&s.back, Icon::Back)}
            <h2 class="grow">{s.title}</h2>
        </div>
        {server}
        <h3>{s.theme_title}</h3>
        <div class="toolbar">{themes}</div>
        <h3>{s.accent_title}</h3>
        <div class="toolbar">{accents}</div>
        <h3>{s.playback_title}</h3>
        {toggle(s.volume_normalization)}
        <label class="toggle">
            <span class="grow">{s.crossfade_label}</span>
            <input
                type="range"
                min=s.crossfade_min.to_string()
                max=s.crossfade_max.to_string()
                step="1"
                prop:value=s.crossfade_seconds.to_string()
                on:change=move |e| if let Ok(seconds) = event_target_value(&e).parse() { act(Action::SetCrossfadeSeconds { seconds }) }
            />
            <span class="subtle">{s.crossfade_value_label}</span>
        </label>
        <h3>{s.volume_title}</h3>
        {volume(s.volume, s.volume_min, s.volume_max, Icon::VolumeHigh)}
        {toggle(s.show_volume_button)}
        <h3>{s.lyrics_title}</h3>
        {toggle(s.lyrics_enabled)}
        <h3>{s.about_title}</h3>
        {links}
        <button class="danger" on:click=move |_| confirming.set(true)>{s.reset_button.label.clone()}</button>
        <Show when=move || confirming.get()>
            <div class="confirm" role="alertdialog" aria-label=confirm.title>
                <strong>{confirm.title}</strong>
                <p>{confirm.message}</p>
                <button class="small" on:click=move |_| confirming.set(false)>{confirm.cancel.label.clone()}</button>
                {
                    let action = confirm.confirm.action.clone();
                    let label = confirm.confirm.label.clone();
                    view! { <button class="danger" on:click=move |_| { confirming.set(false); act(action.clone()) }>{label}</button> }
                }
            </div>
        </Show>
    }
}

#[component]
pub fn Server(model: RwSignal<AppViewModel>) -> impl IntoView {
    let server = part(model, |m| m.server_screen.clone().filter(|_| m.settings.is_some()));
    view! {
        {move || server.get().map(|screen| view! {
            <div class="overlay" role="dialog" aria-label=screen.title>
                <div class="pane-header">
                    {control_icon_button(&screen.back, Icon::Back)}
                    <h2 class="grow">{screen.title}</h2>
                </div>
                {screen.active.map(|account| view! {
                    <p>{account.signed_in_label}" "<strong>{account.user_name}</strong></p>
                    <p class="subtle">{account.url_label}</p>
                    <p class="subtle" role="status">{icon(Icon::Refresh)}{account.sync_status}</p>
                    {account.error.map(|e| view! { <p class="error" role="alert">{e}</p> })}
                    <div class="toolbar">
                        {button(&account.sync_now, "small")}
                        {account.manage_account.as_ref().map(|c| button(c, "small"))}
                        {button(&account.sign_out, "small")}
                    </div>
                })}
            </div>
        })}
    }
}
