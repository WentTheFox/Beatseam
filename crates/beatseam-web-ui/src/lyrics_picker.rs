//! Choosing the current track's lyrics file from the ones the server has.

use beatseam_viewmodel::{AppViewModel, Icon};
use leptos::prelude::*;

use crate::bridge::act;
use crate::widgets::{button, control_icon_button, icon, part};

#[component]
pub fn LyricsPicker(model: RwSignal<AppViewModel>) -> impl IntoView {
    let open = part(model, |m| m.lyrics_picker.is_some());
    view! {
        <Show when=move || open.get()><Picker model/></Show>
    }
}

#[component]
fn Picker(model: RwSignal<AppViewModel>) -> impl IntoView {
    let picker = part(model, |m| m.lyrics_picker.clone());
    // Outside the model: what is typed only narrows what this page shows.
    let query = RwSignal::new(String::new());
    view! {
        <div class="overlay picker" role="dialog" aria-label="Link Lyrics File">
            {move || picker.get().map(|p| view! {
                <div class="pane-header">
                    <h2 class="grow">{p.title}</h2>
                    {control_icon_button(&p.close, Icon::Close)}
                </div>
            })}
            <input
                type="search"
                aria-label="Search by filename"
                placeholder="Search by filename\u{2026}"
                on:input=move |event| query.set(event_target_value(&event))
            />
            {move || picker.get().map(|p| {
                let needle = query.get().trim().to_lowercase();
                let none_at_all = p.candidates.is_empty();
                let shown: Vec<_> = p.candidates.into_iter().filter(|c| c.name.to_lowercase().contains(&needle)).collect();
                let note = p.busy_message.or_else(|| shown.is_empty().then_some(if none_at_all { p.empty_message } else { p.no_match_message }));
                view! {
                    {p.remove.map(|c| button(&c, "danger"))}
                    {note.map(|text| view! { <p class="subtle" role="status">{text}</p> })}
                    <ul>
                        {shown.into_iter().map(|c| view! {
                            <li>
                                <button class="row" class:active=c.current aria-current=c.current.then_some("true") on:click=move |_| act(c.select.clone())>
                                    {icon(Icon::Subtitles)}
                                    <span>{c.name}</span>
                                </button>
                            </li>
                        }).collect_view()}
                    </ul>
                }
            })}
        </div>
    }
}
