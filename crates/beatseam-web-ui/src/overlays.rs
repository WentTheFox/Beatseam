//! The frame: header, panes, and everything drawn over them.

use beatseam_viewmodel::{Action, AppViewModel, Icon, ScreenModel, StepVisualState};
use leptos::prelude::*;

use crate::bridge::{act, toggle_notifications};
use crate::library::Library;
use crate::player::{MiniPlayer, NowPlaying};
use crate::playlist::Playlist;
use crate::settings::{Server, Settings};
use crate::widgets::{button, control_icon_button, icon, part};

#[component]
pub fn App(model: RwSignal<AppViewModel>) -> impl IntoView {
    let colors = part(model, |m| (m.colors.background, m.colors.text, m.colors.subtle_text, m.colors.accent));
    let restoring = part(model, |m| m.screen == ScreenModel::Restoring);
    let library = part(model, |m| m.layout.show_library_pane);
    let playlist = part(model, |m| m.layout.show_playlist_pane);
    let now = part(model, |m| m.now_playing.is_some() && m.layout.show_now_playing_pane);
    let docked = part(model, |m| m.layout.now_playing_docked);
    // The page's own background follows the theme.
    Effect::new(move |_| {
        let (background, text, subtle, accent) = colors.get();
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("style", &format!("--bg:{background};--text:{text};--subtle:{subtle};--accent:{accent}"));
        }
    });
    view! {
        <Show when=move || !restoring.get() fallback=move || view! { <Restoring model/> }>
            <Header model/>
            <main class="panes">
                <Show when=move || library.get()><Library model/></Show>
                <Show when=move || playlist.get()><Playlist model/></Show>
                <Show when=move || now.get() && docked.get()><NowPlaying model/></Show>
            </main>
            <MiniPlayer model/>
            <Show when=move || now.get() && !docked.get()><div class="overlay"><NowPlaying model/></div></Show>
            <Settings model/>
            <Server model/>
            <Notifications model/>
            <LyricsSync model/>
        </Show>
    }
}

#[component]
fn Restoring(model: RwSignal<AppViewModel>) -> impl IntoView {
    let restoring = part(model, |m| m.restoring.clone());
    view! {
        {move || restoring.get().map(|r| view! {
            <div class="restoring" role="status">
                <h1>{r.app_title}</h1>
                <ul>
                    {r.steps.into_iter().map(|step| view! {
                        <li class:subtle=step.state == StepVisualState::Pending>
                            {(step.state == StepVisualState::Done).then(|| icon(Icon::Check))}
                            {step.label}
                        </li>
                    }).collect_view()}
                </ul>
            </div>
        })}
    }
}

#[component]
fn Header(model: RwSignal<AppViewModel>) -> impl IntoView {
    let header = part(model, |m| m.header.clone());
    view! {
        <header>
            <h1 class="grow">"Beatseam"</h1>
            {move || {
                let header = header.get();
                let bell = header.bell.clone();
                view! {
                    {header.lyrics_menu.map(|menu| view! {
                        <details class="menu">
                            <summary aria-label=menu.label title=menu.label>{icon(menu.icon)}</summary>
                            <div>{menu.items.iter().map(|c| button(c, "row")).collect_view()}</div>
                        </details>
                    })}
                    <button class="icon-button" aria-label=bell.label title=bell.label on:click=move |_| toggle_notifications()>
                        {icon(bell.icon)}
                        {bell.badge_text.map(|t| view! { <span class="badge" style:background=bell.badge_color>{t}</span> })}
                    </button>
                    {control_icon_button(&header.settings, Icon::Settings)}
                }
            }}
        </header>
    }
}

#[component]
fn Notifications(model: RwSignal<AppViewModel>) -> impl IntoView {
    let panel = part(model, |m| m.notifications_open.then(|| m.notifications.clone()));
    view! {
        {move || panel.get().map(|panel| view! {
            <div class="notifications" role="dialog" aria-label=panel.panel_title>
                <div class="pane-header">
                    <h2 class="grow">{panel.panel_title}</h2>
                    {button(&panel.clear_all, "small")}
                    <button class="icon-button" aria-label=panel.close.label.clone() on:click=move |_| toggle_notifications()>{icon(Icon::Close)}</button>
                </div>
                {panel.rows.is_empty().then(|| view! { <p class="subtle">{panel.empty_message}</p> })}
                <ul>
                    {panel.rows.into_iter().map(|row| view! {
                        <li class="notification" class:error=row.is_error>
                            {icon(row.icon)}
                            <div class="grow">
                                <strong>{row.title}</strong>
                                <p class="subtle">{row.detail}</p>
                                <span class="subtle">{row.meta_label}</span>
                                {row.show_progress_bar.then(|| view! { <progress max="1" value=row.progress_fraction.map(|f| f.to_string())></progress> })}
                                {row.action.as_ref().map(|c| button(c, "small"))}
                            </div>
                            {control_icon_button(&row.dismiss, Icon::Close)}
                        </li>
                    }).collect_view()}
                </ul>
            </div>
        })}
    }
}

#[component]
fn LyricsSync(model: RwSignal<AppViewModel>) -> impl IntoView {
    let open = part(model, |m| m.lyrics_sync.is_some());
    view! {
        <Show when=move || open.get()>
            <div class="overlay" role="dialog" aria-label="Sync lyrics">
                <p>"Syncing lyrics isn't available in this web app yet."</p>
                <button class="small" on:click=move |_| act(Action::SyncCancel)>"Close"</button>
            </div>
        </Show>
    }
}
