//! The Settings screen: theme choices, accent swatches, playback/volume/lyrics/connections sections and the
//! reset confirmation.

use beatseam_app::{ACCENT_COLOR_OPTIONS, AppState, MAX_CROSSFADE_SECONDS, MIN_CROSSFADE_SECONDS, ThemeMode};
use beatseam_core::app_update::GITHUB_REPO_URL;

use crate::actions::{Action, Control, Icon};
use crate::screens::app::AppExtras;
use crate::tokens;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsChoice {
    pub id: String,
    pub label: String,
    pub selected: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct AccentSwatchModel {
    pub id: &'static str,
    pub hex: &'static str,
    pub selected: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsToggle {
    pub label: &'static str,
    pub value: bool,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsNavRow {
    pub label: &'static str,
    pub value: Option<String>,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsLinkRow {
    pub label: &'static str,
    pub value: &'static str,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ResetConfirmModel {
    pub title: &'static str,
    pub message: &'static str,
    pub cancel: Control,
    pub confirm: Control,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SettingsModel {
    pub title: &'static str,
    pub back: Control,
    pub colors: tokens::Colors,
    pub server_row: Option<SettingsNavRow>,
    pub server_hint: Option<&'static str>,
    pub theme_title: &'static str,
    pub theme_choices: Vec<SettingsChoice>,
    pub accent_title: &'static str,
    pub accent_swatches: Vec<AccentSwatchModel>,
    pub playback_title: &'static str,
    pub volume_normalization: SettingsToggle,
    pub crossfade_label: &'static str,
    pub crossfade_value_label: String,
    pub crossfade_seconds: f64,
    pub crossfade_min: f64,
    pub crossfade_max: f64,
    pub volume_title: &'static str,
    pub volume_label: &'static str,
    pub volume_value_label: String,
    pub volume: f64,
    pub volume_min: f64,
    pub volume_max: f64,
    pub show_volume_button: SettingsToggle,
    pub lyrics_title: &'static str,
    pub lyrics_enabled: SettingsToggle,
    pub connections_title: &'static str,
    pub external_connections: SettingsNavRow,
    pub discord_rich_presence: SettingsToggle,
    pub about_title: &'static str,
    pub about_links: Vec<SettingsLinkRow>,
    pub reset_button: Control,
    pub reset_confirm: ResetConfirmModel,
}

const THEME_LABELS: [(ThemeMode, &str); 4] = [(ThemeMode::Light, "Light"), (ThemeMode::Flux, "Flux"), (ThemeMode::Dark, "Dark"), (ThemeMode::Amoled, "AMOLED")];

pub fn build_settings(state: &AppState, extras: &AppExtras) -> SettingsModel {
    let settings = &state.settings.values;
    let colors = tokens::colors_for(settings.theme_mode, &settings.accent_color);
    let volume = state.persistence.state.volume;
    let percent = beatseam_core::js_compat::js_round(volume * 100.0) as i64;
    let server_row = extras.server_status.as_ref().map(|status| SettingsNavRow {
        label: "Beatseam server",
        value: Some(if status.active { format!("Signed in as {}", status.user_name.as_deref().unwrap_or("unknown")) } else { "Not connected".to_owned() }),
        action: Action::OpenServerScreen,
    });
    let server_active = extras.server_status.as_ref().is_some_and(|s| s.active);
    let crossfade_label = format!("{}s", beatseam_core::js_compat::js_number(settings.crossfade_seconds));
    let theme_title = "Theme";
    let accent_title = "Accent color";
    let playback_title = "Playback";
    let volume_title = "Volume";
    let lyrics_title = "Lyrics";
    let connections_title = "Connections";
    let about_title = "About";
    SettingsModel {
        title: "Settings",
        back: Control::icon(Icon::Back, "Settings", Action::CloseSettings),
        colors,
        server_row,
        server_hint: (extras.server_status.is_some() && !server_active)
            .then_some("Using folders on this device. Connect a server to sync your library, playlists and lyrics."),
        theme_title,
        theme_choices: THEME_LABELS
            .iter()
            .map(|(mode, label)| SettingsChoice {
                id: mode.as_str().to_owned(),
                label: (*label).to_owned(),
                selected: settings.theme_mode == *mode,
                action: Action::SetTheme { theme_mode: *mode },
            })
            .collect(),
        accent_title,
        accent_swatches: ACCENT_COLOR_OPTIONS
            .iter()
            .map(|(id, hex)| AccentSwatchModel { id, hex, selected: settings.accent_color == *id, action: Action::SetAccent { accent_id: (*id).to_owned() } })
            .collect(),
        playback_title,
        volume_normalization: SettingsToggle {
            label: "Volume normalization",
            value: settings.volume_normalization_enabled,
            action: Action::SetVolumeNormalization { enabled: !settings.volume_normalization_enabled },
        },
        crossfade_label: "Crossfade duration",
        crossfade_value_label: crossfade_label,
        crossfade_seconds: settings.crossfade_seconds,
        crossfade_min: MIN_CROSSFADE_SECONDS,
        crossfade_max: MAX_CROSSFADE_SECONDS,
        volume_title,
        volume_label: "Volume",
        volume_value_label: format!("{percent}%"),
        volume,
        volume_min: 0.0,
        volume_max: 1.0,
        show_volume_button: SettingsToggle {
            label: "Show volume button on Now Playing",
            value: settings.show_volume_button_on_now_playing,
            action: Action::SetShowVolumeButtonOnNowPlaying { enabled: !settings.show_volume_button_on_now_playing },
        },
        lyrics_title,
        lyrics_enabled: SettingsToggle { label: "Show lyrics", value: settings.lyrics_enabled, action: Action::ToggleLyricsEnabled },
        connections_title,
        external_connections: SettingsNavRow { label: "External connections", value: None, action: Action::OpenExternalConnections },
        discord_rich_presence: SettingsToggle {
            label: "Discord Rich Presence",
            value: settings.discord_rich_presence_enabled,
            action: Action::SetDiscordRichPresence { enabled: !settings.discord_rich_presence_enabled },
        },
        about_title,
        about_links: vec![
            SettingsLinkRow { label: "Author", value: "WentTheFox", url: "https://went.tf".to_owned() },
            SettingsLinkRow { label: "Repository", value: "GitHub", url: GITHUB_REPO_URL.to_owned() },
            SettingsLinkRow { label: "Issues", value: "GitHub", url: format!("{GITHUB_REPO_URL}/issues") },
        ],
        reset_button: Control::new("Reset to defaults", None, Action::ResetSettings),
        reset_confirm: ResetConfirmModel {
            title: "Reset to defaults?",
            message: "Theme, accent color, volume normalization, crossfade duration, the lyrics toggle, the Now Playing volume button toggle, and the Discord Rich Presence toggle all go back to their default values.",
            cancel: Control::new("Cancel", None, Action::CloseResetConfirm),
            confirm: Control::new("Reset", None, Action::ResetSettings),
        },
    }
}

#[cfg(test)]
mod tests {
    use beatseam_app::{AppSettings, AppState, PlaybackPatch, SettingsPatch, ThemeMode};
    use beatseam_server_mode::ServerStatus;

    use super::*;

    #[test]
    fn reflects_current_settings_theme_accent_and_labels() {
        let mut state = AppState::default();
        state.settings.updated(&SettingsPatch {
            theme_mode: Some(ThemeMode::Dark),
            accent_color: Some("rose".into()),
            crossfade_seconds: Some(12.5),
            ..Default::default()
        });
        state.persistence.ready = true;
        state.persistence.playback_patched(&PlaybackPatch { volume: Some(0.5), ..Default::default() });
        let model = build_settings(&state, &AppExtras::default());
        assert_eq!(model.title, "Settings");
        assert_eq!(model.colors.background, "#111111");
        assert_eq!(model.colors.accent, "#c15c8f");
        assert_eq!(model.theme_choices.iter().find(|c| c.selected).unwrap().label, "Dark");
        assert_eq!(model.theme_choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Light", "Flux", "Dark", "AMOLED"]);
        assert_eq!(model.accent_swatches.iter().filter(|s| s.selected).map(|s| s.id).collect::<Vec<_>>(), ["rose"]);
        assert_eq!(model.accent_swatches.len(), 24);
        assert_eq!(model.crossfade_value_label, "12.5s");
        assert_eq!(model.volume_value_label, "50%");
        assert_eq!(model.back.action, Action::CloseSettings);
        assert!(model.server_row.is_none());
        assert!(model.volume_normalization.value, "normalization is on by default");
        assert_eq!(model.volume_normalization.action, Action::SetVolumeNormalization { enabled: false });
        assert_eq!(model.reset_confirm.title, "Reset to defaults?");
    }

    #[test]
    fn server_row_and_hint_are_driven_by_the_server_status() {
        let mut extras = AppExtras {
            server_status: Some(ServerStatus {
                active: false,
                url: String::new(),
                user_name: None,
                is_admin: None,
                last_synced_at_ms: None,
                syncing: false,
                offline: false,
                error: None,
            }),
            ..Default::default()
        };
        let model = build_settings(&AppState::default(), &extras);
        assert_eq!(model.server_row.as_ref().unwrap().value.as_deref(), Some("Not connected"));
        assert!(model.server_hint.is_some());
        extras.server_status = Some(ServerStatus {
            active: true,
            url: "https://music.example.com".into(),
            user_name: Some("fox".into()),
            is_admin: Some(true),
            last_synced_at_ms: None,
            syncing: false,
            offline: false,
            error: None,
        });
        let model = build_settings(&AppState::default(), &extras);
        assert_eq!(model.server_row.as_ref().unwrap().value.as_deref(), Some("Signed in as fox"));
        assert!(model.server_hint.is_none());
        let _ = AppSettings::default();
    }
}
