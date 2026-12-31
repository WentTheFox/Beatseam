//! Choosing which of a server's `.lrc` files a track uses. Local libraries use the platform's file dialog instead.

use crate::actions::{Action, Control, Icon};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LyricsPickerInput {
    /// The track the file is chosen for.
    pub track_file_id: String,
    /// `(id, name)` of every file, `None` until the server has answered.
    pub candidates: Option<Vec<(String, String)>>,
    pub assigned: Option<String>,
    pub saving: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsCandidateModel {
    pub name: String,
    pub current: bool,
    pub select: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct LyricsPickerModel {
    pub title: &'static str,
    pub search_placeholder: &'static str,
    /// Set while there is no list to show.
    pub busy_message: Option<&'static str>,
    pub candidates: Vec<LyricsCandidateModel>,
    /// What to say when there are no files at all, and when the search matches none.
    pub empty_message: &'static str,
    pub no_match_message: &'static str,
    /// Absent when the track has no file.
    pub remove: Option<Control>,
    pub close: Control,
}

pub fn build_lyrics_picker(input: &LyricsPickerInput) -> LyricsPickerModel {
    let busy_message = if input.saving { Some("Saving\u{2026}") } else { input.candidates.is_none().then_some("Looking for lyrics files\u{2026}") };
    let candidates = match &input.candidates {
        Some(files) if busy_message.is_none() => files
            .iter()
            .map(|(id, name)| LyricsCandidateModel {
                name: name.clone(),
                current: input.assigned.as_ref() == Some(id),
                select: Action::AssignLyrics { lrc_file_id: Some(id.clone()) },
            })
            .collect(),
        _ => Vec::new(),
    };
    LyricsPickerModel {
        title: "Link Lyrics File",
        search_placeholder: "Search by filename\u{2026}",
        busy_message,
        candidates,
        empty_message: "No .lrc files found in the server's lyrics folders.",
        no_match_message: "No match for that search.",
        remove: input.assigned.is_some().then(|| {
            let mut control = Control::new("Remove lyrics from this track", Some(Icon::Delete), Action::AssignLyrics { lrc_file_id: None });
            control.enabled = !input.saving;
            control
        }),
        close: Control::icon(Icon::Close, "Close", Action::CloseLyricsPicker),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> LyricsPickerInput {
        LyricsPickerInput {
            track_file_id: "a:song.mp3".into(),
            candidates: Some(vec![("l:one.lrc".into(), "one.lrc".into()), ("l:two.lrc".into(), "two.lrc".into())]),
            assigned: Some("l:two.lrc".into()),
            saving: false,
        }
    }

    #[test]
    fn marks_the_assigned_file_and_offers_to_remove_it() {
        let model = build_lyrics_picker(&input());
        assert_eq!(model.candidates.iter().map(|c| c.current).collect::<Vec<_>>(), [false, true]);
        assert!(model.remove.is_some() && model.busy_message.is_none());
    }

    #[test]
    fn shows_no_list_while_loading_or_saving() {
        let loading = build_lyrics_picker(&LyricsPickerInput { candidates: None, assigned: None, ..input() });
        assert!(loading.candidates.is_empty() && loading.busy_message.is_some() && loading.remove.is_none());
        let saving = build_lyrics_picker(&LyricsPickerInput { saving: true, ..input() });
        assert!(saving.candidates.is_empty() && !saving.remove.expect("still shown").enabled);
    }
}
