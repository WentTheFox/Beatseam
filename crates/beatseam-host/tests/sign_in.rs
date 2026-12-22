//! A server holds the "waiting for approval" request open, and the host has one thread: the code to approve has to
//! reach the screen while that request is still out.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use beatseam_host::{FileSecrets, Host, HostConfig};
use beatseam_viewmodel::screens::lyrics_sync::SyncInputModality;
use beatseam_viewmodel::{Action, UiHost};

fn answer(mut stream: TcpStream, body: &str) {
    let response = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
    stream.write_all(response.as_bytes()).unwrap();
}

#[test]
fn the_sign_in_code_shows_while_the_server_holds_the_wait_open() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            if request.contains("/device/code") {
                answer(stream, r#"{"deviceCode":"d","userCode":"ABCD-EFGH","verificationUri":"http://x/device","expiresInSeconds":600,"intervalSeconds":5}"#);
            } else if request.contains("/device/") {
                held.push(stream); // never answered
            } else {
                answer(stream, r#"{"apiVersion":1,"minApiVersion":1,"setupRequired":false}"#);
            }
        }
    });

    let dir = std::env::temp_dir().join(format!("beatseam-sign-in-{}", std::process::id()));
    let mut host = Host::boot(HostConfig {
        data_dir: dir.clone(),
        device_name: "test".into(),
        secrets: Box::new(FileSecrets::new(dir.join("token"))),
        input_modality: SyncInputModality::Keyboard,
        cover_art: Arc::new(|uri| uri),
    })
    .unwrap();

    host.set_server_address(address.clone());
    host.dispatch(Action::SignIn { address });

    let started = Instant::now();
    let code = loop {
        host.pump();
        let sign_in = host.model().onboarding.and_then(|s| s.sign_in);
        if let Some(code) = sign_in.as_ref().and_then(|s| s.awaiting.as_ref()) {
            break code.user_code.clone();
        }
        assert!(started.elapsed() < Duration::from_secs(5), "no code shown: {sign_in:?}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(code, "ABCD-EFGH");

    drop(host);
    let _ = std::fs::remove_dir_all(dir);
}
