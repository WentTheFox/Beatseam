//! Between the host and the page: one host, the signal its view model is published into, and what makes it run (the
//! person's input, the runtime's next timer, a reply arriving, and the audio worklet asking for more).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use beatseam_host::{Host, HostConfig, SIGNED_OUT, SecretBackend};
use beatseam_viewmodel::{Action, AppViewModel, SyncInputModality, UiHost};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::overlays::App;
use crate::playlist_dialog::{Dialog, PlaylistDialog};

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static MODEL: RefCell<Option<RwSignal<AppViewModel>>> = const { RefCell::new(None) };
    static DIALOG: Cell<Option<RwSignal<Option<Dialog>>>> = const { Cell::new(None) };
    static TIMER: Cell<Option<i32>> = const { Cell::new(None) };
    static DUE_NOW: Cell<bool> = const { Cell::new(false) };
    /// The one callback every timer runs, so that arming one allocates nothing.
    static ON_TIMER: Closure<dyn FnMut()> = Closure::new(|| {
        TIMER.set(None);
        DUE_NOW.set(false);
        pump();
    });
}

/// The server's session cookie is the sign-in: there is no token to keep.
struct NoSecrets;

impl SecretBackend for NoSecrets {
    fn get(&self) -> Option<String> {
        None
    }
    fn set(&self, _value: Option<&str>) {}
}

fn window() -> web_sys::Window {
    web_sys::window().expect("running in a page")
}

pub async fn boot() {
    let config = HostConfig {
        data_dir: Default::default(),
        device_name: "Web browser".into(),
        secrets: Box::new(NoSecrets),
        input_modality: SyncInputModality::Keyboard,
        cover_art: Arc::new(|uri| uri),
    };
    let mut host = match Host::boot_web(config).await {
        Ok(host) => host,
        Err(e) if e == SIGNED_OUT => {
            let _ = window().location().assign("/login");
            return;
        }
        Err(e) => return failed(&e),
    };
    host.set_viewport_width(width());
    host.set_wake_notifier(Arc::new(|| schedule(0)));
    host.attach_media_controls(|| schedule(0));
    let (audio, mixer) = host.web_audio();
    let model = RwSignal::new(host.model());
    MODEL.set(Some(model));
    HOST.set(Some(host));
    listen(audio.clone());
    document().body().expect("body").set_inner_html("");
    let dialog = RwSignal::new(None);
    DIALOG.set(Some(dialog));
    leptos::mount::mount_to_body(move || view! { <App model/><PlaylistDialog open=dialog/> });
    pump();
    let started = audio.start(move |out| {
        if let Ok(mut mixer) = mixer.lock() {
            mixer.render(out, 2);
        }
        schedule(0);
    });
    if let Err(e) = started.await {
        failed(&format!("Sound can't play in this browser: {e}"));
    }
}

fn failed(message: &str) {
    if let Some(body) = document().body() {
        body.set_text_content(Some(&format!("Beatseam couldn't start. {message}")));
    }
}

fn width() -> f32 {
    window().inner_width().ok().and_then(|w| w.as_f64()).unwrap_or(1200.0) as f32
}

fn listen(audio: platform_web::WebAudio) {
    let resize = Closure::<dyn FnMut()>::new(|| with_host(|host| host.set_viewport_width(width())));
    let _ = window().add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
    resize.forget();
    // Browsers only let sound start from the person's own input.
    let resume = Closure::<dyn FnMut()>::new(move || audio.resume());
    for event in ["pointerdown", "keydown"] {
        let _ = window().add_event_listener_with_callback_and_bool(event, resume.as_ref().unchecked_ref(), true);
    }
    resume.forget();
}

/// Runs the host after `millis`, replacing any run already waiting. A run already due at once is left alone, so a
/// stream of wake ups can't keep putting it off.
fn schedule(millis: i32) {
    if millis == 0 && DUE_NOW.get() {
        return;
    }
    if let Some(timer) = TIMER.take() {
        window().clear_timeout_with_handle(timer);
    }
    DUE_NOW.set(millis == 0);
    ON_TIMER.with(|callback| {
        TIMER.set(window().set_timeout_with_callback_and_timeout_and_arguments_0(callback.as_ref().unchecked_ref(), millis).ok());
    });
}

/// Lets the host run, then publishes what it now shows.
fn pump() {
    let Some((next, open, wake)) = HOST.with_borrow_mut(|host| {
        let host = host.as_mut()?;
        host.pump();
        Some((host.model(), host.take_open_url(), host.next_wake()))
    }) else {
        return;
    };
    if let Some(model) = MODEL.with_borrow(|m| *m)
        && model.with_untracked(|current| *current != next)
    {
        model.set(next);
    }
    if let Some(url) = open {
        // The server's own pages replace this one; anything else gets a tab of its own.
        if url.starts_with('/') {
            let _ = window().location().assign(&url);
        } else {
            let _ = window().open_with_url_and_target(&url, "_blank");
        }
    }
    if let Some(wake) = wake {
        schedule(i32::try_from(wake.as_millis()).unwrap_or(i32::MAX));
    }
}

fn with_host(change: impl FnOnce(&mut Host)) {
    HOST.with_borrow_mut(|host| {
        if let Some(host) = host.as_mut() {
            change(host);
        }
    });
    pump();
}

pub fn act(action: Action) {
    // Some actions only ask the view to ask the person first.
    let open_title = || MODEL.with_borrow(|m| *m).and_then(|m| m.with_untracked(|m| m.playlist.as_ref().map(|p| p.title.clone())));
    let dialog = match &action {
        Action::StartCreatePlaylist { .. } => Some(Dialog::Create),
        Action::RenamePlaylist => open_title().map(Dialog::Rename),
        Action::DeletePlaylist => open_title().map(Dialog::Delete),
        _ => None,
    };
    match dialog {
        Some(dialog) => {
            if let Some(open) = DIALOG.get() {
                open.set(Some(dialog));
            }
        }
        None => with_host(|host| host.dispatch(action)),
    }
}

/// The confirmed deletion, which [`act`] would ask about again.
pub fn delete_playlist() {
    with_host(|host| host.dispatch(Action::DeletePlaylist));
}

pub fn create_playlist(name: String) {
    with_host(|host| host.create_user_playlist(name));
}

pub fn rename_playlist(name: String) {
    with_host(|host| host.rename_playlist(name));
}

pub fn search(query: String) {
    with_host(|host| host.set_search_query(query));
}

pub fn search_query() -> String {
    HOST.with_borrow(|host| host.as_ref().map(|h| h.search_query()).unwrap_or_default())
}

pub fn toggle_notifications() {
    with_host(|host| host.toggle_notifications());
}
