//! Track row / track list derivation shared by the playlist screen and fixtures.

use std::collections::HashSet;

use beatseam_core::library_store::{TrackRecord, track_display_name};
use beatseam_core::lyrics::ParsedLyrics;
use beatseam_core::metadata::{TrackMetadata, format_duration, format_track_title};

use crate::actions::{Action, Control, Icon};

/// Everything the UI may need about one track beyond its `TrackRecord`: metadata, art, lyrics, offline/download
/// state and whether the last playback attempt failed to decode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackDetails {
    pub metadata: Option<TrackMetadata>,
    pub cover_art_uri: Option<String>,
    pub lyrics: Option<ParsedLyrics>,
    /// True while the lyrics loader for this track is still resolving (distinguishes "loading" from "no lyrics").
    pub lyrics_loading: bool,
    pub has_lyrics: bool,
    pub offline_available: bool,
    pub decode_failed: bool,
}

pub type TrackDetailsMap = std::collections::HashMap<String, TrackDetails>;

impl TrackDetails {
    pub fn title(&self, track: &TrackRecord) -> String {
        // Mirrors TrackRow's `metadata?.title || trackDisplayName(track)`.
        self.metadata.as_ref().and_then(|m| m.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| track_display_name(track).to_owned())
    }

    pub fn artist_line(&self) -> Option<String> {
        let m = self.metadata.as_ref()?;
        let artist = (!m.artists.is_empty()).then(|| m.artists.join(", "));
        let album = m.album.clone().filter(|a| !a.is_empty());
        match (artist, album) {
            (Some(a), Some(al)) => Some(format!("{a} - {al}")),
            (Some(a), None) => Some(a),
            (None, Some(al)) => Some(al),
            (None, None) => None,
        }
    }

    pub fn duration_label(&self) -> Option<String> {
        self.metadata.as_ref().and_then(|m| m.duration_seconds).map(format_duration)
    }

    pub fn formatted_title(&self, track: &TrackRecord) -> String {
        format_track_title(self.metadata.as_ref(), track)
    }
}

/// Which row is the current one and how the list is being presented.
#[derive(Clone, Debug, Default)]
pub struct TrackListOptions<'a> {
    pub current_file_id: Option<&'a str>,
    pub is_playing: bool,
    pub is_loading: bool,
    pub missing_file_ids: Option<&'a HashSet<String>>,
    pub reorder_mode: bool,
    pub selected_file_ids: Option<&'a HashSet<String>>,
    /// Enables the long-press/selection/reorder affordances for real file-backed playlists.
    pub allow_reorder: bool,
    /// Shows a per-row "add to playlist" control (the Unplaylisted screen).
    pub allow_add_to_playlist: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TrackRowModel {
    pub file_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub duration_label: Option<String>,
    pub art_uri: Option<String>,
    pub is_current: bool,
    pub is_playing: bool,
    pub is_loading: bool,
    pub is_missing: bool,
    pub has_lyrics: bool,
    pub offline_available: bool,
    pub reorder_mode: bool,
    pub is_selected: bool,
    /// Tap action: plays the track, or toggles selection while reorder mode is on.
    pub primary_action: Action,
    pub add_to_playlist: Option<Control>,
    /// Long-press action (starts reorder mode on a row); only present when reordering is allowed.
    pub long_press_action: Option<Action>,
    /// In reorder mode, an unselected row can anchor an insert-before/insert-after move.
    pub insert_before: Option<Control>,
    pub insert_after: Option<Control>,
}

pub fn build_track_row(track: &TrackRecord, details: Option<&TrackDetails>, opts: &TrackListOptions<'_>) -> TrackRowModel {
    let details = details.cloned().unwrap_or_default();
    let is_current = opts.current_file_id == Some(track.file_id.as_str());
    let is_selected = opts.selected_file_ids.is_some_and(|s| s.contains(&track.file_id));
    let mut primary_action =
        if opts.reorder_mode { Action::ToggleSelectTrack { file_id: track.file_id.clone() } } else { Action::PlayTrack { file_id: track.file_id.clone() } };
    if opts.reorder_mode && !opts.allow_reorder {
        primary_action = Action::PlayTrack { file_id: track.file_id.clone() };
    }
    let is_missing = track.missing || opts.missing_file_ids.is_some_and(|m| m.contains(&track.file_id));
    let add_to_playlist = (opts.allow_add_to_playlist && !opts.reorder_mode)
        .then(|| Control::icon(Icon::PlaylistPlus, "Add to playlist", Action::AddPendingTrackToPlaylist { playlist_id: String::new(), at_start: false }));
    let long_press_action = (!opts.reorder_mode && opts.allow_reorder).then(|| Action::ToggleSelectTrack { file_id: track.file_id.clone() });
    let (insert_before, insert_after) = if opts.reorder_mode && opts.allow_reorder && !is_selected {
        (
            Some(Control::new("Move before", None, Action::ToggleSelectTrack { file_id: track.file_id.clone() })),
            Some(Control::new("Move after", None, Action::ToggleSelectTrack { file_id: track.file_id.clone() })),
        )
    } else {
        (None, None)
    };
    TrackRowModel {
        file_id: track.file_id.clone(),
        title: details.title(track),
        subtitle: details.artist_line(),
        duration_label: details.duration_label(),
        art_uri: details.cover_art_uri,
        is_current,
        is_playing: is_current && opts.is_playing,
        is_loading: is_current && opts.is_loading,
        is_missing,
        has_lyrics: details.has_lyrics,
        offline_available: details.offline_available,
        reorder_mode: opts.reorder_mode,
        is_selected,
        primary_action,
        add_to_playlist,
        long_press_action,
        insert_before,
        insert_after,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TrackListModel {
    pub rows: Vec<TrackRowModel>,
    pub search_placeholder: &'static str,
    pub selected_count: usize,
    pub selected_count_label: Option<String>,
    /// Reorder-mode toolbar controls (Reorder/Remove/Cancel/Edit raw/Offline/Rename/Delete).
    pub toolbar: Vec<Control>,
}

pub fn build_track_list(
    tracks: &[TrackRecord],
    details: &TrackDetailsMap,
    opts: &TrackListOptions<'_>,
    allow_edit_raw: bool,
    allow_rename_delete: bool,
) -> TrackListModel {
    let rows: Vec<TrackRowModel> = tracks.iter().map(|t| build_track_row(t, details.get(&t.file_id), opts)).collect();
    let mut toolbar = Vec::new();
    if opts.allow_reorder {
        if opts.reorder_mode {
            let count = opts.selected_file_ids.map_or(0, HashSet::len);
            toolbar.push(Control::new("Cancel", Some(Icon::Close), Action::ToggleReorderMode));
            toolbar.push(Control::new("Remove", Some(Icon::Delete), Action::RemoveSelectedTracks).enabled(count > 0));
            if allow_edit_raw {
                toolbar.push(Control::new("Edit raw", Some(Icon::Edit), Action::EditRawPlaylist));
            }
        } else {
            toolbar.push(Control::new("Reorder", Some(Icon::SwapVertical), Action::ToggleReorderMode));
        }
    }
    if allow_rename_delete {
        toolbar.push(Control::new("Rename", Some(Icon::Edit), Action::RenamePlaylist));
        toolbar.push(Control::new("Delete", Some(Icon::Delete), Action::DeletePlaylist));
    }
    let selected_count = if opts.reorder_mode { opts.selected_file_ids.map_or(0, HashSet::len) } else { 0 };
    TrackListModel {
        rows,
        search_placeholder: "Search tracks.",
        selected_count,
        selected_count_label: opts.reorder_mode.then(|| format!("{selected_count} selected")),
        toolbar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, path: &str) -> TrackRecord {
        TrackRecord { file_id: id.into(), root_id: "r".into(), relative_path: path.into(), size_bytes: 1, last_modified_ms: 1.0, missing: false }
    }

    fn meta(title: Option<&str>, artists: &[&str], album: Option<&str>, duration: Option<f64>) -> TrackMetadata {
        TrackMetadata {
            file_id: "t".into(),
            title: title.map(str::to_owned),
            artists: artists.iter().map(|a| (*a).to_owned()).collect(),
            album: album.map(str::to_owned),
            duration_seconds: duration,
            size_bytes: 1,
            last_modified_ms: 1.0,
            parser_version: 1,
            content_hash: None,
        }
    }

    #[test]
    fn details_fall_back_to_the_filename_and_format_artist_album_and_duration() {
        let t = track("t", "Dir/Song Name.mp3");
        let with = TrackDetails { metadata: Some(meta(Some("Song"), &["A", "B"], Some("Album"), Some(83.2))), ..Default::default() };
        assert_eq!(with.title(&t), "Song");
        assert_eq!(with.artist_line().as_deref(), Some("A, B - Album"));
        assert_eq!(with.duration_label().as_deref(), Some("1:23"));
        assert_eq!(with.formatted_title(&t), "Song \u{2022} A, B");
        let bare = TrackDetails::default();
        assert_eq!(bare.title(&t), "Song Name.mp3");
        assert_eq!(bare.artist_line(), None);
        assert_eq!(bare.duration_label(), None);
    }

    #[test]
    fn row_options_drive_current_missing_selection_and_reorder_actions() {
        let t = track("t", "a.mp3");
        let details = TrackDetails { has_lyrics: true, offline_available: true, ..Default::default() };
        let mut opts = TrackListOptions {
            current_file_id: Some("t"),
            is_playing: true,
            is_loading: false,
            allow_reorder: true,
            allow_add_to_playlist: true,
            ..Default::default()
        };
        let row = build_track_row(&t, Some(&details), &opts);
        assert!(row.is_current && row.is_playing && !row.is_loading && row.has_lyrics && row.offline_available);
        assert_eq!(row.primary_action, Action::PlayTrack { file_id: "t".into() });
        assert!(row.add_to_playlist.is_some() && row.long_press_action.is_some());
        let selected = HashSet::from(["t".to_owned()]);
        opts.reorder_mode = true;
        opts.selected_file_ids = Some(&selected);
        let row = build_track_row(&t, Some(&details), &opts);
        assert_eq!(row.primary_action, Action::ToggleSelectTrack { file_id: "t".into() });
        assert!(row.is_selected && row.add_to_playlist.is_none() && row.insert_before.is_none());
        opts.selected_file_ids = None;
        let row = build_track_row(&t, Some(&details), &opts);
        assert!(row.insert_before.is_some() && row.insert_after.is_some());
    }

    #[test]
    fn reorder_toolbar_shows_selected_count_and_disables_remove_when_empty() {
        let tracks = vec![track("t", "a.mp3")];
        let opts = TrackListOptions { allow_reorder: true, reorder_mode: false, ..Default::default() };
        let list = build_track_list(&tracks, &TrackDetailsMap::new(), &opts, true, false);
        assert_eq!(list.toolbar.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Reorder"]);
        assert_eq!(list.search_placeholder, "Search tracks.");
        let selected = HashSet::new();
        let opts = TrackListOptions { allow_reorder: true, reorder_mode: true, selected_file_ids: Some(&selected), ..Default::default() };
        let list = build_track_list(&tracks, &TrackDetailsMap::new(), &opts, true, false);
        assert_eq!(list.selected_count_label.as_deref(), Some("0 selected"));
        assert_eq!(list.toolbar[1].action, Action::RemoveSelectedTracks);
        assert!(!list.toolbar[1].enabled);
    }
}
