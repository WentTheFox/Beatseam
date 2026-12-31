//! The playlist screen's view model: header, search box/toolbar, track rows and the automatic-playlist notices.

use beatseam_app::{AppState, NavigationState, ScreenState};
use beatseam_core::playback::{PlaylistPlayerState, TrackPlayerStatus};
use beatseam_server_mode::is_user_playlist_id;

use crate::actions::{Action, Control, Icon};
use crate::screens::app::AppExtras;
use crate::screens::track_list::{TrackListModel, TrackListOptions, build_track_list};

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlaylistScreenModel {
    pub root_id: String,
    pub playlist_id: String,
    pub title: String,
    pub root_name: String,
    pub is_virtual: bool,
    pub is_unplaylisted: bool,
    pub is_own: bool,
    pub back: Control,
    pub track_count: usize,
    pub track_list: TrackListModel,
    pub toolbar_extra: Vec<Control>,
    pub notice: Option<String>,
    pub empty_message: Option<String>,
    pub add_track_dialog_action: Option<Action>,
}

fn is_unplaylisted(playlist_id: &str) -> bool {
    playlist_id.starts_with("virtual:") && playlist_id.ends_with(":unplaylisted")
}

fn is_now_playing_playlist(playlist_id: &str) -> bool {
    playlist_id.starts_with("virtual:") && playlist_id.ends_with(":now-playing")
}

pub fn build_playlist_screen(
    state: &AppState,
    live: &PlaylistPlayerState,
    extras: &AppExtras,
    reorder_mode: bool,
    selected_file_ids: Option<&std::collections::HashSet<String>>,
) -> Option<PlaylistScreenModel> {
    let ScreenState::Playlist(context) = &state.navigation.screen else { return None };
    let playlist = &context.playlist;
    let is_virtual = playlist.id.starts_with("virtual:");
    let is_unplaylisted = is_unplaylisted(&playlist.id);
    let is_own = is_user_playlist_id(&playlist.id);
    let current = live.current_file_id.as_deref();
    let is_playing = live.track.status == TrackPlayerStatus::Playing;
    let is_loading = live.is_loading_for_playback;
    let opts = TrackListOptions {
        current_file_id: current,
        is_playing,
        is_loading,
        missing_file_ids: None,
        reorder_mode,
        selected_file_ids,
        allow_reorder: !is_virtual,
        allow_add_to_playlist: is_unplaylisted,
    };
    let ordered = context.ordered_tracks();
    let track_list = build_track_list(&ordered, &extras.tracks, &opts, !is_virtual && !is_own, is_own);

    let toolbar_extra = Vec::new();

    let notice = if is_unplaylisted && state.navigation.is_finding_unplaylisted {
        Some("Finding songs not in a playlist...".to_owned())
    } else if is_now_playing_playlist(&playlist.id) {
        Some("Tracks in the order they are playing.".to_owned())
    } else {
        None
    };
    let empty_message = (ordered.is_empty() && !state.navigation.is_finding_unplaylisted)
        .then(|| if is_unplaylisted { "Every song is in a playlist." } else { "No tracks in this playlist." }.to_owned());

    Some(PlaylistScreenModel {
        root_id: context.root.id.clone(),
        playlist_id: playlist.id.clone(),
        title: playlist.name.clone(),
        root_name: context.root.display_name.clone(),
        is_virtual,
        is_unplaylisted,
        is_own,
        back: Control::icon(Icon::Back, "Back", Action::Back),
        track_count: ordered.len(),
        track_list,
        toolbar_extra,
        notice,
        empty_message,
        add_track_dialog_action: state.navigation.add_to_playlist_track.as_ref().map(|t| Action::PlayTrack { file_id: t.file_id.clone() }),
    })
}

/// Helper for the library view model: the open playlist's id, if a playlist screen is open.
pub fn open_playlist_id(nav: &NavigationState) -> Option<&str> {
    match &nav.screen {
        ScreenState::Playlist(context) => Some(context.playlist.id.as_str()),
        ScreenState::Library => None,
    }
}

#[cfg(test)]
mod tests {
    use beatseam_app::{AppState, PlaylistContext};
    use beatseam_core::file_access::GrantedRoot;
    use beatseam_core::library_store::{PlaylistRecord, TrackRecord};
    use beatseam_core::playback::TrackPlayerState;

    use crate::screens::track_list::TrackDetails;

    use super::*;

    fn track(id: &str) -> TrackRecord {
        TrackRecord { file_id: id.into(), root_id: "r".into(), relative_path: format!("{id}.mp3"), size_bytes: 1, last_modified_ms: 1.0, missing: false }
    }

    fn playlist(id: &str, name: &str, ids: &[&str]) -> PlaylistRecord {
        PlaylistRecord {
            id: id.into(),
            root_id: "r".into(),
            file_id: id.into(),
            name: name.into(),
            track_file_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    fn state_with(playlist: PlaylistRecord, tracks: Vec<TrackRecord>) -> AppState {
        let mut state = AppState::default();
        state.navigation.playlist_screen_opened(PlaylistContext { root: GrantedRoot::new("r", "Music"), playlist, tracks });
        state
    }

    fn live(id: Option<&str>, status: TrackPlayerStatus) -> PlaylistPlayerState {
        PlaylistPlayerState {
            total_tracks: 2,
            position: 0,
            current_file_id: id.map(str::to_owned),
            loop_mode: Default::default(),
            shuffle_enabled: false,
            track: TrackPlayerState {
                status,
                is_audible: status == TrackPlayerStatus::Playing,
                position_seconds: 5.0,
                duration_seconds: 200.0,
                pending_incoming: None,
            },
            pending_crossfade_file_ids: None,
            is_loading_for_playback: false,
        }
    }

    #[test]
    fn normal_playlist_gets_back_search_reorder_and_track_rows() {
        let state = state_with(playlist("p1", "Mix", &["a", "b"]), vec![track("a"), track("b")]);
        let model = build_playlist_screen(&state, &live(Some("a"), TrackPlayerStatus::Playing), &AppExtras::default(), false, None).unwrap();
        assert_eq!((model.title.as_str(), model.root_name.as_str(), model.track_count), ("Mix", "Music", 2));
        assert!(!model.is_virtual && !model.is_unplaylisted && !model.is_own);
        assert_eq!(model.track_list.rows[0].title, "a.mp3");
        assert!(model.track_list.rows[0].is_current && model.track_list.rows[0].is_playing);
        assert_eq!(model.track_list.toolbar[0].label, "Reorder");
        assert_eq!(model.empty_message, None);
        assert_eq!(open_playlist_id(&state.navigation), Some("p1"));
    }

    /// After a startup restore the context holds every track of the root, in hash-map order.
    #[test]
    fn rows_are_the_playlists_tracks_in_its_order_whatever_the_context_holds() {
        let state = state_with(playlist("p1", "Mix", &["b", "a"]), vec![track("a"), track("other"), track("b")]);
        let model = build_playlist_screen(&state, &live(None, TrackPlayerStatus::Idle), &AppExtras::default(), false, None).unwrap();
        let titles: Vec<&str> = model.track_list.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!((titles, model.track_count), (vec!["b.mp3", "a.mp3"], 2));
    }

    #[test]
    fn unplaylisted_shows_notice_add_controls_and_no_reorder_tools() {
        let mut state = state_with(playlist("virtual:r:unplaylisted", "Songs not in a playlist", &[]), vec![]);
        state.navigation.is_finding_unplaylisted = true;
        let model = build_playlist_screen(&state, &live(None, TrackPlayerStatus::Idle), &AppExtras::default(), false, None).unwrap();
        assert!(model.is_virtual && model.is_unplaylisted);
        assert!(model.notice.as_deref().unwrap().starts_with("Finding songs"));
        assert!(model.track_list.toolbar.is_empty());
        let state2 = {
            let mut s = state_with(playlist("virtual:r:unplaylisted", "Songs not in a playlist", &["a"]), vec![track("a")]);
            s.navigation.is_finding_unplaylisted = false;
            s
        };
        let model2 = build_playlist_screen(&state2, &live(None, TrackPlayerStatus::Idle), &AppExtras::default(), false, None).unwrap();
        assert!(model2.track_list.rows[0].add_to_playlist.is_some());
    }

    #[test]
    fn own_server_playlist_gets_rename_delete_and_no_edit_raw() {
        let state = state_with(playlist("user:pl_12345678", "Own", &["a"]), vec![track("a")]);
        let model = build_playlist_screen(&state, &live(None, TrackPlayerStatus::Idle), &AppExtras::default(), false, None).unwrap();
        assert!(model.is_own);
        let labels: Vec<&str> = model.track_list.toolbar.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Reorder", "Rename", "Delete"]);
        assert!(model.track_list.rows[0].add_to_playlist.is_none());
    }

    #[test]
    fn reorder_mode_uses_selection_and_counts_it() {
        let state = state_with(playlist("p1", "Mix", &["a"]), vec![track("a")]);
        let selected = std::collections::HashSet::from(["a".to_owned()]);
        let model = build_playlist_screen(&state, &live(None, TrackPlayerStatus::Idle), &AppExtras::default(), true, Some(&selected)).unwrap();
        assert_eq!(model.track_list.selected_count_label.as_deref(), Some("1 selected"));
        assert_eq!(model.track_list.rows[0].primary_action, Action::ToggleSelectTrack { file_id: "a".into() });
        assert_eq!(model.track_list.toolbar[0].label, "Cancel");
    }

    #[test]
    fn metadata_and_duration_flow_into_rows() {
        let state = state_with(playlist("p1", "Mix", &["a"]), vec![track("a")]);
        let mut extras = AppExtras::default();
        extras.tracks.insert(
            "a".into(),
            TrackDetails {
                metadata: Some(beatseam_core::metadata::TrackMetadata {
                    file_id: "a".into(),
                    title: Some("Song".into()),
                    artists: vec!["Artist".into()],
                    album: None,
                    duration_seconds: Some(65.0),
                    size_bytes: 1,
                    last_modified_ms: 1.0,
                    parser_version: 1,
                    content_hash: None,
                }),
                ..Default::default()
            },
        );
        let model = build_playlist_screen(&state, &live(None, TrackPlayerStatus::Idle), &extras, false, None).unwrap();
        assert_eq!((model.track_list.rows[0].title.as_str(), model.track_list.rows[0].duration_label.as_deref()), ("Song", Some("1:05")));
    }
}
