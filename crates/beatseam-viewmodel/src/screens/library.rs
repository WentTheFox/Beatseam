//! The library home screen's view model: roots with their playlists/automatic rows, lyrics scopes and the
//! "Continue on <device>" cards.

use beatseam_core::library_store::LyricsScope;
use beatseam_server_mode::{RemotePlayback, is_playing_now};

use crate::actions::{Action, Control, Icon};
use crate::format::format_ago;
use crate::screens::app::AppExtras;
use crate::screens::playlist::open_playlist_id;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PlaylistRowModel {
    pub playlist_id: String,
    pub root_id: String,
    pub name: String,
    pub track_count_label: String,
    pub is_now_playing: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct AutomaticPlaylistModel {
    pub label: String,
    pub icon: Icon,
    pub highlighted: bool,
    pub loading: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RootSectionModel {
    pub root_id: String,
    pub display_name: String,
    pub removable: bool,
    pub scanning: bool,
    pub rescan: Control,
    pub create_playlist: Option<Control>,
    pub remove_root: Option<Control>,
    pub playlists: Vec<PlaylistRowModel>,
    pub no_playlists_message: Option<&'static str>,
    pub automatic: Vec<AutomaticPlaylistModel>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsScopeModel {
    pub root_id: String,
    pub relative_path: String,
    pub label: String,
    pub remove: Control,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ContinueCardModel {
    pub device_id: String,
    pub heading: String,
    pub title: String,
    pub meta: String,
    pub is_playing_now: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LibraryModel {
    pub title: &'static str,
    pub add_folder: Option<Control>,
    pub add_folder_busy: bool,
    pub add_folder_busy_label: &'static str,
    pub is_loading_roots: bool,
    pub loading_message: &'static str,
    pub error: Option<String>,
    pub roots: Vec<RootSectionModel>,
    pub lyrics_scopes: Vec<LyricsScopeModel>,
    pub continue_elsewhere: Vec<ContinueCardModel>,
    pub continue_error: Option<String>,
}

fn continue_title(remote: &RemotePlayback, extras: &AppExtras) -> String {
    if let Some(details) = extras.tracks.get(&remote.current_track_file_id)
        && let Some(metadata) = &details.metadata
        && metadata.title.as_deref().is_some_and(|t| !t.is_empty())
    {
        let title = metadata.title.clone().unwrap_or_default();
        let artists = metadata.artists.join(", ");
        return if artists.is_empty() { title } else { format!("{title} - {artists}") };
    }
    let name = remote.current_track_file_id.rsplit('/').next().unwrap_or(&remote.current_track_file_id);
    match name.rsplit_once('.') {
        Some((stem, _)) => stem.to_owned(),
        None => name.to_owned(),
    }
}

fn floor_seconds_label(seconds: f64) -> String {
    let total = (seconds.max(0.0)).floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn build_library(state: &beatseam_app::AppState, extras: &AppExtras) -> LibraryModel {
    let library = &state.library;
    let nav = &state.navigation;
    let server_root_active = extras.server_status.as_ref().is_some_and(|s| s.active);
    let playing_root = nav.playing_context.as_ref().map(|p| p.root.id.clone());
    let playing_playlist_id = nav.playing_context.as_ref().map(|p| p.playlist.id.clone());
    let shuffled = state.playback.coarse.shuffle_enabled;
    let playing_any = nav.playing_context.is_some();

    let roots = library
        .roots
        .iter()
        .map(|data| {
            let root = &data.root;
            let scanning = extras.scanning_root_ids.contains(&root.id);
            let mut playlists = Vec::new();
            for playlist in &data.playlists {
                let is_now_playing =
                    playing_playlist_id.as_deref() == Some(playlist.id.as_str()) && !shuffled && playing_root.as_deref() == Some(root.id.as_str());
                playlists.push(PlaylistRowModel {
                    playlist_id: playlist.id.clone(),
                    root_id: root.id.clone(),
                    name: playlist.name.clone(),
                    track_count_label: format!("{} track(s)", playlist.track_file_ids.len()),
                    is_now_playing,
                    action: Action::OpenPlaylist { root_id: root.id.clone(), playlist_id: playlist.id.clone() },
                });
            }
            let mut automatic = Vec::new();
            if playing_any && playing_root.as_deref() == Some(root.id.as_str()) {
                automatic.push(AutomaticPlaylistModel {
                    label: "Now Playing".into(),
                    icon: Icon::Play,
                    highlighted: shuffled,
                    loading: false,
                    action: Action::OpenNowPlayingPlaylist,
                });
            }
            let current_playlist_id = open_playlist_id(nav);
            let unplaylisted_id = format!("virtual:{}:unplaylisted", root.id);
            let unplaylisted_open = current_playlist_id == Some(unplaylisted_id.as_str()) && !shuffled;
            automatic.push(AutomaticPlaylistModel {
                label: "Unplaylisted".into(),
                icon: Icon::MusicNote,
                highlighted: unplaylisted_open,
                loading: nav.is_finding_unplaylisted && unplaylisted_open,
                action: Action::OpenUnplaylisted { root_id: root.id.clone() },
            });
            RootSectionModel {
                root_id: root.id.clone(),
                display_name: root.display_name.clone(),
                removable: root.removable,
                scanning,
                rescan: Control::new(if scanning { "Scanning." } else { "Rescan" }, Some(Icon::Refresh), Action::RescanRoot { root_id: root.id.clone() })
                    .enabled(!scanning),
                create_playlist: Some(Control::new("New Playlist", Some(Icon::PlaylistPlus), Action::StartCreatePlaylist { root_id: root.id.clone() })),
                remove_root: (root.removable && !server_root_active)
                    .then(|| Control::new("Remove", Some(Icon::Delete), Action::RemoveRoot { root_id: root.id.clone() })),
                playlists,
                no_playlists_message: data.playlists.is_empty().then_some("No playlists found yet."),
                automatic,
            }
        })
        .collect();

    let lyrics_scopes = library
        .lyrics_scopes
        .iter()
        .map(|scope: &LyricsScope| {
            let root_name = library.granted_roots.iter().find(|r| r.id == scope.root_id).map(|r| r.display_name.as_str()).unwrap_or(scope.root_id.as_str());
            let label = if scope.relative_path.is_empty() { root_name.to_owned() } else { format!("{root_name}/{}", scope.relative_path) };
            LyricsScopeModel {
                root_id: scope.root_id.clone(),
                relative_path: scope.relative_path.clone(),
                label,
                remove: Control::new(
                    "Remove",
                    Some(Icon::Close),
                    Action::RemoveLyricsScope { root_id: scope.root_id.clone(), relative_path: scope.relative_path.clone() },
                ),
            }
        })
        .collect();

    let current_file_id = state.playback.coarse.current_file_id.as_deref();
    let now = extras.now_ms;
    let continue_elsewhere = extras
        .remote_playback
        .iter()
        .filter(|remote| Some(remote.current_track_file_id.as_str()) != current_file_id)
        .take(3)
        .map(|remote| {
            let live = is_playing_now(remote, now);
            let position = format!("{} in", floor_seconds_label(remote.position_seconds));
            let meta = if live { format!("{position} - tap to play it here") } else { format!("{position} - {}", format_ago(remote.updated_at_ms, now)) };
            ContinueCardModel {
                device_id: remote.device_id.clone(),
                heading: format!("{} {}", if live { "Playing now on" } else { "Continue on" }, remote.device_name),
                title: continue_title(remote, extras),
                meta,
                is_playing_now: live,
                action: Action::ContinueOnDevice { device_id: remote.device_id.clone() },
            }
        })
        .collect();

    LibraryModel {
        title: "Beatseam",
        add_folder: (!server_root_active).then(|| Control::icon(Icon::FolderMusic, "Add Folder", Action::AddFolder).enabled(!extras.is_adding_folder)),
        add_folder_busy: extras.is_adding_folder,
        add_folder_busy_label: "Scanning folder.",
        is_loading_roots: library.is_loading_roots,
        loading_message: "Loading your library.",
        error: library.error.clone(),
        roots,
        lyrics_scopes,
        continue_elsewhere,
        continue_error: extras.continue_error.clone(),
    }
}

#[cfg(test)]
mod tests {
    use beatseam_app::{AppState, LibraryRootData, PlaylistContext};
    use beatseam_core::file_access::{GrantedRoot, RootKind};
    use beatseam_core::library_store::{LyricsScope, PlaylistRecord};

    use super::*;

    fn root(id: &str) -> GrantedRoot {
        GrantedRoot::new(id, id)
    }

    fn playlist(id: &str, root: &str, name: &str, ids: &[&str]) -> PlaylistRecord {
        PlaylistRecord {
            id: id.into(),
            root_id: root.into(),
            file_id: id.into(),
            name: name.into(),
            track_file_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn builds_root_sections_playlist_rows_and_automatic_entries() {
        let mut state = AppState::default();
        state.library.library_loaded(vec![LibraryRootData { root: root("r"), playlists: vec![playlist("p1", "r", "Mix", &["a", "b"])], tracks: vec![] }]);
        state.navigation.playlist_screen_opened(PlaylistContext { root: root("r"), playlist: playlist("p1", "r", "Mix", &["a", "b"]), tracks: vec![] });
        state.navigation.playing_context_set(Some(PlaylistContext { root: root("r"), playlist: playlist("p1", "r", "Mix", &["a", "b"]), tracks: vec![] }));
        state.playback.coarse.shuffle_enabled = true;
        let extras = AppExtras::default();
        let model = build_library(&state, &extras);
        let section = &model.roots[0];
        assert_eq!(section.display_name, "r");
        assert_eq!(section.playlists[0].track_count_label, "2 track(s)");
        assert!(!section.playlists[0].is_now_playing, "shuffle moves the highlight to the Now Playing automatic row");
        let labels: Vec<&str> = section.automatic.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Now Playing", "Unplaylisted"]);
        assert!(section.automatic[0].highlighted);
        assert_eq!(model.loading_message, "Loading your library.");
    }

    #[test]
    fn empty_library_shows_loading_or_no_playlists_messages() {
        let mut state = AppState::default();
        let model = build_library(&state, &AppExtras::default());
        assert!(model.roots.is_empty() && model.is_loading_roots);
        state.library.library_loaded(vec![LibraryRootData { root: root("r"), playlists: vec![], tracks: vec![] }]);
        let model = build_library(&state, &AppExtras::default());
        assert_eq!(model.roots[0].no_playlists_message, Some("No playlists found yet."));
        assert_eq!(model.add_folder.as_ref().map(|c| c.label.as_str()), Some("Add Folder"));
    }

    #[test]
    fn continue_cards_show_playing_now_and_skip_this_devices_track() {
        let mut state = AppState::default();
        state.playback.coarse.current_file_id = Some("local".into());
        let extras = AppExtras {
            now_ms: 100_000.0,
            remote_playback: vec![
                RemotePlayback {
                    device_id: "d1".into(),
                    device_name: "Pixel 8".into(),
                    updated_at_ms: 80_000.0,
                    playlist_id: "p".into(),
                    root_id: None,
                    current_track_file_id: "remote".into(),
                    position_seconds: 83.9,
                    loop_mode: Default::default(),
                    shuffle_enabled: false,
                    shuffle_order: None,
                    playing: true,
                },
                RemotePlayback {
                    device_id: "d2".into(),
                    device_name: "Local".into(),
                    updated_at_ms: 90_000.0,
                    playlist_id: "p".into(),
                    root_id: None,
                    current_track_file_id: "local".into(),
                    position_seconds: 1.0,
                    loop_mode: Default::default(),
                    shuffle_enabled: false,
                    shuffle_order: None,
                    playing: false,
                },
            ],
            ..Default::default()
        };
        let model = build_library(&state, &extras);
        assert_eq!(model.continue_elsewhere.len(), 1);
        let card = &model.continue_elsewhere[0];
        assert_eq!(card.heading, "Playing now on Pixel 8");
        assert_eq!(card.title, "remote");
        assert!(card.meta.contains("1:23 in") && card.meta.contains("tap to play"));
        assert_eq!(card.action, Action::ContinueOnDevice { device_id: "d1".into() });
    }

    #[test]
    fn lyrics_scopes_get_labels_and_remove_actions() {
        let mut state = AppState::default();
        state.library.granted_roots_loaded(vec![GrantedRoot { id: "r".into(), display_name: "Music".into(), kind: RootKind::Library, removable: true }]);
        state.library.lyrics_scopes_loaded(vec![LyricsScope { root_id: "r".into(), relative_path: "Lyrics".into() }]);
        let model = build_library(&state, &AppExtras::default());
        assert_eq!(model.lyrics_scopes[0].label, "Music/Lyrics");
        assert_eq!(model.lyrics_scopes[0].remove.action, Action::RemoveLyricsScope { root_id: "r".into(), relative_path: "Lyrics".into() });
    }
}
