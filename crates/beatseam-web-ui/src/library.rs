//! The library pane: what to continue from another device, then each root's playlists.

use beatseam_viewmodel::{AppViewModel, Icon, LibraryModel, RootSectionModel};
use leptos::prelude::*;

use crate::bridge::act;
use crate::widgets::{button, icon, part};

#[component]
pub fn Library(model: RwSignal<AppViewModel>) -> impl IntoView {
    let library = part(model, |m| m.library.clone());
    view! { <section class="pane library" aria-label="Library">{move || library.get().map(contents)}</section> }
}

fn contents(library: LibraryModel) -> impl IntoView {
    let loading = library.is_loading_roots.then(|| view! { <p class="subtle" role="status">{library.loading_message}</p> });
    let cards = library
        .continue_elsewhere
        .into_iter()
        .map(|card| {
            let action = card.action.clone();
            view! {
                <button class="card" on:click=move |_| act(action.clone())>
                    <span class="subtle">{card.heading}</span>
                    <strong>{card.title}</strong>
                    <span class="subtle">{card.meta}</span>
                </button>
            }
        })
        .collect_view();
    view! {
        <h2>{library.title}</h2>
        {library.error.map(|e| view! { <p class="error" role="alert">{e}</p> })}
        {library.continue_error.map(|e| view! { <p class="error" role="alert">{e}</p> })}
        {loading}
        {cards}
        {library.roots.into_iter().map(root).collect_view()}
    }
}

fn root(root: RootSectionModel) -> impl IntoView {
    let automatic = root
        .automatic
        .into_iter()
        .map(|entry| {
            let action = entry.action.clone();
            view! {
                <li>
                    <button class="row" class:active=entry.highlighted on:click=move |_| act(action.clone())>
                        {icon(entry.icon)}
                        <span class="grow">{entry.label}</span>
                        {entry.loading.then(|| view! { <span class="subtle">"Loading..."</span> })}
                    </button>
                </li>
            }
        })
        .collect_view();
    let playlists = root
        .playlists
        .into_iter()
        .map(|playlist| {
            let action = playlist.action.clone();
            view! {
                <li>
                    <button class="row" class:active=playlist.is_now_playing on:click=move |_| act(action.clone())>
                        {icon(Icon::PlaylistMusic)}
                        <span class="grow">{playlist.name}</span>
                        <span class="subtle">{playlist.track_count_label}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="root">
            <div class="root-header">
                <h3 class="grow">{root.display_name}</h3>
                {button(&root.rescan, "small")}
                {root.create_playlist.as_ref().map(|c| button(c, "small"))}
                {root.remove_root.as_ref().map(|c| button(c, "small"))}
            </div>
            <ul>{automatic}{playlists}</ul>
            {root.no_playlists_message.map(|m| view! { <p class="subtle">{m}</p> })}
        </div>
    }
}
