//! The Now Playing screen's view model: title / up-next text, the crossfade art state, seek bar readouts,
//! lyrics line states and the transport controls.

use beatseam_app::{AppState, FastDisplay, compute_fast_display};
use beatseam_core::library_store::{LoopMode, TrackRecord, track_display_name};
use beatseam_core::lyrics::ParsedLyrics;
use beatseam_core::metadata::format_track_title;
use beatseam_core::playback::{PlaylistPlayerState, TrackPlayerStatus};

use crate::actions::{Action, Control, Icon};
use crate::crossfade_art::{CrossfadeArtModel, LOADING_TURNS_PER_SECOND, NOW_PLAYING_ART_SIZE, TURNS_PER_SONG};
use crate::format::format_seconds;
use crate::screens::app::{AppExtras, PaneState};

/// Everything the Now Playing / mini player screens derive from the current playback position and track context.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaybackDisplay {
    pub current_title: Option<String>,
    pub current_name: String,
    pub current_artist: Option<String>,
    pub up_next_title: Option<String>,
    pub lyrics_track_key: Option<String>,
    pub outgoing_art_uri: Option<String>,
    pub incoming_art_uri: Option<String>,
    pub is_crossfading: bool,
    pub is_loading: bool,
    pub is_playing: bool,
    pub current_turns_per_second: f64,
    pub fast: FastDisplay,
}

fn track_by_id<'a>(state: &'a AppState, file_id: &str) -> Option<&'a TrackRecord> {
    state.navigation.playing_context.as_ref()?.tracks.iter().find(|t| t.file_id == file_id)
}

pub(crate) fn derive_playback_display(state: &AppState, live: &PlaylistPlayerState, extras: &AppExtras) -> PlaybackDisplay {
    let pending = live.pending_crossfade_file_ids.as_ref();
    let now_playing_track = live.current_file_id.as_deref().and_then(|id| track_by_id(state, id));
    let next_track = extras.next_file_id.as_deref().and_then(|id| track_by_id(state, id));
    let pending_outgoing_track = pending.and_then(|p| track_by_id(state, &p.outgoing));
    let pending_incoming_track = pending.and_then(|p| track_by_id(state, &p.incoming));

    let outgoing_track = pending_outgoing_track.or(now_playing_track);
    let incoming_track = pending_incoming_track.or(next_track);

    let settled_current_key = extras.settled_current_file_id.as_deref().or_else(|| outgoing_track.map(|t| t.file_id.as_str()));
    let settled_next_key = extras.settled_next_file_id.as_deref().or_else(|| incoming_track.map(|t| t.file_id.as_str()));
    let settled_current_track = settled_current_key.and_then(|id| track_by_id(state, id));
    let settled_next_track = settled_next_key.and_then(|id| track_by_id(state, id));
    let settled_current_metadata = settled_current_key.and_then(|id| extras.tracks.get(id)).and_then(|d| d.metadata.as_ref());
    let settled_next_metadata = settled_next_key.and_then(|id| extras.tracks.get(id)).and_then(|d| d.metadata.as_ref());

    let current_title = if let Some(track) = settled_current_track {
        Some(format_track_title(settled_current_metadata, track))
    } else if let Some(track) = outgoing_track {
        Some(format_track_title(None, track))
    } else if live.current_file_id.is_some() {
        Some("Loading.".to_owned())
    } else {
        None
    };
    let current_name = if let Some(track) = settled_current_track {
        settled_current_metadata.and_then(|m| m.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| track_display_name(track).to_owned())
    } else if let Some(track) = outgoing_track {
        track_display_name(track).to_owned()
    } else if live.current_file_id.is_some() {
        "Loading.".to_owned()
    } else {
        String::new()
    };
    let current_artist = settled_current_metadata.and_then(|m| {
        let joined = m.artists.join(", ");
        (!joined.is_empty()).then_some(joined)
    });
    let up_next_title = settled_next_track.map(|track| format_track_title(settled_next_metadata, track));
    let lyrics_track_key = if pending.is_some() { incoming_track.map(|t| t.file_id.clone()) } else { outgoing_track.map(|t| t.file_id.clone()) };

    let outgoing_art_uri = outgoing_track.and_then(|t| extras.tracks.get(&t.file_id)).and_then(|d| d.cover_art_uri.clone());
    let incoming_art_uri = incoming_track.and_then(|t| extras.tracks.get(&t.file_id)).and_then(|d| d.cover_art_uri.clone());

    let is_crossfading = pending.is_some();
    let is_loading = live.is_loading_for_playback;
    let is_playing = is_crossfading || live.track.status == TrackPlayerStatus::Playing;
    let current_turns_per_second = if is_loading {
        LOADING_TURNS_PER_SECOND
    } else if !is_playing {
        0.0
    } else if live.track.duration_seconds > 0.0 {
        TURNS_PER_SONG / live.track.duration_seconds
    } else {
        0.0
    };
    let fast = compute_fast_display(live, state.settings.values.crossfade_seconds);

    PlaybackDisplay {
        current_title,
        current_name,
        current_artist,
        up_next_title,
        lyrics_track_key,
        outgoing_art_uri,
        incoming_art_uri,
        is_crossfading,
        is_loading,
        is_playing,
        current_turns_per_second,
        fast,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlayerControlsModel {
    pub loop_mode: LoopMode,
    pub loop_icon: Icon,
    pub loop_active: bool,
    pub loop_label: &'static str,
    pub cycle_loop: Action,
    pub shuffle_enabled: bool,
    pub shuffle_icon: Icon,
    pub shuffle_label: &'static str,
    pub toggle_shuffle: Action,
    pub previous: Control,
    pub play_pause: Control,
    pub next: Control,
    pub disabled: bool,
    pub volume: f64,
    pub volume_icon: Icon,
    pub show_volume_button: bool,
    pub volume_min: f64,
    pub volume_max: f64,
}

pub(crate) fn volume_icon(volume: f64) -> Icon {
    if volume <= 0.0 {
        Icon::VolumeOff
    } else if volume < 1.0 / 3.0 {
        Icon::VolumeLow
    } else if volume < 2.0 / 3.0 {
        Icon::VolumeMedium
    } else {
        Icon::VolumeHigh
    }
}

pub(crate) fn build_player_controls(state: &AppState, live: &PlaylistPlayerState) -> PlayerControlsModel {
    let loop_mode = live.loop_mode;
    let disabled = live.current_file_id.is_none();
    let is_playing = live.track.status == TrackPlayerStatus::Playing;
    let volume = state.persistence.state.volume;
    let loop_icon = match loop_mode {
        LoopMode::Off | LoopMode::All => Icon::Repeat,
        LoopMode::One => Icon::RepeatOnce,
    };
    let loop_label = match loop_mode {
        LoopMode::Off => "Loop: off",
        LoopMode::All => "Loop: all",
        LoopMode::One => "Loop: one",
    };
    PlayerControlsModel {
        loop_mode,
        loop_icon,
        loop_active: loop_mode != LoopMode::Off,
        loop_label,
        cycle_loop: Action::CycleLoop { from: loop_mode },
        shuffle_enabled: live.shuffle_enabled,
        shuffle_icon: Icon::Shuffle,
        shuffle_label: if live.shuffle_enabled { "Shuffle: on" } else { "Shuffle: off" },
        toggle_shuffle: Action::ToggleShuffle,
        previous: Control::icon(Icon::SkipPrevious, "Previous", Action::PreviousTrack).enabled(!disabled),
        play_pause: Control::icon(if is_playing { Icon::Pause } else { Icon::Play }, if is_playing { "Pause" } else { "Play" }, Action::PlayPause)
            .enabled(!disabled),
        next: Control::icon(Icon::SkipNext, "Next", Action::NextTrack).enabled(!disabled),
        disabled,
        volume,
        volume_icon: volume_icon(volume),
        show_volume_button: state.settings.values.show_volume_button_on_now_playing,
        volume_min: 0.0,
        volume_max: 1.0,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsLineModel {
    pub index: usize,
    pub text: String,
    pub translation: Option<String>,
    pub time_seconds: Option<f64>,
    pub is_current: bool,
    pub opacity: f32,
    /// Opacity of the translation line when present (always `0.75 * opacity`).
    pub translation_opacity: Option<f32>,
    /// Tap-to-seek action for a timed line; `None` for plain/unsynced text.
    pub seek_action: Option<Action>,
}

/// The last timed line at or before `position_seconds` - mirrors `currentLyricsLineIndex` in LyricsSection.tsx.
pub fn current_lyrics_line_index(lines: &[LyricsLineModel], position_seconds: f64) -> Option<usize> {
    let mut result = None;
    for (i, line) in lines.iter().enumerate() {
        if let Some(t) = line.time_seconds
            && t <= position_seconds
        {
            result = Some(i);
        }
    }
    result
}

fn lyrics_line_opacity(index: usize, current_index: Option<usize>) -> f32 {
    match current_index {
        None => 1.0,
        Some(current) if index == current => 1.0,
        Some(current) if index < current => 0.35,
        Some(current) => {
            let lines_ahead = (index - current) as f32;
            (1.0 - lines_ahead * 0.15).max(0.3)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsModel {
    pub track_file_id: String,
    pub loading: bool,
    /// False when there are no assigned lyrics (placeholder + optional "Link a lyrics file").
    pub available: bool,
    pub placeholder: Option<&'static str>,
    pub link_control: Option<Control>,
    pub error: Option<String>,
    pub synced: bool,
    pub current_line_index: Option<usize>,
    pub lines: Vec<LyricsLineModel>,
    pub editor_open: bool,
    pub picker_open: bool,
    pub read_only: bool,
}

#[allow(clippy::too_many_arguments)]
fn build_lyrics_body(
    track_file_id: &str,
    parsed: Option<&ParsedLyrics>,
    loading: bool,
    read_only: bool,
    error: Option<String>,
    position_seconds: f64,
    editor_open: bool,
    picker_open: bool,
) -> LyricsModel {
    if loading {
        return LyricsModel {
            track_file_id: track_file_id.to_owned(),
            loading: true,
            available: false,
            placeholder: None,
            link_control: None,
            error,
            synced: false,
            current_line_index: None,
            lines: Vec::new(),
            editor_open,
            picker_open,
            read_only,
        };
    }
    let Some(parsed) = parsed else {
        let link_control = (!read_only).then(|| Control::icon(Icon::Subtitles, "Link a lyrics file", Action::OpenLyricsPicker));
        return LyricsModel {
            track_file_id: track_file_id.to_owned(),
            loading: false,
            available: false,
            placeholder: Some("Lyrics are not available for this song."),
            link_control,
            error,
            synced: false,
            current_line_index: None,
            lines: Vec::new(),
            editor_open,
            picker_open,
            read_only,
        };
    };
    let mut lines: Vec<LyricsLineModel> = parsed
        .lines
        .iter()
        .enumerate()
        .map(|(index, line)| LyricsLineModel {
            index,
            text: line.text.clone(),
            translation: line.translation.clone(),
            time_seconds: line.time_seconds,
            is_current: false,
            opacity: 1.0,
            translation_opacity: line.translation.as_ref().map(|_| 0.75),
            seek_action: line.time_seconds.map(|t| Action::SeekTo { position_seconds: t }),
        })
        .collect();
    let current_index = if parsed.synced { current_lyrics_line_index(&lines, position_seconds) } else { None };
    for line in &mut lines {
        line.is_current = current_index == Some(line.index);
        line.opacity = lyrics_line_opacity(line.index, if parsed.synced { current_index } else { None });
        line.translation_opacity = line.translation.as_ref().map(|_| line.opacity * 0.75);
    }
    LyricsModel {
        track_file_id: track_file_id.to_owned(),
        loading: false,
        available: true,
        placeholder: None,
        link_control: None,
        error,
        synced: parsed.synced,
        current_line_index: current_index,
        lines,
        editor_open,
        picker_open,
        read_only,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct NowPlayingModel {
    pub title: String,
    pub up_next_title: Option<String>,
    pub lyrics_track_key: Option<String>,
    pub lyrics_enabled: bool,
    pub lyrics: Option<LyricsModel>,
    pub art: CrossfadeArtModel,
    pub is_loading: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub position_label: String,
    pub duration_label: String,
    pub progress_fraction: f32,
    pub seek_enabled: bool,
    /// True when the player has nothing loaded (transport buttons disabled, "Nothing playing").
    pub disabled: bool,
    /// Narrow tier overlay shows a Back control; docked panes show a plain "Now Playing" title.
    pub docked: bool,
    pub back: Option<Control>,
    pub header_title: &'static str,
    pub controls: PlayerControlsModel,
    pub editor_open: bool,
    pub picker_open: bool,
}

pub fn build_now_playing(state: &AppState, live: &PlaylistPlayerState, extras: &AppExtras, pane: PaneState) -> NowPlayingModel {
    let display = derive_playback_display(state, live, extras);
    let docked = pane.now_playing_docked;
    let art = CrossfadeArtModel::new(
        NOW_PLAYING_ART_SIZE,
        display.outgoing_art_uri.clone(),
        display.incoming_art_uri.clone(),
        display.fast.outgoing_gain as f32,
        display.fast.incoming_gain as f32,
        display.fast.outgoing_progress as f32,
        display.current_turns_per_second,
    );
    let position_seconds = display.fast.display_position_seconds;
    let duration_seconds = display.fast.display_duration_seconds;
    let progress_fraction = if duration_seconds > 0.0 { (position_seconds / duration_seconds).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let read_only = extras.server_status.as_ref().is_some_and(|s| s.active && s.is_admin == Some(false));
    let lyrics = if state.settings.values.lyrics_enabled {
        display.lyrics_track_key.as_ref().map(|key| {
            let details = extras.tracks.get(key);
            build_lyrics_body(
                key,
                details.and_then(|d| d.lyrics.as_ref()),
                details.is_some_and(|d| d.lyrics_loading),
                read_only,
                extras.lyrics_error.clone(),
                position_seconds,
                state.navigation.lyrics_editor_open,
                state.navigation.lyrics_picker_open,
            )
        })
    } else {
        None
    };
    NowPlayingModel {
        title: display.current_title.clone().unwrap_or_else(|| "Nothing playing".to_owned()),
        up_next_title: display.up_next_title.clone(),
        lyrics_track_key: display.lyrics_track_key.clone(),
        lyrics_enabled: state.settings.values.lyrics_enabled,
        lyrics,
        art,
        is_loading: display.is_loading,
        position_seconds,
        duration_seconds,
        position_label: format_seconds(position_seconds),
        duration_label: format_seconds(duration_seconds),
        progress_fraction,
        // A seek mid-crossfade would target the outgoing source while the bar shows the incoming track.
        // Seeking away is the way out of a long wait for data, so only a track that isn't there yet blocks it.
        seek_enabled: !display.is_crossfading && !(display.is_loading && live.track.status == TrackPlayerStatus::Loading) && live.current_file_id.is_some(),
        disabled: live.current_file_id.is_none(),
        docked,
        back: (!docked).then(|| Control::icon(Icon::Back, "Now Playing", Action::CloseNowPlaying)),
        header_title: "Now Playing",
        controls: build_player_controls(state, live),
        editor_open: state.navigation.lyrics_editor_open,
        picker_open: state.navigation.lyrics_picker_open,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use beatseam_app::{AppState, PlaylistContext};
    use beatseam_core::file_access::GrantedRoot;
    use beatseam_core::library_store::{PlaylistRecord, TrackRecord};
    use beatseam_core::lyrics::{LyricLine, ParsedLyrics, Tags};
    use beatseam_core::metadata::TrackMetadata;
    use beatseam_core::playback::{PendingIncoming, PlaylistPlayerState, TrackPlayerState, TrackPlayerStatus};

    use crate::actions::Action;
    use crate::layout::{ViewportTier, pane_layout};
    use crate::screens::track_list::TrackDetails;

    use super::*;

    fn track(id: &str) -> TrackRecord {
        TrackRecord { file_id: id.into(), root_id: "r".into(), relative_path: format!("{id}.mp3"), size_bytes: 1, last_modified_ms: 1.0, missing: false }
    }

    fn meta(id: &str, title: &str, artist: &str, duration: f64) -> TrackMetadata {
        TrackMetadata {
            file_id: id.into(),
            title: Some(title.into()),
            artists: vec![artist.into()],
            album: Some("Album".into()),
            duration_seconds: Some(duration),
            size_bytes: 1,
            last_modified_ms: 1.0,
            parser_version: 1,
            content_hash: None,
        }
    }

    fn state_with_tracks() -> AppState {
        let mut state = AppState::default();
        let playlist =
            PlaylistRecord { id: "p".into(), root_id: "r".into(), file_id: "p".into(), name: "Mix".into(), track_file_ids: vec!["a".into(), "b".into()] };
        let tracks = vec![track("a"), track("b")];
        state.navigation.playlist_screen_opened(PlaylistContext { root: GrantedRoot::new("r", "Music"), playlist: playlist.clone(), tracks: tracks.clone() });
        state.navigation.playing_context_set(Some(PlaylistContext { root: GrantedRoot::new("r", "Music"), playlist, tracks }));
        state
    }

    fn live(status: TrackPlayerStatus, position: f64, duration: f64, pending: Option<PendingIncoming>) -> PlaylistPlayerState {
        PlaylistPlayerState {
            total_tracks: 2,
            position: 0,
            current_file_id: Some("a".into()),
            loop_mode: LoopMode::All,
            shuffle_enabled: true,
            track: TrackPlayerState { status, is_audible: true, position_seconds: position, duration_seconds: duration, pending_incoming: pending },
            pending_crossfade_file_ids: None,
            is_loading_for_playback: false,
        }
    }

    fn extras() -> AppExtras {
        AppExtras {
            next_file_id: Some("b".into()),
            tracks: HashMap::from([
                (
                    "a".into(),
                    TrackDetails {
                        metadata: Some(meta("a", "First Song", "Artist A", 200.0)),
                        cover_art_uri: Some("file://a.png".into()),
                        ..Default::default()
                    },
                ),
                (
                    "b".into(),
                    TrackDetails {
                        metadata: Some(meta("b", "Second Song", "Artist B", 240.0)),
                        cover_art_uri: Some("file://b.png".into()),
                        ..Default::default()
                    },
                ),
            ]),
            ..Default::default()
        }
    }

    fn pane() -> PaneState {
        PaneState::from(pane_layout(ViewportTier::Narrow, false, true))
    }

    #[test]
    fn derives_title_up_next_progress_and_controls() {
        let state = state_with_tracks();
        let live = live(TrackPlayerStatus::Playing, 50.0, 200.0, None);
        let model = build_now_playing(&state, &live, &extras(), pane());
        assert_eq!(model.title, "First Song \u{2022} Artist A");
        assert_eq!(model.up_next_title.as_deref(), Some("Second Song \u{2022} Artist B"));
        assert_eq!((model.position_label.as_str(), model.duration_label.as_str()), ("0:50", "3:20"));
        assert!((model.progress_fraction - 0.25).abs() < 1e-6);
        assert!(model.seek_enabled && !model.disabled && !model.docked && model.back.is_some());
        assert_eq!(model.controls.play_pause.label, "Pause");
        assert_eq!(model.controls.loop_label, "Loop: all");
        assert!(model.controls.loop_active && model.controls.shuffle_enabled);
        assert_eq!(model.controls.loop_icon, Icon::Repeat);
        assert_eq!(model.art.current_art_uri.as_deref(), Some("file://a.png"));
        assert_eq!(model.art.next_art_uri.as_deref(), Some("file://b.png"));
        assert!(!model.art.crossfading && !model.art.tonearm_lifted);
        assert!((model.art.current_turns_per_second - 30.0 / 200.0).abs() < 1e-12);
    }

    #[test]
    fn crossfade_switches_the_displayed_timeline_and_forces_the_tonearm_out() {
        let state = state_with_tracks();
        let mut live = live(
            TrackPlayerStatus::Playing,
            190.0,
            200.0,
            Some(PendingIncoming { position_seconds: 4.0, duration_seconds: 240.0, fade_duration_seconds: 8.0 }),
        );
        live.pending_crossfade_file_ids = Some(beatseam_core::playback::CrossfadeFileIds { outgoing: "a".into(), incoming: "b".into() });
        let mut extras = extras();
        // The settled title mirrors the incoming track during a manual skip / natural crossfade once settled.
        extras.settled_current_file_id = Some("b".into());
        extras.settled_next_file_id = None;
        let model = build_now_playing(&state, &live, &extras, pane());
        assert_eq!(model.position_label, "0:04");
        assert_eq!(model.duration_label, "4:00");
        assert_eq!(model.lyrics_track_key.as_deref(), Some("b"));
        assert!(model.art.crossfading);
        assert!((model.art.tonearm_rotation_deg - crate::crossfade_art::tonearm_angle_outer_deg()).abs() < 1e-4);
        assert!(!model.seek_enabled, "seeking is disabled mid-crossfade");
        assert_eq!(model.title, "Second Song \u{2022} Artist B");
    }

    #[test]
    fn renders_lyrics_line_states_and_current_line_index() {
        let state = state_with_tracks();
        let parsed = ParsedLyrics {
            synced: true,
            tags: Tags::new(),
            lines: vec![
                LyricLine::new(Some(0.0), "first"),
                LyricLine { translation: Some("translated".into()), ..LyricLine::new(Some(10.0), "second") },
                LyricLine::new(Some(20.0), "third"),
                LyricLine::new(Some(30.0), "fourth"),
            ],
        };
        let mut extras = extras();
        extras.tracks.get_mut("a").unwrap().lyrics = Some(parsed);
        let live = live(TrackPlayerStatus::Playing, 12.0, 200.0, None);
        let model = build_now_playing(&state, &live, &extras, pane());
        let lyrics = model.lyrics.as_ref().unwrap();
        assert!(lyrics.available && lyrics.synced);
        assert_eq!(lyrics.current_line_index, Some(1));
        assert!(lyrics.lines[1].is_current);
        assert_eq!(lyrics.lines[0].opacity, 0.35);
        assert_eq!(lyrics.lines[1].opacity, 1.0);
        assert!((lyrics.lines[2].opacity - 0.85).abs() < 1e-6);
        assert!((lyrics.lines[3].opacity - 0.7).abs() < 1e-6);
        assert!((lyrics.lines[1].translation_opacity.unwrap() - 0.75).abs() < 1e-6);
        assert_eq!(lyrics.lines[2].seek_action, Some(Action::SeekTo { position_seconds: 20.0 }));
        assert_eq!(current_lyrics_line_index(&lyrics.lines, 25.0), Some(2));
        assert_eq!(current_lyrics_line_index(&lyrics.lines, -1.0), None);
    }

    #[test]
    fn unsynced_and_missing_lyrics_show_placeholders() {
        let state = state_with_tracks();
        let live = live(TrackPlayerStatus::Playing, 5.0, 200.0, None);
        let model = build_now_playing(&state, &live, &extras(), pane());
        let lyrics = model.lyrics.as_ref().unwrap();
        assert!(!lyrics.available && !lyrics.loading);
        assert_eq!(lyrics.placeholder, Some("Lyrics are not available for this song."));
        assert!(lyrics.link_control.is_some());

        let mut state2 = state.clone();
        state2.settings.values.lyrics_enabled = false;
        let model = build_now_playing(&state2, &live, &extras(), pane());
        assert!(model.lyrics.is_none());

        let mut extras2 = extras();
        extras2.tracks.get_mut("a").unwrap().lyrics = Some(ParsedLyrics { synced: false, tags: Tags::new(), lines: vec![LyricLine::new(None, "plain")] });
        let model = build_now_playing(&state, &live, &extras2, pane());
        let lyrics = model.lyrics.as_ref().unwrap();
        assert!(lyrics.available && !lyrics.synced);
        assert_eq!(lyrics.current_line_index, None);
        assert_eq!(lyrics.lines[0].opacity, 1.0);
        assert_eq!(lyrics.lines[0].seek_action, None);
    }

    #[test]
    fn an_empty_player_titles_everything_gracefully_and_disables_transport() {
        let state = AppState::default();
        let mut live = live(TrackPlayerStatus::Idle, 0.0, 0.0, None);
        live.current_file_id = None;
        let model = build_now_playing(&state, &live, &AppExtras::default(), PaneState::from(pane_layout(ViewportTier::Medium, false, false)));
        assert_eq!(model.title, "Nothing playing");
        assert!(model.disabled && !model.seek_enabled && model.controls.disabled);
        assert!(model.docked && model.back.is_none());
        assert!(!model.controls.previous.enabled && !model.controls.next.enabled && !model.controls.play_pause.enabled);
        assert_eq!(model.controls.play_pause.label, "Play");
    }
}
