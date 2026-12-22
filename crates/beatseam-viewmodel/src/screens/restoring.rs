//! The startup restoring screen's checklist.

use beatseam_app::{RESTORING_STEPS, RestoreState, RestoringStep};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum StepVisualState {
    Done,
    Current,
    Pending,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RestoringStepModel {
    pub step: RestoringStep,
    pub label: &'static str,
    pub state: StepVisualState,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct RestoringModel {
    pub app_title: &'static str,
    pub steps: Vec<RestoringStepModel>,
    pub has_lyrics_scopes: bool,
}

pub fn build_restoring(restore: &RestoreState) -> RestoringModel {
    let steps = RESTORING_STEPS
        .iter()
        .filter(|(step, _)| *step != RestoringStep::ScanningLyrics || restore.has_lyrics_scopes)
        .map(|(step, label)| {
            let state = if restore.is_step_completed(*step) {
                StepVisualState::Done
            } else if restore.current_step == Some(*step) {
                StepVisualState::Current
            } else {
                StepVisualState::Pending
            };
            RestoringStepModel { step: *step, label, state }
        })
        .collect();
    RestoringModel { app_title: "Beatseam", steps, has_lyrics_scopes: restore.has_lyrics_scopes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_checklist_and_hides_lyrics_without_scopes() {
        let mut restore = RestoreState::default();
        restore.step_advanced(RestoringStep::ListingFolders);
        restore.step_advanced(RestoringStep::ScanningLibrary);
        let model = build_restoring(&restore);
        let labels: Vec<&str> = model.steps.iter().map(|s| s.label).collect();
        assert_eq!(labels, ["Listing folders", "Scanning library", "Restoring playback", "Loading playlist"]);
        assert_eq!(model.steps[0].state, StepVisualState::Done);
        assert_eq!(model.steps[1].state, StepVisualState::Current);
        assert_eq!(model.steps[2].state, StepVisualState::Pending);

        restore.lyrics_scopes_known(true);
        let model = build_restoring(&restore);
        assert_eq!(model.steps.len(), 5);
        assert_eq!(model.steps[2].label, "Scanning lyrics");
        assert_eq!(model.steps[2].state, StepVisualState::Pending);
    }
}
