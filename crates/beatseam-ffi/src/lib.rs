//! The boundary between the Compose app and the shared Rust app. The [`Host`] is single-threaded, so it lives on a
//! thread of its own: Kotlin sends commands to it, and it pushes view model snapshots back through [`AppListener`].
//! The thread sleeps until a command arrives, a timer in the app is due or the mixer reports a finished track.
#![allow(clippy::arc_with_non_send_sync)]

#[cfg(target_os = "android")]
mod android_context;
mod art;
mod logging;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use beatseam_host::{Host, HostConfig, SecretBackend};
use beatseam_viewmodel::{Action, AppViewModel, Icon, SyncInputModality, TrackRowModel, UiHost};

use crate::art::ArtStore;

uniffi::setup_scaffolding!();

/// Implemented by the app over the Android Keystore.
#[uniffi::export(callback_interface)]
pub trait SecretStorage: Send + Sync {
    fn get(&self) -> Option<String>;
    fn set(&self, value: Option<String>);
}

/// Called on the core thread; implementations hand off to their own thread as needed.
#[uniffi::export(callback_interface)]
pub trait AppListener: Send + Sync {
    /// The whole view model, except the track rows (see [`AppListener::on_rows`]).
    fn on_model(&self, model: AppViewModel);
    /// The open playlist's rows, sent only when they change: they can be thousands long.
    fn on_rows(&self, rows: Vec<TrackRowModel>);
    fn on_open_url(&self, url: String);
}

#[derive(Debug, uniffi::Error)]
pub enum BootError {
    Failed { reason: String },
}

impl std::fmt::Display for BootError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::Failed { reason } = self;
        f.write_str(reason)
    }
}

impl std::error::Error for BootError {}

struct Secrets(Box<dyn SecretStorage>);

impl SecretBackend for Secrets {
    fn get(&self) -> Option<String> {
        self.0.get()
    }

    fn set(&self, value: Option<&str>) {
        self.0.set(value.map(str::to_owned))
    }
}

enum Command {
    Run(Box<dyn FnOnce(&mut Host) + Send>),
    /// Something happened that only a pump picks up.
    Wake,
    /// The UI (re)attached and needs everything again.
    Refresh,
    Shutdown,
}

/// The running app. One per process.
#[derive(uniffi::Object)]
pub struct BeatseamCore {
    commands: Sender<Command>,
    art: Arc<Mutex<ArtStore>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

#[uniffi::export]
impl BeatseamCore {
    /// Opens the library under `data_dir` and restores the last session.
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        device_name: String,
        secrets: Box<dyn SecretStorage>,
        listener: Box<dyn AppListener>,
    ) -> Result<Arc<Self>, BootError> {
        logging::install();
        let (commands, inbox) = channel();
        let (booted_tx, booted) = channel();
        let art = Arc::new(Mutex::new(ArtStore::default()));
        let interning = art.clone();
        let waker = commands.clone();
        let thread = std::thread::Builder::new()
            .name("beatseam-core".into())
            .spawn(move || {
                let config = HostConfig {
                    data_dir: PathBuf::from(data_dir),
                    device_name,
                    secrets: Box::new(Secrets(secrets)),
                    input_modality: SyncInputModality::Touch,
                    cover_art: Arc::new(move |uri| interning.lock().unwrap_or_else(PoisonError::into_inner).intern(uri)),
                };
                let host = match Host::boot(config) {
                    Ok(host) => host,
                    Err(reason) => {
                        let _ = booted_tx.send(Err(reason));
                        return;
                    }
                };
                host.set_audio_event_notifier(Arc::new(move || {
                    let _ = waker.send(Command::Wake);
                }));
                let _ = booted_tx.send(Ok(()));
                run(host, &inbox, &*listener);
            })
            .map_err(|e| BootError::Failed { reason: e.to_string() })?;
        match booted.recv() {
            Ok(Ok(())) => Ok(Arc::new(Self { commands, art, thread: Mutex::new(Some(thread)) })),
            Ok(Err(reason)) => Err(BootError::Failed { reason }),
            Err(_) => Err(BootError::Failed { reason: "the core thread stopped while starting".into() }),
        }
    }

    pub fn dispatch(&self, action: Action) {
        self.run(move |host| host.dispatch(action));
    }

    pub fn set_search_query(&self, query: String) {
        self.run(move |host| host.set_search_query(query));
    }

    pub fn set_server_address(&self, address: String) {
        self.run(move |host| host.set_server_address(address));
    }

    pub fn set_viewport_width(&self, width: f32) {
        self.run(move |host| host.set_viewport_width(width));
    }

    pub fn toggle_notifications(&self) {
        self.run(|host| host.toggle_notifications());
    }

    pub fn add_folder(&self, path: String) {
        self.run(move |host| host.add_folder_path(PathBuf::from(path)));
    }

    pub fn add_lyrics_folder(&self, path: String) {
        self.run(move |host| host.add_lyrics_folder_path(PathBuf::from(path)));
    }

    pub fn pick_lyrics_file(&self, path: String) {
        self.run(move |host| host.pick_lyrics_file_path(PathBuf::from(path)));
    }

    pub fn create_playlist_folder(&self, root_id: String, path: String) {
        self.run(move |host| host.create_playlist_folder(root_id, PathBuf::from(path)));
    }

    /// Pushes the current model and rows again, for a UI that just attached.
    pub fn refresh(&self) {
        let _ = self.commands.send(Command::Refresh);
    }

    /// The image bytes behind an `art:` key from a snapshot.
    pub fn cover(&self, key: String) -> Option<Vec<u8>> {
        self.art.lock().unwrap_or_else(PoisonError::into_inner).bytes(&key)
    }

    /// Stops the core thread and the audio with it. Must not be called from a listener callback.
    pub fn shutdown(&self) {
        let _ = self.commands.send(Command::Shutdown);
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

impl BeatseamCore {
    fn run(&self, command: impl FnOnce(&mut Host) + Send + 'static) {
        let _ = self.commands.send(Command::Run(Box::new(command)));
    }
}

/// The 24x24 SVG path data for an icon, the same glyphs every renderer draws.
#[uniffi::export]
pub fn icon_path(icon: Icon) -> String {
    beatseam_viewmodel::icon_path(icon).to_owned()
}

#[derive(Default)]
struct Sent {
    model: Option<AppViewModel>,
    rows: Option<Vec<TrackRowModel>>,
}

fn publish(host: &mut Host, sent: &mut Sent, listener: &dyn AppListener) {
    let mut model = host.model();
    let rows = model.playlist.as_mut().map(|p| std::mem::take(&mut p.track_list.rows)).unwrap_or_default();
    // Rows first: a UI switching playlists should never show the new title over the old rows.
    if sent.rows.as_ref() != Some(&rows) {
        listener.on_rows(rows.clone());
        sent.rows = Some(rows);
    }
    if sent.model.as_ref() != Some(&model) {
        listener.on_model(model.clone());
        sent.model = Some(model);
    }
    if let Some(url) = host.take_open_url() {
        listener.on_open_url(url);
    }
}

fn run(mut host: Host, inbox: &Receiver<Command>, listener: &dyn AppListener) {
    let mut sent = Sent::default();
    loop {
        host.pump();
        publish(&mut host, &mut sent, listener);
        let first = match host.next_wake() {
            Some(wait) => match inbox.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            },
        };
        let Some(first) = first else { continue };
        // Moves the app's clock to now before anything starts a timer from it.
        host.pump();
        for command in std::iter::once(first).chain(inbox.try_iter()) {
            match command {
                Command::Run(run) => run(&mut host),
                Command::Wake => {}
                Command::Refresh => sent = Sent::default(),
                Command::Shutdown => return,
            }
        }
    }
}
