//! The playlist pane: search, the toolbar and the track list.

use beatseam_viewmodel::{AppViewModel, Icon, TrackRowModel};
use leptos::prelude::*;

use crate::bridge::{act, search, search_query};
use crate::widgets::{button, control_icon_button, icon, part};

#[component]
pub fn Playlist(model: RwSignal<AppViewModel>) -> impl IntoView {
    // The header, search box and list are separate parts, so typing keeps its focus and the list its scroll.
    let header = part(model, |m| {
        m.playlist.as_ref().map(|p| {
            (
                p.title.clone(),
                p.root_name.clone(),
                p.back.clone(),
                p.toolbar_extra.clone(),
                p.track_list.toolbar.clone(),
                p.track_list.selected_count_label.clone(),
                p.add_track_dialog_action.clone(),
            )
        })
    });
    let open = part(model, |m| m.playlist.as_ref().map(|p| (p.root_id.clone(), p.playlist_id.clone(), p.track_list.search_placeholder)));
    let rows = part(model, |m| m.playlist.as_ref().map(|p| p.track_list.rows.clone()).unwrap_or_default());
    let notes = part(model, |m| m.playlist.as_ref().map(|p| (p.notice.clone(), p.empty_message.clone())));
    let placeholder = part(model, |m| m.layout.playlist_placeholder.clone());

    view! {
        <section class="pane playlist" aria-label="Tracks">
            {move || header.get().map(|(title, root_name, back, extra, toolbar, selected, add)| view! {
                <div class="pane-header">
                    {control_icon_button(&back, Icon::Back)}
                    <div class="grow">
                        <h2>{title}</h2>
                        <span class="subtle">{root_name}</span>
                    </div>
                </div>
                <div class="toolbar">
                    {extra.iter().map(|c| button(c, "small")).collect_view()}
                    {selected.map(|s| view! { <span class="subtle">{s}</span> })}
                    {toolbar.iter().map(|c| button(c, "small")).collect_view()}
                    {add.map(|action| view! { <button class="small" on:click=move |_| act(action.clone())>"Add to playlist"</button> })}
                </div>
            })}
            {move || open.get().map(|(_, _, hint)| view! {
                <input class="search" type="search" placeholder=hint aria-label=hint prop:value=search_query() on:input=move |e| search(event_target_value(&e))/>
            })}
            {move || notes.get().and_then(|(notice, _)| notice).map(|n| view! { <p class="subtle" role="status">{n}</p> })}
            <ul class="tracks">
                <For each=move || rows.get() key=|row| format!("{row:?}") children=track/>
            </ul>
            {move || notes.get().and_then(|(_, empty)| empty).map(|m| view! { <p class="subtle">{m}</p> })}
            {move || placeholder.get().filter(|_| header.with(Option::is_none)).map(|m| view! { <p class="subtle">{m}</p> })}
        </section>
    }
}

fn track(row: TrackRowModel) -> impl IntoView {
    let action = row.primary_action.clone();
    let art = match row.art_uri {
        Some(uri) => view! { <img class="art" src=uri alt="" loading="lazy"/> }.into_any(),
        None => view! { <span class="art placeholder">{icon(Icon::MusicNote)}</span> }.into_any(),
    };
    view! {
        <li class="track" class:current=row.is_current class:missing=row.is_missing>
            {row.insert_before.as_ref().map(|c| button(c, "small"))}
            <button
                class="row"
                aria-current=row.is_current.then_some("true")
                aria-pressed=row.reorder_mode.then(|| row.is_selected.to_string())
                on:click=move |_| act(action.clone())
            >
                {art}
                <span class="grow names">
                    <span class="title">{row.title}</span>
                    <span class="subtle">{row.subtitle}</span>
                </span>
                {row.is_loading.then(|| view! { <span class="subtle">"Loading..."</span> })}
                {row.is_playing.then(|| icon(Icon::VolumeHigh))}
                {row.has_lyrics.then(|| view! { <span title="Has lyrics">{icon(Icon::Subtitles)}</span> })}
                <span class="subtle">{row.duration_label}</span>
            </button>
            {row.add_to_playlist.as_ref().map(|c| control_icon_button(c, Icon::Plus))}
            {row.insert_after.as_ref().map(|c| button(c, "small"))}
        </li>
    }
}
