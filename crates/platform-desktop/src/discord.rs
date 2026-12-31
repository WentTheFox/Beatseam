//! Discord Rich Presence over the desktop client's local IPC: the named pipe `discord-ipc-N` on Windows, a Unix socket
//! of the same name elsewhere. A thread of its own does the blocking reads and writes, and only wakes when there is a
//! new status to show, so a Discord that isn't running costs one failed open per track change.

use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{SystemTime, UNIX_EPOCH};

use beatseam_core::discord::{DiscordNowPlayingInfo, NonceGenerator, build_set_activity_frame};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
/// Far more than any reply to these two requests; anything longer isn't Discord.
const MAX_REPLY: u32 = 64 * 1024;

/// The status Discord shows for this process. Dropping it disconnects, which clears the status.
pub struct DiscordPresence {
    updates: Sender<Option<DiscordNowPlayingInfo>>,
}

impl DiscordPresence {
    pub fn new(application_id: &str) -> Self {
        let (updates, receiver) = channel();
        let application_id = application_id.to_owned();
        std::thread::spawn(move || run(&application_id, &receiver, connect));
        Self { updates }
    }

    /// `None` shows nothing.
    pub fn set(&self, info: Option<DiscordNowPlayingInfo>) {
        let _ = self.updates.send(info);
    }
}

fn run<S: Read + Write>(application_id: &str, updates: &Receiver<Option<DiscordNowPlayingInfo>>, mut connect: impl FnMut() -> Option<S>) {
    let mut session: Option<S> = None;
    let mut nonces = NonceGenerator::new();
    while let Ok(mut info) = updates.recv() {
        // Only the latest of what queued up while Discord was answering matters.
        while let Ok(newer) = updates.try_recv() {
            info = newer;
        }
        // Nothing to clear on a connection that was never made.
        if info.is_none() && session.is_none() {
            continue;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        // Discord drops the status when the process it names exits.
        let frame = build_set_activity_frame(info.as_ref(), &nonces.next(now)).replace("\"pid\":0,", &format!("\"pid\":{},", std::process::id()));
        // A connection can be stale (Discord restarted), so one failure is worth a fresh one.
        for _ in 0..2 {
            if session.is_none() {
                session = connect().and_then(|mut stream| handshake(&mut stream, application_id).ok().map(|()| stream));
            }
            let Some(stream) = session.as_mut() else { break };
            if request(stream, FRAME, &frame).is_ok() {
                break;
            }
            session = None;
        }
    }
}

fn handshake(stream: &mut (impl Read + Write), application_id: &str) -> io::Result<()> {
    let body = serde_json::json!({ "v": 1, "client_id": application_id }).to_string();
    request(stream, HANDSHAKE, &body)
}

/// Sends one message and reads the answer to it (a Windows pipe handle can't be read and written at once, and an unread
/// reply would fill the pipe).
fn request(stream: &mut (impl Read + Write), opcode: u32, body: &str) -> io::Result<()> {
    let mut message = Vec::with_capacity(8 + body.len());
    message.extend_from_slice(&opcode.to_le_bytes());
    message.extend_from_slice(&(body.len() as u32).to_le_bytes());
    message.extend_from_slice(body.as_bytes());
    stream.write_all(&message)?;
    stream.flush()?;

    let mut header = [0; 8];
    stream.read_exact(&mut header)?;
    let [o0, o1, o2, o3, l0, l1, l2, l3] = header;
    let (opcode, length) = (u32::from_le_bytes([o0, o1, o2, o3]), u32::from_le_bytes([l0, l1, l2, l3]));
    if length > MAX_REPLY {
        return Err(io::ErrorKind::InvalidData.into());
    }
    io::copy(&mut stream.take(length.into()), &mut io::sink())?;
    if opcode == CLOSE { Err(io::ErrorKind::ConnectionAborted.into()) } else { Ok(()) }
}

#[cfg(windows)]
fn connect() -> Option<std::fs::File> {
    (0..10).find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
}

#[cfg(unix)]
fn connect() -> Option<std::os::unix::net::UnixStream> {
    let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .find_map(std::env::var_os)
        .map_or_else(|| std::path::PathBuf::from("/tmp"), std::path::PathBuf::from);
    // Flatpak and Snap builds of Discord put the socket one level down.
    let dirs = [base.clone(), base.join("app/com.discordapp.Discord"), base.join("snap.discord")];
    dirs.iter().flat_map(|dir| (0..10).map(move |i| dir.join(format!("discord-ipc-{i}")))).find_map(|path| std::os::unix::net::UnixStream::connect(path).ok())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Answers every message with a reply of the next opcode in `replies`, and records what was sent.
    #[derive(Clone)]
    struct Fake {
        sent: Rc<RefCell<Vec<(u32, String)>>>,
        replies: Rc<RefCell<Vec<u32>>>,
        unread: Vec<u8>,
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let opcode = u32::from_le_bytes(buf[..4].try_into().unwrap());
            self.sent.borrow_mut().push((opcode, String::from_utf8(buf[8..].to_vec()).unwrap()));
            let reply = if self.replies.borrow().is_empty() { FRAME } else { self.replies.borrow_mut().remove(0) };
            self.unread = [reply.to_le_bytes(), 2u32.to_le_bytes()].concat();
            self.unread.extend_from_slice(b"{}");
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.unread.len());
            buf[..n].copy_from_slice(&self.unread[..n]);
            self.unread.drain(..n);
            Ok(n)
        }
    }

    fn info(title: &str) -> Option<DiscordNowPlayingInfo> {
        Some(DiscordNowPlayingInfo { title: title.into(), artist: "A".into(), started_at_unix_ms: 1, album_art_url: None })
    }

    fn drive(updates: Vec<Option<DiscordNowPlayingInfo>>, replies: Vec<u32>) -> Vec<(u32, String)> {
        let fake = Fake { sent: Rc::default(), replies: Rc::new(RefCell::new(replies)), unread: Vec::new() };
        let (sender, receiver) = channel();
        for update in updates {
            sender.send(update).unwrap();
        }
        drop(sender);
        let stream = fake.clone();
        run("app", &receiver, move || Some(stream.clone()));
        fake.sent.take()
    }

    #[test]
    fn handshakes_then_sends_only_the_latest_status_with_this_process() {
        let sent = drive(vec![info("old"), info("new")], Vec::new());
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].0, HANDSHAKE);
        assert!(sent[0].1.contains("\"client_id\":\"app\""));
        assert_eq!(sent[1].0, FRAME);
        assert!(sent[1].1.contains("\"details\":\"new\""));
        assert!(sent[1].1.contains(&format!("\"pid\":{},", std::process::id())));
    }

    #[test]
    fn reconnects_once_when_discord_closes_the_connection() {
        let sent = drive(vec![info("t")], vec![FRAME, CLOSE]);
        let opcodes: Vec<u32> = sent.iter().map(|m| m.0).collect();
        assert_eq!(opcodes, [HANDSHAKE, FRAME, HANDSHAKE, FRAME]);
    }

    #[test]
    fn does_not_connect_just_to_clear() {
        assert!(drive(vec![None], Vec::new()).is_empty());
    }
}
