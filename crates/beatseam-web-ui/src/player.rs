//! Now Playing (disc art, seek bar, transport and lyrics) and the mini player.

use beatseam_viewmodel::{Action, AppViewModel, Icon, PlayerControlsModel};
use leptos::prelude::*;

use crate::bridge::act;
use crate::widgets::{control_icon_button, icon, icon_button, part};

#[component]
pub fn NowPlaying(model: RwSignal<AppViewModel>) -> impl IntoView {
    let header = part(model, |m| m.now_playing.as_ref().map(|n| (n.header_title, n.back.clone())));
    let titles = part(model, |m| m.now_playing.as_ref().map(|n| (n.title.clone(), n.up_next_title.clone(), n.is_loading)));
    let art = part(model, |m| m.now_playing.as_ref().map(|n| (n.art.current_art_uri.clone(), n.art.current_turns_per_second > 0.0)));
    let position = part(model, |m| {
        m.now_playing.as_ref().map(|n| (n.position_seconds, n.duration_seconds, n.position_label.clone(), n.duration_label.clone(), n.seek_enabled))
    });
    let controls = part(model, |m| m.now_playing.as_ref().map(|n| n.controls.clone()));
    let lines = part(model, |m| {
        m.now_playing
            .as_ref()
            .and_then(|n| n.lyrics.as_ref().filter(|_| n.lyrics_enabled))
            .map(|l| (l.lines.clone(), l.placeholder, l.error.clone(), l.link_control.clone()))
    });

    view! {
        <section class="pane now-playing" aria-label="Now playing">
            {move || header.get().map(|(title, back)| view! {
                <div class="pane-header">
                    {back.as_ref().map(|c| control_icon_button(c, Icon::Back))}
                    <h2 class="grow">{title}</h2>
                </div>
            })}
            {move || art.get().map(|(uri, spinning)| view! {
                <div class="disc" class:spinning=spinning>
                    {uri.map(|uri| view! { <img src=uri alt=""/> })}
                </div>
            })}
            {move || titles.get().map(|(title, next, loading)| view! {
                <div class="titles">
                    <strong>{title}</strong>
                    {loading.then(|| view! { <span class="subtle" role="status">"Loading..."</span> })}
                    {next.map(|next| view! { <span class="subtle">{format!("Up next: {next}")}</span> })}
                </div>
            })}
            <div class="seek">
                <input
                    type="range"
                    min="0"
                    step="1"
                    aria-label="Seek"
                    aria-valuetext=move || position.get().map(|p| format!("{} of {}", p.2, p.3))
                    max=move || position.get().map_or(0.0, |p| p.1).to_string()
                    prop:value=move || position.get().map_or(0.0, |p| p.0).to_string()
                    disabled=move || !position.get().is_some_and(|p| p.4)
                    on:change=move |e| {
                        if let Ok(position_seconds) = event_target_value(&e).parse() {
                            act(Action::SeekTo { position_seconds });
                        }
                    }
                />
                <div class="times subtle">
                    <span>{move || position.get().map(|p| p.2)}</span>
                    <span>{move || position.get().map(|p| p.3)}</span>
                </div>
            </div>
            {move || controls.get().map(transport)}
            {move || lines.get().map(|(lines, placeholder, error, link)| view! {
                <div class="lyrics" aria-label="Lyrics">
                    {error.map(|e| view! { <p class="error" role="alert">{e}</p> })}
                    {placeholder.map(|p| view! { <p class="subtle">{p}</p> })}
                    {link.map(|c| control_icon_button(&c, Icon::Subtitles))}
                    {lines.into_iter().map(|line| {
                        let seek = line.seek_action.clone();
                        view! {
                            <button
                                class="line"
                                class:current=line.is_current
                                style:opacity=line.opacity.to_string()
                                disabled=seek.is_none()
                                on:click=move |_| if let Some(action) = seek.clone() { act(action) }
                            >
                                <span>{line.text}</span>
                                {line.translation.map(|t| view! { <span class="subtle">{t}</span> })}
                            </button>
                        }
                    }).collect_view()}
                </div>
            })}
        </section>
    }
}

fn transport(c: PlayerControlsModel) -> impl IntoView {
    view! {
        <div class="transport">
            {icon_button(c.shuffle_icon, c.shuffle_label.to_owned(), c.toggle_shuffle, !c.disabled, Some(c.shuffle_enabled))}
            {control_icon_button(&c.previous, Icon::SkipPrevious)}
            {control_icon_button(&c.play_pause, Icon::Play)}
            {control_icon_button(&c.next, Icon::SkipNext)}
            {icon_button(c.loop_icon, c.loop_label.to_owned(), c.cycle_loop, !c.disabled, Some(c.loop_active))}
        </div>
        {c.show_volume_button.then(|| volume(c.volume, c.volume_min, c.volume_max, c.volume_icon))}
    }
}

pub fn volume(value: f64, min: f64, max: f64, glyph: Icon) -> impl IntoView {
    view! {
        <label class="volume">
            {icon(glyph)}
            <input
                type="range"
                aria-label="Volume"
                min=min.to_string()
                max=max.to_string()
                step="0.01"
                prop:value=value.to_string()
                on:change=move |e| {
                    if let Ok(volume) = event_target_value(&e).parse() {
                        act(Action::SetVolume { volume });
                    }
                }
            />
        </label>
    }
}

#[component]
pub fn MiniPlayer(model: RwSignal<AppViewModel>) -> impl IntoView {
    let track = part(model, |m| {
        let p = &m.mini_player;
        (p.title.clone(), p.artist.clone(), p.art_uri.clone(), p.is_playing, p.is_loading)
    });
    let progress = part(model, |m| m.mini_player.progress);
    let shown = part(model, |m| !m.mini_player.title.is_empty() && !m.layout.now_playing_docked);
    view! {
        <Show when=move || shown.get()>
            <div class="mini-player" role="region" aria-label="Player">
                <div class="progress" style:width=move || format!("{}%", progress.get() * 100.0)></div>
                {move || {
                    let (title, artist, art, playing, loading) = track.get();
                    let name = format!("Open now playing: {title}");
                    view! {
                        <button class="row grow" aria-label=name on:click=move |_| act(Action::OpenNowPlaying)>
                            {art.map(|uri| view! { <img class="art" src=uri alt=""/> })}
                            <span class="grow names">
                                <span class="title">{title}</span>
                                <span class="subtle">{if loading { Some("Loading...".to_owned()) } else { artist }}</span>
                            </span>
                        </button>
                        {icon_button(Icon::SkipPrevious, "Previous".to_owned(), Action::PreviousTrack, true, None)}
                        {icon_button(if playing { Icon::Pause } else { Icon::Play }, if playing { "Pause" } else { "Play" }.to_owned(), Action::PlayPause, true, None)}
                        {icon_button(Icon::SkipNext, "Next".to_owned(), Action::NextTrack, true, None)}
                    }
                }}
            </div>
        </Show>
    }
}
