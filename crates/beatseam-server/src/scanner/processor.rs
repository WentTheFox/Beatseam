use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use beatseam_core::analysis::{ANALYSIS_ALGORITHM_VERSION, analyze_track, is_analysis_fresh};
use beatseam_core::audio::DecodedAudio;
use beatseam_core::file_access::{FileAccess as _, FileRef};
use beatseam_core::js_compat::js_number;
use beatseam_core::library_store::{AnalysisResult, LibraryStore as _, TrackRecord};
use beatseam_core::metadata::{
    METADATA_PARSER_VERSION, MetadataService, id3v2_tag_length, read_embedded_lyrics,
};
use beatseam_tags::LoftyTagReader;
use laravel::db;
use tokio::io::AsyncReadExt as _;
use tokio::process::Command;

use crate::clock;
use crate::library::files::ServerFileAccess;
use crate::library::store::ServerStore;

const EMBEDDED_LYRICS_VERSION: u32 = 1;
const MAX_TAG_BYTES: u64 = 32 * 1024 * 1024;
const SAMPLE_RATE: u32 = 44100;
const CHANNELS: usize = 2;

pub fn to_file_ref(track: &TrackRecord) -> FileRef {
    FileRef {
        id: track.file_id.clone(),
        name: track.relative_path.rsplit('/').next().unwrap_or(&track.relative_path).to_owned(),
        relative_path: track.relative_path.clone(),
        size_bytes: track.size_bytes,
        last_modified_ms: track.last_modified_ms,
    }
}

pub fn track_fingerprint(track: &TrackRecord) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        track.size_bytes,
        js_number(track.last_modified_ms),
        METADATA_PARSER_VERSION,
        ANALYSIS_ALGORITHM_VERSION,
        EMBEDDED_LYRICS_VERSION
    )
}

pub struct Processor {
    files: Arc<ServerFileAccess>,
    store: Arc<ServerStore>,
    fail_analysis: Vec<String>,
}

impl Processor {
    pub fn new(files: Arc<ServerFileAccess>, store: Arc<ServerStore>, fail_analysis: Vec<String>) -> Self {
        Self {
            files,
            store,
            fail_analysis,
        }
    }

    pub async fn read_metadata(&self, track: &TrackRecord) -> Result<(), String> {
        let file = to_file_ref(track);
        let service = MetadataService::new(self.files.clone(), self.store.clone(), Arc::new(LoftyTagReader));
        let mut metadata = service
            .ensure_track_metadata(&file, false)
            .await
            .map_err(|error| error.to_string())?;
        let mut changed = false;
        if metadata.duration_seconds.is_none() {
            let path = self.files.absolute_path_of(&file).await.map_err(|error| error.to_string())?;
            if let Some(duration) = probe_duration_seconds(&path).await {
                metadata.duration_seconds = Some(duration);
                changed = true;
            }
        }
        let sha256 = metadata
            .content_hash
            .as_deref()
            .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
        if !sha256 {
            let hash = self.files.content_hash(&file).await.map_err(|error| error.to_string())?;
            if let Some(hash) = hash {
                metadata.content_hash = Some(hash);
                changed = true;
            }
        }
        if changed {
            self.store
                .put_metadata(metadata)
                .await
                .map_err(|error| error.to_string())?;
        }
        self.read_lyrics_from_tag(track).await
    }

    async fn read_lyrics_from_tag(&self, track: &TrackRecord) -> Result<(), String> {
        if !track.relative_path.to_lowercase().ends_with(".mp3") {
            return Ok(());
        }
        let file_id = track.file_id.clone();
        #[derive(db::FromRow)]
        struct ExistingRow {
            size_bytes: i64,
            last_modified_ms: f64,
        }
        let existing = db::query!(
            "SELECT size_bytes, last_modified_ms FROM embedded_lyrics WHERE file_id = {file_id}"
        )
        .select_one_as::<ExistingRow>()
        .await
        .map_err(|error| error.to_string())?;
        if let Some(existing) = &existing
            && existing.size_bytes == track.size_bytes as i64
            && existing.last_modified_ms == track.last_modified_ms
        {
            return Ok(());
        }
        let file = to_file_ref(track);
        let path = self.files.absolute_path_of(&file).await.map_err(|error| error.to_string())?;
        let mut handle = tokio::fs::File::open(&path).await.map_err(|error| error.to_string())?;
        let mut header = [0u8; 10];
        let mut read = 0usize;
        while read < header.len() {
            let n = handle.read(&mut header[read..]).await.map_err(|error| error.to_string())?;
            if n == 0 {
                break;
            }
            read += n;
        }
        let length = id3v2_tag_length(&header[..read]) as u64;
        let mut text: Option<String> = None;
        if length > 0 && length <= MAX_TAG_BYTES {
            let mut tag = vec![0u8; length as usize];
            let mut read = 0usize;
            while read < tag.len() {
                let n = handle.read(&mut tag[read..]).await.map_err(|error| error.to_string())?;
                if n == 0 {
                    break;
                }
                read += n;
            }
            text = read_embedded_lyrics(&tag[..read]);
        }
        let text_column = text.clone();
        let size_bytes = track.size_bytes as i64;
        let last_modified_ms = track.last_modified_ms;
        db::query!(
            "INSERT INTO embedded_lyrics (file_id, text, size_bytes, last_modified_ms)
             VALUES ({file_id}, {text_column}, {size_bytes}, {last_modified_ms})
             ON CONFLICT (file_id) DO UPDATE SET
               text = EXCLUDED.text, size_bytes = EXCLUDED.size_bytes, last_modified_ms = EXCLUDED.last_modified_ms"
        )
        .insert()
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub async fn analyze(&self, track: &TrackRecord) -> Result<(), String> {
        let file = to_file_ref(track);
        let existing = self.store.get_analysis(&track.file_id).await.map_err(|error| error.to_string())?;
        if is_analysis_fresh(existing.as_ref(), &file) {
            return Ok(());
        }
        let basename = track.relative_path.rsplit('/').next().unwrap_or(&track.relative_path);
        if self.fail_analysis.iter().any(|name| !name.is_empty() && name == basename) {
            return Err("analysis failed (test hook)".to_owned());
        }
        let path = self.files.absolute_path_of(&file).await.map_err(|error| error.to_string())?;
        let decoded = decode_with_ffmpeg(&path).await?;
        let analysis = analyze_track(&decoded);
        let result = AnalysisResult {
            file_id: track.file_id.clone(),
            normalization_gain: analysis.normalization_gain,
            analyzed_at_ms: clock::now_ms() as f64,
            size_bytes: track.size_bytes,
            last_modified_ms: track.last_modified_ms,
            algorithm_version: ANALYSIS_ALGORITHM_VERSION,
        };
        self.store.put_analysis(result).await.map_err(|error| error.to_string())?;
        Ok(())
    }
}

async fn decode_with_ffmpeg(absolute_path: &Path) -> Result<DecodedAudio, String> {
    let channels = CHANNELS.to_string();
    let sample_rate = SAMPLE_RATE.to_string();
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-protocol_whitelist", "file,pipe"])
        .arg("-i")
        .arg(absolute_path)
        .args(["-vn", "-f", "f32le", "-ac", &channels, "-ar", &sample_rate, "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let code = output.status.code().map_or_else(|| "unknown".to_owned(), |code| code.to_string());
        return Err(format!("ffmpeg exited with {code}: {}", stderr.trim()));
    }
    let bytes = output.stdout;
    let frame_bytes = 4 * CHANNELS;
    let frames = bytes.len() / frame_bytes;
    if frames == 0 {
        return Err("ffmpeg decoded no audio".to_owned());
    }
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    for frame in bytes.chunks_exact(frame_bytes) {
        let l = f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let r = f32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
        left.push(l);
        right.push(r);
    }
    Ok(DecodedAudio {
        sample_rate: SAMPLE_RATE,
        channel_data: vec![left, right], stream: None })
}

async fn probe_duration_seconds(absolute_path: &Path) -> Option<f64> {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-protocol_whitelist", "file,pipe", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(absolute_path)
        .stdin(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let seconds: f64 = text.trim().parse().ok()?;
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}
