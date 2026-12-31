//! Each user's Last.fm link, kept on the server: the app credentials never leave it, and neither does the session
//! key, which is sealed at rest. Apps ask the server to connect, say what's playing and hand over scrobbles; the
//! server signs and sends them. The port of `apps/server/src/lastfm`.

pub mod client;
pub mod handlers;
