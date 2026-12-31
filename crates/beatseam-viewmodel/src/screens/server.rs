//! Server sign-in, first-run onboarding and the "Beatseam server" settings sub-screen.

use beatseam_server_mode::{ServerStatus, normalize_server_url};

use crate::actions::{Action, Control, Icon};
use crate::format::format_ago;
use crate::screens::app::AppExtras;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum SignInPhase {
    #[default]
    Idle,
    Starting,
    AwaitingApproval,
    Denied,
    Expired,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerSignInInput {
    pub uses_browser_session: bool,
    pub phase: SignInPhase,
    /// The server address currently typed into the field (on native).
    pub address: String,
    pub pending_code: Option<(String, String)>,
    pub error_message: Option<String>,
    pub status_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct DeviceCodeView {
    pub user_code: String,
    pub verification_uri: String,
    pub hint: &'static str,
    pub open_page: Control,
    pub waiting_label: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerSignInModel {
    pub uses_browser_session: bool,
    pub hint: &'static str,
    pub status_error: Option<String>,
    pub address: Option<String>,
    pub address_placeholder: Option<&'static str>,
    pub address_editable: bool,
    pub awaiting: Option<DeviceCodeView>,
    pub starting_label: Option<&'static str>,
    pub sign_in: Control,
    pub cancel: Option<Control>,
    pub denied_error: Option<&'static str>,
    pub expired_error: Option<&'static str>,
    pub error_message: Option<String>,
    pub busy: bool,
}

pub fn build_server_sign_in(input: &ServerSignInInput) -> ServerSignInModel {
    let busy = matches!(input.phase, SignInPhase::Starting | SignInPhase::AwaitingApproval);
    if input.uses_browser_session {
        return ServerSignInModel {
            uses_browser_session: true,
            hint: "Take your library from this Beatseam server instead of this browser's folders.",
            status_error: input.status_error.clone(),
            address: None,
            address_placeholder: None,
            address_editable: false,
            awaiting: None,
            starting_label: None,
            sign_in: Control::new("Sign in", None, Action::SignIn { address: String::new() }),
            cancel: None,
            denied_error: None,
            expired_error: None,
            error_message: None,
            busy: false,
        };
    }
    let awaiting =
        (input.phase == SignInPhase::AwaitingApproval).then(|| input.pending_code.clone()).flatten().map(|(user_code, verification_uri)| DeviceCodeView {
            user_code,
            hint: "Approve this device in a browser where you're signed in to your server, using the code above.",
            open_page: Control::new("Open the sign-in page", None, Action::OpenApprovalPage { url: verification_uri.clone() }),
            verification_uri,
            waiting_label: "Waiting for approval.",
        });
    let address_trimmed = input.address.trim();
    let show_button = match input.phase {
        SignInPhase::Idle | SignInPhase::Denied | SignInPhase::Expired | SignInPhase::Failed => true,
        SignInPhase::Starting | SignInPhase::AwaitingApproval => false,
    };
    ServerSignInModel {
        uses_browser_session: false,
        hint: "Take your library from a Beatseam server instead of this device's folders.",
        status_error: input.status_error.clone(),
        address: Some(input.address.clone()),
        address_placeholder: Some("https://music.example.com"),
        address_editable: !busy,
        awaiting,
        starting_label: (input.phase == SignInPhase::Starting).then_some("Contacting the server."),
        sign_in: Control::new("Sign in", None, Action::SignIn { address: input.address.clone() }).enabled(show_button && !address_trimmed.is_empty()),
        cancel: busy.then(|| Control::new("Cancel", None, Action::CancelSignIn)),
        denied_error: (input.phase == SignInPhase::Denied).then_some("That request was denied."),
        expired_error: (input.phase == SignInPhase::Expired).then_some("That code expired. Try again."),
        error_message: input.error_message.clone(),
        busy,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OnboardingInput {
    pub sign_in: ServerSignInInput,
    /// The web app on a server whose first account hasn't been created yet.
    pub setup_required: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SetupRequiredModel {
    pub hint: &'static str,
    pub create_account: Control,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct OnboardingModel {
    pub title: &'static str,
    pub lead: &'static str,
    pub card_title: &'static str,
    pub setup_required: Option<SetupRequiredModel>,
    pub sign_in: Option<ServerSignInModel>,
    pub create_account_link: Option<Control>,
    pub use_local_folders: Control,
    pub footnote: &'static str,
    pub colors: crate::tokens::Colors,
}

fn setup_address(typed: &str) -> Option<String> {
    normalize_server_url(typed).ok().map(|base| format!("{base}/setup"))
}

pub fn build_onboarding(input: &OnboardingInput, colors: crate::tokens::Colors) -> OnboardingModel {
    let sign_in = build_server_sign_in(&input.sign_in);
    let create_account_url = if input.setup_required || input.sign_in.uses_browser_session { None } else { setup_address(&input.sign_in.address) };
    OnboardingModel {
        title: "Welcome to Beatseam",
        lead: "Connect to your Beatseam server and your library, playlists and lyrics follow you from device to device.",
        card_title: "Connect to your server",
        setup_required: input.setup_required.then(|| SetupRequiredModel {
            hint: "This server has no accounts yet. The first account you create becomes its administrator.",
            create_account: Control::new("Create the first account", None, Action::CreateFirstAccount { url: "/setup".into() }),
        }),
        sign_in: (!input.setup_required).then_some(sign_in),
        create_account_link: create_account_url
            .map(|url| Control::new("New server with no accounts yet? Create the first account in a browser", None, Action::CreateFirstAccount { url })),
        use_local_folders: Control::new("Use folders on this device instead", None, Action::UseLocalFolders),
        footnote: "You can connect a server later from Settings.",
        colors,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerAccountModel {
    pub signed_in_label: &'static str,
    pub user_name: String,
    pub url_label: String,
    pub sync_status: String,
    pub error: Option<String>,
    pub sync_now: Control,
    pub manage_account: Option<Control>,
    pub sign_out: Control,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ServerScreenModel {
    pub title: &'static str,
    pub back: Control,
    pub active: Option<ServerAccountModel>,
    pub sign_in: Option<ServerSignInModel>,
}

pub fn build_server_screen(status: &ServerStatus, sign_in: &ServerSignInInput, extras: &AppExtras) -> ServerScreenModel {
    let active = if status.active {
        let sync_status = if status.syncing {
            "Syncing.".to_owned()
        } else if status.offline {
            let when = status.last_synced_at_ms.map_or_else(|| "your last sync".to_owned(), |t| format_ago(t, extras.now_ms));
            format!("Offline - showing the library as of {when}.")
        } else if let Some(t) = status.last_synced_at_ms {
            format!("Synced {}.", format_ago(t, extras.now_ms))
        } else {
            "Not synced yet.".to_owned()
        };
        Some(ServerAccountModel {
            signed_in_label: "Signed in as",
            user_name: status.user_name.clone().unwrap_or_else(|| "unknown".to_owned()),
            url_label: if status.url.is_empty() { "This site".to_owned() } else { status.url.clone() },
            sync_status,
            error: status.error.clone(),
            sync_now: Control::new("Sync now", None, Action::SyncServer).enabled(!status.syncing),
            manage_account: sign_in.uses_browser_session.then(|| Control::new("Manage your account", None, Action::ManageAccount)),
            sign_out: Control::new("Sign out", None, Action::SignOutServer),
        })
    } else {
        None
    };
    ServerScreenModel {
        title: "Beatseam server",
        back: Control::icon(Icon::Back, "Beatseam server", Action::CloseServerScreen),
        active,
        sign_in: (!status.active).then(|| build_server_sign_in(&ServerSignInInput { status_error: status.error.clone(), ..sign_in.clone() })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> ServerSignInInput {
        ServerSignInInput::default()
    }

    #[test]
    fn sign_in_form_covers_idle_awaiting_busy_and_errors() {
        let idle = build_server_sign_in(&input());
        assert!(!idle.sign_in.enabled);
        assert_eq!(idle.address_placeholder, Some("https://music.example.com"));
        let mut typed = input();
        typed.address = "https://music.example.com".into();
        assert!(build_server_sign_in(&typed).sign_in.enabled);

        typed.phase = SignInPhase::AwaitingApproval;
        typed.pending_code = Some(("ABCD-1234".into(), "https://music.example.com/device".into()));
        let awaiting = build_server_sign_in(&typed);
        assert!(awaiting.busy && !awaiting.address_editable && awaiting.cancel.is_some());
        let code = awaiting.awaiting.as_ref().unwrap();
        assert_eq!(code.user_code, "ABCD-1234");
        assert_eq!(code.open_page.action, Action::OpenApprovalPage { url: "https://music.example.com/device".into() });

        typed.phase = SignInPhase::Denied;
        assert_eq!(build_server_sign_in(&typed).denied_error, Some("That request was denied."));
        typed.phase = SignInPhase::Expired;
        assert_eq!(build_server_sign_in(&typed).expired_error, Some("That code expired. Try again."));

        let mut browser = input();
        browser.uses_browser_session = true;
        let browser_model = build_server_sign_in(&browser);
        assert!(browser_model.address.is_none());
        assert_eq!(browser_model.sign_in.action, Action::SignIn { address: String::new() });
    }

    #[test]
    fn onboarding_derives_the_setup_link_from_the_typed_address() {
        let mut inp = input();
        inp.address = "music.example.com".into();
        let model = build_onboarding(
            &OnboardingInput { sign_in: inp.clone(), setup_required: false },
            crate::tokens::colors_for(beatseam_app::ThemeMode::Light, "glaucous"),
        );
        assert_eq!(model.title, "Welcome to Beatseam");
        assert!(model.setup_required.is_none());
        assert_eq!(model.create_account_link.as_ref().unwrap().action, Action::CreateFirstAccount { url: "https://music.example.com/setup".into() });
        let browser = build_onboarding(
            &OnboardingInput { sign_in: ServerSignInInput { uses_browser_session: true, ..inp.clone() }, setup_required: false },
            crate::tokens::colors_for(beatseam_app::ThemeMode::Light, "glaucous"),
        );
        assert!(browser.create_account_link.is_none());
        let setup =
            build_onboarding(&OnboardingInput { sign_in: inp, setup_required: true }, crate::tokens::colors_for(beatseam_app::ThemeMode::Light, "glaucous"));
        assert!(setup.sign_in.is_none());
        assert_eq!(setup.setup_required.as_ref().unwrap().create_account.label, "Create the first account");
    }

    #[test]
    fn server_screen_shows_account_status_or_the_sign_in_form() {
        let extras = AppExtras { now_ms: 10_000_000.0, ..Default::default() };
        let inactive = ServerStatus {
            active: false,
            url: String::new(),
            user_name: None,
            is_admin: None,
            last_synced_at_ms: None,
            syncing: false,
            offline: false,
            error: None,
        };
        let model = build_server_screen(&inactive, &input(), &extras);
        assert!(model.active.is_none() && model.sign_in.is_some());
        let active = ServerStatus {
            active: true,
            url: "https://music.example.com".into(),
            user_name: Some("fox".into()),
            is_admin: Some(true),
            last_synced_at_ms: Some(9_800_000.0),
            syncing: false,
            offline: false,
            error: None,
        };
        let model = build_server_screen(&active, &input(), &extras);
        let account = model.active.unwrap();
        assert_eq!(account.user_name, "fox");
        assert_eq!(account.sync_status, "Synced 3 minutes ago.");
        assert!(model.sign_in.is_none());
        let offline = ServerStatus { offline: true, ..active.clone() };
        assert!(build_server_screen(&offline, &input(), &extras).active.unwrap().sync_status.contains("Offline - showing the library as of 3 minutes ago."));
        let mut browser = input();
        browser.uses_browser_session = true;
        assert!(build_server_screen(&active, &browser, &extras).active.unwrap().manage_account.is_some());
    }
}
