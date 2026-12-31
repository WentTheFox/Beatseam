//! The live player state drives the timer that moves the position on screen, so every change to the player has to
//! reach it. Runs without sound hardware: only the host's own state is looked at, never how far the audio got.

use std::sync::Arc;
use std::time::{Duration, Instant};

use beatseam_host::{FileSecrets, Host, HostConfig};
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
    let music = dir.join("music");
    std::fs::create_dir_all(&music).unwrap();
    std::fs::write(music.join("a.wav"), silent_wav(30)).unwrap();
    std::fs::write(music.join("list.m3u8"), "a.wav\n").unwrap();
    let mut host = Host::boot(HostConfig {
        data_dir: dir.join("data"),
        device_name: "test".into(),
        secrets: Box::new(FileSecrets::new(dir.join("data").join("token"))),
        input_modality: SyncInputModality::Keyboard,
        cover_art: Arc::new(|uri| uri),
    })
    .unwrap();

    host.add_folder_path(music);
    let playlist = |host: &Host| host.model().library.and_then(|l| l.roots.first().and_then(|r| r.playlists.first().map(|p| p.action.clone())));
    assert!(run_until(&mut host, |h| playlist(h).is_some()), "the folder was scanned");
    let open = playlist(&host).unwrap();
    host.dispatch(open);
    let row = |host: &Host| host.model().playlist.and_then(|p| p.track_list.rows.first().map(|r| r.primary_action.clone()));
    assert!(run_until(&mut host, |h| row(h).is_some()), "the playlist opened");
    let Some(play @ Action::PlayTrack { .. }) = row(&host) else { panic!("no play action") };
    host.dispatch(play);
    let playing = |h: &Host| h.model().mini_player.is_playing;
    assert!(run_until(&mut host, playing), "it plays");

    host.dispatch(Action::PlayPause);
    assert!(run_until(&mut host, |h| !playing(h) && h.next_wake().is_none()), "paused, nothing left to time");
    host.dispatch(Action::PlayPause);
    assert!(run_until(&mut host, playing), "it resumes");
    host.pump();
    assert!(host.next_wake().is_some(), "the position timer runs again");

    drop(host);
    let _ = std::fs::remove_dir_all(dir);
}
