//! Timing lyrics by hand: the current line is marked by clicking it or with the keyboard, as in the desktop app.

use beatseam_viewmodel::screens::lyrics_sync::EDGE_SEEK_STEP_SECONDS;
use beatseam_viewmodel::{Action, AppViewModel, EdgeZoneModel, Icon, LyricsSyncModel};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::bridge::act;
use crate::widgets::{icon, icon_button, part};

/// A slice of the open sync screen: redraws only when that changes, so the ticking position doesn't replace the buttons.
fn sync<T>(model: RwSignal<AppViewModel>, pick: impl Fn(&LyricsSyncModel) -> T + Send + Sync + 'static) -> Memo<Option<T>>
where
    T: PartialEq + Send + Sync + 'static,
{
    part(model, move |m| m.lyrics_sync.as_ref().map(&pick))
}

/// Down marks a break and Up goes back (the way the text scrolls), Left and Right seek, Delete drops the line.
fn key_action(key: &str, shift: bool) -> Option<Action> {
    let seek = if shift { 10.0 } else { 5.0 };
    Some(match key {
        "Enter" | " " => Action::SyncMark,
        "ArrowDown" => Action::SyncBreak,
        "ArrowUp" => Action::SyncBack,
        "ArrowLeft" => Action::SyncSeekBy { delta_seconds: -seek },
        "ArrowRight" => Action::SyncSeekBy { delta_seconds: seek },
        "Delete" | "Backspace" => Action::SyncSkip,
        _ => return None,
    })
}

#[component]
pub fn LyricsSync(model: RwSignal<AppViewModel>) -> impl IntoView {
    let open = part(model, |m| m.lyrics_sync.is_some());
    view! {
        <Show when=move || open.get()><SyncScreen model/></Show>
    }
}

#[component]
fn SyncScreen(model: RwSignal<AppViewModel>) -> impl IntoView {
    let keys = window_event_listener(ev::keydown, |event| {
        let Some(action) = key_action(&event.key(), event.shift_key()) else { return };
        if event.ctrl_key() || event.alt_key() || event.meta_key() {
            return;
        }
        // Save and Cancel keep Enter and Space, so that they can be pressed from the keyboard.
        let on_own_button =
            event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|t| t.closest("[data-own-keys]").ok().flatten().is_some());
        if on_own_button && action == Action::SyncMark {
            return;
        }
        event.prevent_default();
        act(action);
    });
    on_cleanup(move || keys.remove());

    let progress = sync(model, |s| s.progress_label.clone());
    let position = sync(model, |s| (s.position_label.clone(), s.duration_label.clone()));
    let lines = sync(model, |s| (s.finished, s.all_lines_synced_label, s.previous_text.clone(), s.current_text.clone(), s.upcoming.clone()));
    let edges = sync(model, |s| (s.edge_backward.clone(), s.edge_forward.clone()));
    let legend = sync(model, |s| s.legend.clone());
    let controls = sync(model, |s| (s.back.clone(), s.skip_line.clone(), s.insert_break.clone(), s.saving));
    let edge = |zone: EdgeZoneModel, class: &'static str| {
        let delta_seconds = f64::from(zone.direction) * EDGE_SEEK_STEP_SECONDS;
        view! {
            <button class=class aria-label=zone.accessibility_label disabled=zone.disabled on:click=move |_| act(Action::SyncSeekBy { delta_seconds })>
                {match zone.preview_label { Some(label) => label.into_any(), None => icon(zone.icon).into_any() }}
            </button>
        }
    };
    view! {
        <div class="overlay sync" role="dialog" aria-label="Sync lyrics">
            <div class="pane-header">
                <h2 class="grow">"Sync lyrics"</h2>
                <span class="subtle">{move || progress.get()}</span>
            </div>
            <p class="subtle">{move || position.get().map(|(at, of)| format!("{at} / {of}"))}</p>
            <div class="sync-stage">
                {move || edges.get().map(|(backward, _)| edge(backward, "sync-edge"))}
                <div class="sync-lines">
                    {move || lines.get().map(|(finished, done, previous, current, upcoming)| {
                        if finished {
                            return view! { <p class="sync-done">{icon(Icon::Check)}<strong>{done}</strong></p> }.into_any();
                        }
                        view! {
                            <p class="subtle">{previous}</p>
                            <button class="sync-current" aria-label=format!("Current line: {current}") on:click=|_| act(Action::SyncMark)>{current.clone()}</button>

                            {upcoming.into_iter().map(|line| view! { <p class="subtle">{line}</p> }).collect_view()}
                        }.into_any()
                    })}
                </div>
                {move || edges.get().map(|(_, forward)| edge(forward, "sync-edge"))}
            </div>
            <ul class="sync-legend">
                {move || legend.get().unwrap_or_default().into_iter().map(|item| view! {
                    <li title=item.description>{icon(item.icon)}<span>{item.label}</span></li>
                }).collect_view()}
            </ul>
            {move || controls.get().map(|(back, skip, insert_break, saving)| view! {
                <div class="sync-controls">
                    <button class="small" data-own-keys="" disabled=saving on:click=|_| act(Action::SyncSave)>"Save"</button>
                    <button class="small" data-own-keys="" disabled=saving on:click=|_| act(Action::SyncCancel)>"Cancel"</button>
                    {icon_button(Icon::Undo, back.label, back.action, back.enabled, None)}
                    {icon_button(Icon::Delete, skip.label, skip.action, skip.enabled, None)}
                    {icon_button(Icon::PlaylistPlus, insert_break.label, insert_break.action, insert_break.enabled, None)}
                </div>
            })}
        </div>
    }
}
