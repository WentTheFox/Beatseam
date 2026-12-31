//! The live player state drives the timer that moves the position on screen, so every change to the player has to
//! reach it. Runs without sound hardware: only the host's own state is looked at, never how far the audio got.
//! The library is a signed-in one whose server can't be reached, with its one track already downloaded.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use beatseam_core::http::block_on;
use beatseam_core::library_store::{LibraryStore, PlaylistRecord, TrackRecord};
use beatseam_host::{FileSecrets, Host, HostConfig};
use beatseam_native::SqliteLibraryStore;
use beatseam_viewmodel::screens::lyrics_sync::SyncInputModality;
use beatseam_viewmodel::{Action, UiHost};

fn silent_wav(seconds: u32) -> Vec<u8> {
    let (rate, data_len) = (8_000u32, 8_000 * 2 * seconds);
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for part in [16u32, 0x0001_0001, rate, rate * 2, 0x0010_0002] {
        wav.extend_from_slice(&part.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.resize(wav.len() + data_len as usize, 0);
    wav
}

/// What an earlier run would have left behind: the sign-in, the synced library and the downloaded copy.
fn seed(data: &Path, audio: &[u8]) {
    std::fs::create_dir_all(data.join("offline")).unwrap();
    let store = SqliteLibraryStore::open(&data.join("beatseam.db")).unwrap();
    let setting = |key: &str, value: &str| block_on(store.put_setting(key, value)).unwrap();
    setting("serverMode.config", r#"{"url":"http://127.0.0.1:9","token":"test","userName":"test"}"#);
    setting("serverMode.roots", r#"[{"id":"r","displayName":"Music","kind":"library"}]"#);
    setting(
        "offline.index",
        &format!(r#"[{{"fileId":"a","sizeBytes":{},"sha256":"{}","downloadedAtMs":1,"lastUsedAtMs":1,"pinned":true}}]"#, audio.len(), "0".repeat(64)),
    );
    let track = TrackRecord {
        file_id: "a".into(),
        root_id: "r".into(),
        relative_path: "a.wav".into(),
        size_bytes: audio.len() as u64,
        last_modified_ms: 0.0,
        missing: false,
    };
    block_on(store.upsert_track(track)).unwrap();
    let list = PlaylistRecord { id: "p".into(), root_id: "r".into(), file_id: "p".into(), name: "list".into(), track_file_ids: vec!["a".into()] };
    block_on(store.upsert_playlist(list)).unwrap();
    // The download's file name: the id, then its FNV-1a hash.
    let stem = data.join("offline").join("a-af63dc4c8601ec8c");
    std::fs::write(stem.with_extension("bin"), audio).unwrap();
    std::fs::write(stem.with_extension("id"), "a").unwrap();
}

/// Runs the host the way its thread does, until `done` or for two seconds.
fn run_until(host: &mut Host, done: impl Fn(&Host) -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(2) {
        host.pump();
        if done(host) {
            return true;
        }
        std::thread::sleep(host.next_wake().unwrap_or(Duration::from_millis(5)).min(Duration::from_millis(20)));
    }
    false
}

#[test]
fn resuming_after_a_pause_keeps_the_position_timer_running() {
    let dir = std::env::temp_dir().join(format!("beatseam-resume-{}", std::process::id()));
    seed(&dir.join("data"), &silent_wav(30));
    let mut host = Host::boot(HostConfig {
        data_dir: dir.join("data"),
        device_name: "test".into(),
        secrets: Box::new(FileSecrets::new(dir.join("data").join("token"))),
        input_modality: SyncInputModality::Keyboard,
        cover_art: Arc::new(|uri| uri),
    })
    .unwrap();

    let playlist = |host: &Host| host.model().library.and_then(|l| l.roots.first().and_then(|r| r.playlists.first().map(|p| p.action.clone())));
    assert!(run_until(&mut host, |h| playlist(h).is_some()), "the library was loaded");
    let open = playlist(&host).unwrap();
    host.dispatch(open);
    let row = |host: &Host| host.model().playlist.and_then(|p| p.track_list.rows.first().map(|r| r.primary_action.clone()));
    assert!(run_until(&mut host, |h| row(h).is_some()), "the playlist opened");
    let Some(play @ Action::PlayTrack { .. }) = row(&host) else { panic!("no play action") };
    host.dispatch(play);
    let playing = |h: &Host| h.model().mini_player.is_playing;
    assert!(run_until(&mut host, playing), "it plays");

    host.dispatch(Action::PlayPause);
    // The position moves several times a second. A signed-in app has slower timers too, such as the playback report.
    let ticking = |h: &Host| h.next_wake().is_some_and(|wait| wait <= Duration::from_secs(1));
    assert!(run_until(&mut host, |h| !playing(h) && !ticking(h)), "paused, the position timer stops");
    host.dispatch(Action::PlayPause);
    assert!(run_until(&mut host, playing), "it resumes");
    host.pump();
    assert!(ticking(&host), "the position timer runs again");

    drop(host);
    let _ = std::fs::remove_dir_all(dir);
}
