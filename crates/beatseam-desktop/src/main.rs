//! `beatseam-desktop`: the GPUI desktop app. Boots the real host (SQLite library, mode-aware file access,
//! mixer engine + cpal output, server connection, offline library), bundles IBM Plex Sans for deterministic
//! text, and opens the Beatseam window. Data lives in the platform data directory (see
//! `platform_desktop::data_dir`; `BEATSEAM_DATA_DIR` overrides it).
#![allow(clippy::type_complexity, clippy::arc_with_non_send_sync, clippy::too_many_arguments)] // see beatseam-core's lib.rs

use std::borrow::Cow;

use gpui::{App, Bounds, KeyBinding, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use beatseam_host::{FileSecrets, Host, HostConfig};
use beatseam_ui::BeatseamAppView;
use beatseam_viewmodel::SyncInputModality;
use beatseam_ui::slider::bind_slider_keys;
use beatseam_ui::text_input::{Backspace, Copy, Cut, Delete, End, Home, Left, Paste, Right, SelectAll, SelectLeft, SelectRight, ShowCharacterPalette};

fn bind_text_input_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("TextInput")),
        KeyBinding::new("delete", Delete, Some("TextInput")),
        KeyBinding::new("left", Left, Some("TextInput")),
        KeyBinding::new("right", Right, Some("TextInput")),
        KeyBinding::new("shift-left", SelectLeft, Some("TextInput")),
        KeyBinding::new("shift-right", SelectRight, Some("TextInput")),
        KeyBinding::new("ctrl-a", SelectAll, Some("TextInput")),
        KeyBinding::new("ctrl-v", Paste, Some("TextInput")),
        KeyBinding::new("ctrl-c", Copy, Some("TextInput")),
        KeyBinding::new("ctrl-x", Cut, Some("TextInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("ctrl-shift-space", ShowCharacterPalette, Some("TextInput")),
    ]);
}

fn main() {
    let data_dir = platform_desktop::data_dir();
    let config = HostConfig {
        secrets: Box::new(FileSecrets::new(data_dir.join("secret.token"))),
        device_name: "Beatseam Desktop".to_owned(),
        input_modality: SyncInputModality::Keyboard,
        cover_art: std::sync::Arc::new(|uri| uri),
        data_dir,
    };
    let host = match Host::boot(config) {
        Ok(host) => host,
        Err(e) => {
            eprintln!("beatseam-desktop: failed to start: {e}");
            std::process::exit(1);
        }
    };

    application().run(|cx: &mut App| {
        // Bundled IBM Plex Sans so text shapes the same everywhere (and in headless captures).
        let fonts: Vec<Cow<[u8]>> = vec![
            Cow::Borrowed(include_bytes!("../../beatseam-ui/assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../beatseam-ui/assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
        ];
        if let Err(e) = cx.text_system().add_fonts(fonts) {
            eprintln!("beatseam-desktop: couldn't load bundled fonts: {e}");
        }
        bind_text_input_keys(cx);
        bind_slider_keys(cx);
        beatseam_ui::screens::bind_lyrics_sync_keys(cx);

        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Beatseam".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_window, cx| BeatseamAppView::create(host, cx),
        )
        .expect("failed to open the Beatseam window");
    });
}
