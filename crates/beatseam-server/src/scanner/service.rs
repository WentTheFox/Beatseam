use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use beatseam_api::{JobCountsDto, ScanFailureDto, ScanJobDto, ScanLastDto, ScanStatusDto, ScanWorkersDto};
use beatseam_core::file_access::RootKind;
use beatseam_core::library_scan::{is_audio_file_name, prune_orphaned_root_data, scan_root, walk_directory};
use beatseam_core::library_store::{LibraryStore as _, TrackRecord};
use beatseam_core::lyrics::{
    LyricsCandidate, LyricsLoader, encode_lyrics_file_index, find_auto_lyrics_match,
    lyrics_file_index_setting_key,
};
use laravel::db;
use tokio::sync::{Mutex, Notify, broadcast};

use crate::api_error::ApiFailure;
use crate::clock;
use crate::library::files::ServerFileAccess;
use crate::library::store::ServerStore;
use crate::scanner::processor::{Processor, track_fingerprint};
use crate::scanner::queue::{ClaimedJob, JobCounts, JobQueue};

fn err(message: impl Into<String>) -> laravel::Error {
    ApiFailure::bad_request(message.into()).into()
}

#[derive(Default)]
struct Stats {
    succeeded: AtomicU64,
    failed_attempts: AtomicU64,
    skipped: AtomicU64,
    in_flight: AtomicU64,
}

enum JobOutcome {
    Done { succeeded: bool },
    Failed { stage: String, message: String },
}

pub struct ScannerService {
    files: Arc<ServerFileAccess>,
    store: Arc<ServerStore>,
    queue: JobQueue,
    processor: Processor,
    workers: usize,
    max_attempts: u32,
    backoff_ms: u64,
    pub scan_on_start: bool,
    stats: Stats,
    running: AtomicBool,
    last: Mutex<Option<ScanLastDto>>,
    changed: broadcast::Sender<()>,
    settled: Notify,
}

impl ScannerService {
    pub fn new(
        files: Arc<ServerFileAccess>,
        store: Arc<ServerStore>,
        workers: usize,
        max_attempts: u32,
        backoff_ms: u64,
        fail_analysis: Vec<String>,
        scan_on_start: bool,
    ) -> Self {
        let (changed, _) = broadcast::channel(64);
        let processor = Processor::new(files.clone(), store.clone(), fail_analysis);
        Self {
            files,
            store,
            queue: JobQueue::new(),
            processor,
            workers: workers.max(1),
            max_attempts: max_attempts.max(1),
            backoff_ms,
            scan_on_start,
            stats: Stats::default(),
            running: AtomicBool::new(false),
            last: Mutex::new(None),
            changed,
            settled: Notify::new(),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changed.subscribe()
    }

    fn emit_changed(&self) {
        let _ = self.changed.send(());
    }

    pub async fn status(&self) -> laravel::Result<ScanStatusDto> {
        let counts = self.queue.counts().await?;
        let last = self.last.lock().await.clone();
        Ok(ScanStatusDto {
            running: self.running.load(Ordering::SeqCst),
            last,
            jobs: counts.into_dto(),
            workers: self.worker_stats(),
        })
    }

    fn worker_stats(&self) -> ScanWorkersDto {
        ScanWorkersDto {
            workers: self.workers as u64,
            succeeded: self.stats.succeeded.load(Ordering::SeqCst),
            failed_attempts: self.stats.failed_attempts.load(Ordering::SeqCst),
            skipped: self.stats.skipped.load(Ordering::SeqCst),
            in_flight: self.stats.in_flight.load(Ordering::SeqCst),
        }
    }

    pub async fn wait_until_settled(&self) -> laravel::Result<()> {
        loop {
            while self.running.load(Ordering::SeqCst) {
                let notified = self.settled.notified();
                if !self.running.load(Ordering::SeqCst) {
                    break;
                }
                notified.await;
            }
            if !self.queue.has_work().await? {
                break;
            }
            self.process_until_settled().await?;
            if !self.queue.has_work().await? {
                break;
            }
        }
        Ok(())
    }

    /// Starts a scan, or joins the one already running.
    pub async fn scan_all(&self) -> laravel::Result<ScanLastDto> {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            loop {
                let notified = self.settled.notified();
                if !self.running.load(Ordering::SeqCst) {
                    break;
                }
                notified.await;
            }
            return Ok(self.last.lock().await.clone().unwrap_or_else(empty_summary));
        }
        self.emit_changed();
        let outcome = self.run_scan().await;
        if let Ok(summary) = &outcome {
            *self.last.lock().await = Some(summary.clone());
        }
        self.running.store(false, Ordering::SeqCst);
        self.settled.notify_waiters();
        self.emit_changed();
        outcome
    }

    async fn run_scan(&self) -> laravel::Result<ScanLastDto> {
        let started_at_ms = clock::now_ms() as f64;
        let roots = self.files.discover_roots().await.map_err(|error| err(error.to_string()))?;
        let library_roots: Vec<_> = roots.iter().filter(|root| root.kind != RootKind::Lyrics).collect();
        let lyrics_roots: Vec<_> = roots.iter().filter(|root| root.kind == RootKind::Lyrics).collect();
        tracing::info!(
            "Scan started: {} library root(s), {} lyrics root(s)",
            library_roots.len(),
            lyrics_roots.len()
        );

        let existing_scopes = self.store.get_lyrics_scopes().await.map_err(|error| err(error.to_string()))?;
        for root in &lyrics_roots {
            if !existing_scopes
                .iter()
                .any(|scope| scope.root_id == root.id && scope.relative_path.is_empty())
            {
                self.store
                    .add_lyrics_scope(beatseam_core::library_store::LyricsScope {
                        root_id: root.id.clone(),
                        relative_path: String::new(),
                    })
                    .await
                    .map_err(|error| err(error.to_string()))?;
            }
        }
        let root_ids: HashSet<&str> = roots.iter().map(|root| root.id.as_str()).collect();
        for scope in &existing_scopes {
            if !root_ids.contains(scope.root_id.as_str()) {
                self.store
                    .remove_lyrics_scope(&scope.root_id, &scope.relative_path)
                    .await
                    .map_err(|error| err(error.to_string()))?;
            }
        }

        for root in &library_roots {
            scan_root(&*self.files, &*self.store, &root.id, None, None)
                .await
                .map_err(|error| err(error.to_string()))?;
            self.sync_audio_files(&root.id).await?;
        }
        let granted_root_ids: Vec<String> = roots.iter().map(|root| root.id.clone()).collect();
        prune_orphaned_root_data(&*self.store, &granted_root_ids)
            .await
            .map_err(|error| err(error.to_string()))?;
        self.sweep_orphans().await?;

        let all_tracks = self.store.list_all_tracks().await.map_err(|error| err(error.to_string()))?;
        let tracks: Vec<TrackRecord> = all_tracks.into_iter().filter(|track| !track.missing).collect();
        let pairs: Vec<(String, String)> = tracks
            .iter()
            .map(|track| (track.file_id.clone(), track_fingerprint(track)))
            .collect();
        let queued = self.queue.enqueue(&pairs).await?;
        tracing::info!("Discovered {} track(s), queued {queued} for processing", tracks.len());

        self.process_until_settled().await?;

        let scopes = self.store.get_lyrics_scopes().await.map_err(|error| err(error.to_string()))?;
        if !scopes.is_empty()
            && let Err(error) = self.match_lyrics(&scopes, &tracks).await
        {
            tracing::warn!("Lyrics matching failed: {error}");
        }

        let jobs = self.queue.counts().await?;
        let summary = ScanLastDto {
            started_at_ms,
            finished_at_ms: clock::now_ms() as f64,
            roots: library_roots.len() as u64,
            tracks: tracks.len() as u64,
            queued,
            jobs: jobs.into_dto(),
        };
        tracing::info!(
            "Scan finished: {} done, {} skipped",
            summary.jobs.done,
            summary.jobs.skipped
        );
        Ok(summary)
    }

    async fn sync_audio_files(&self, root_id: &str) -> laravel::Result<()> {
        let walked = walk_directory(&*self.files, root_id, None, None, None)
            .await
            .map_err(|error| err(error.to_string()))?;
        let known: HashMap<String, TrackRecord> = self
            .store
            .list_tracks(root_id)
            .await
            .map_err(|error| err(error.to_string()))?
            .into_iter()
            .map(|track| (track.relative_path.clone(), track))
            .collect();
        let mut seen = HashSet::new();
        for file in walked.files {
            if !is_audio_file_name(&file.name) {
                continue;
            }
            seen.insert(file.relative_path.clone());
            let existing = known.get(&file.relative_path);
            if let Some(existing) = existing
                && !existing.missing
                && existing.size_bytes == file.size_bytes
                && existing.last_modified_ms == file.last_modified_ms
            {
                continue;
            }
            self.store
                .upsert_track(TrackRecord {
                    file_id: file.id.clone(),
                    root_id: root_id.to_owned(),
                    relative_path: file.relative_path.clone(),
                    size_bytes: file.size_bytes,
                    last_modified_ms: file.last_modified_ms,
                    missing: false,
                })
                .await
                .map_err(|error| err(error.to_string()))?;
            if let Some(existing) = existing
                && existing.file_id != file.id
            {
                self.store
                    .delete_track(&existing.file_id)
                    .await
                    .map_err(|error| err(error.to_string()))?;
            }
        }
        for track in known.values() {
            if !track.missing && !seen.contains(&track.relative_path) {
                self.store
                    .delete_track(&track.file_id)
                    .await
                    .map_err(|error| err(error.to_string()))?;
            }
        }
        Ok(())
    }

    async fn sweep_orphans(&self) -> laravel::Result<()> {
        db::transaction(async |_tx| {
            db::query!("DELETE FROM track_metadata WHERE file_id NOT IN (SELECT file_id FROM tracks)")
                .delete()
                .await?;
            db::query!("DELETE FROM track_analysis WHERE file_id NOT IN (SELECT file_id FROM tracks)")
                .delete()
                .await?;
            db::query!("DELETE FROM cover_art WHERE file_id NOT IN (SELECT file_id FROM tracks)")
                .delete()
                .await?;
            db::query!("DELETE FROM lyrics_assignments WHERE file_id NOT IN (SELECT file_id FROM tracks)")
                .delete()
                .await?;
            db::query!("DELETE FROM embedded_lyrics WHERE file_id NOT IN (SELECT file_id FROM tracks)")
                .delete()
                .await?;
            db::query!(
                "DELETE FROM track_jobs WHERE state <> 'RUNNING' AND file_id NOT IN (SELECT file_id FROM tracks)"
            )
            .delete()
            .await?;
            Ok(())
        })
        .await
    }

    async fn match_lyrics(
        &self,
        scopes: &[beatseam_core::library_store::LyricsScope],
        tracks: &[TrackRecord],
    ) -> laravel::Result<()> {
        let loader = LyricsLoader::new(self.files.clone(), self.store.clone(), || clock::now_ms().max(0) as u64);
        let files = loader
            .scan_all_lyrics_scopes(scopes)
            .await
            .map_err(|error| err(error.to_string()))?;
        self.store
            .put_setting(&lyrics_file_index_setting_key(scopes), &encode_lyrics_file_index(&files))
            .await
            .map_err(|error| err(error.to_string()))?;
        let candidates: Vec<LyricsCandidate> = files
            .iter()
            .map(|entry| LyricsCandidate {
                file_id: entry.file.id.clone(),
                name: entry.file.name.clone(),
            })
            .collect();
        for track in tracks {
            if self
                .store
                .get_lyrics_assignment(&track.file_id)
                .await
                .map_err(|error| err(error.to_string()))?
                .is_some()
            {
                continue;
            }
            let name = track.relative_path.rsplit('/').next().unwrap_or(&track.relative_path);
            if let Some(found) = find_auto_lyrics_match(name, &candidates)
                && self
                    .store
                    .get_lyrics_assignment(&track.file_id)
                    .await
                    .map_err(|error| err(error.to_string()))?
                    .is_none()
            {
                self.store
                    .put_lyrics_assignment(&track.file_id, Some(found.file_id.clone()))
                    .await
                    .map_err(|error| err(error.to_string()))?;
            }
        }
        Ok(())
    }

    async fn process_until_settled(&self) -> laravel::Result<()> {
        let worker_id = "rust-worker-1";
        loop {
            while let Some(job) = self.queue.claim(worker_id).await? {
                self.process_job(worker_id, job).await?;
            }
            if !self.queue.has_work().await? {
                break;
            }
            let wait_ms = self.queue.wait_ms_until_next().await?.unwrap_or(10.0);
            let sleep_ms = (wait_ms.max(1.0) as u64).min(1000);
            tokio::time::sleep(std::time::Duration::from_millis(sleep_ms)).await;
        }
        Ok(())
    }

    async fn process_job(&self, worker_id: &str, job: ClaimedJob) -> laravel::Result<()> {
        self.stats.in_flight.fetch_add(1, Ordering::SeqCst);
        let outcome = self.run_job(worker_id, &job).await;
        self.stats.in_flight.fetch_sub(1, Ordering::SeqCst);
        match outcome? {
            JobOutcome::Done { succeeded } => {
                if succeeded {
                    self.stats.succeeded.fetch_add(1, Ordering::SeqCst);
                }
            }
            JobOutcome::Failed { stage, message } => {
                self.stats.failed_attempts.fetch_add(1, Ordering::SeqCst);
                let will_retry = self
                    .queue
                    .fail(&job, worker_id, &stage, &message, self.max_attempts, self.backoff_ms)
                    .await?;
                if !will_retry {
                    self.stats.skipped.fetch_add(1, Ordering::SeqCst);
                }
            }
        }
        Ok(())
    }

    async fn run_job(&self, worker_id: &str, job: &ClaimedJob) -> laravel::Result<JobOutcome> {
        if job.attempts as u64 > u64::from(self.max_attempts) {
            return Ok(JobOutcome::Failed {
                stage: "worker".to_owned(),
                message: "Worker lease expired repeatedly (a worker likely crashed while processing this track)".to_owned(),
            });
        }
        let file_id = job.file_id.clone();
        #[derive(db::FromRow)]
        struct TrackJobTrackRow {
            file_id: String,
            root_id: String,
            relative_path: String,
            size_bytes: i64,
            last_modified_ms: f64,
            missing: bool,
        }
        let row = db::query!(
            "SELECT file_id, root_id, relative_path, size_bytes, last_modified_ms, missing
             FROM tracks WHERE file_id = {file_id}"
        )
        .select_one_as::<TrackJobTrackRow>()
        .await?;
        let Some(row) = row.filter(|row| !row.missing) else {
            self.queue.complete(&job.file_id, worker_id).await?;
            return Ok(JobOutcome::Done { succeeded: false });
        };
        let track = TrackRecord {
            file_id: row.file_id,
            root_id: row.root_id,
            relative_path: row.relative_path,
            size_bytes: row.size_bytes.max(0) as u64,
            last_modified_ms: row.last_modified_ms,
            missing: false,
        };
        if !job.metadata_done {
            if let Err(message) = self.processor.read_metadata(&track).await {
                return Ok(JobOutcome::Failed { stage: "metadata".to_owned(), message });
            }
            self.queue.mark_stage_done(&job.file_id, worker_id, "metadata").await?;
        }
        if !job.analysis_done {
            if let Err(message) = self.processor.analyze(&track).await {
                return Ok(JobOutcome::Failed { stage: "analysis".to_owned(), message });
            }
            self.queue.mark_stage_done(&job.file_id, worker_id, "analysis").await?;
        }
        self.queue.complete(&job.file_id, worker_id).await?;
        Ok(JobOutcome::Done { succeeded: true })
    }

    async fn relative_paths(&self, file_ids: &[String]) -> laravel::Result<HashMap<String, String>> {
        if file_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let file_ids = file_ids.to_vec();
        #[derive(db::FromRow)]
        struct Row {
            file_id: String,
            relative_path: String,
        }
        let rows = db::query!("SELECT file_id, relative_path FROM tracks WHERE file_id IN ({...file_ids})")
            .select_as::<Row>()
            .await?;
        Ok(rows.into_iter().map(|row| (row.file_id, row.relative_path)).collect())
    }

    pub async fn list_jobs(
        &self,
        state: &str,
        limit: u32,
        cursor: Option<String>,
    ) -> laravel::Result<(Vec<ScanJobDto>, Option<String>)> {
        let jobs = self.queue.list(state, limit + 1, cursor).await?;
        let has_more = jobs.len() > limit as usize;
        let page: Vec<_> = jobs.into_iter().take(limit as usize).collect();
        let next_cursor = if has_more { page.last().map(|job| job.file_id.clone()) } else { None };
        let paths = self.relative_paths(&page.iter().map(|job| job.file_id.clone()).collect::<Vec<_>>()).await?;
        let items = page
            .into_iter()
            .map(|job| ScanJobDto {
                track_id: beatseam_api::encode_track_key(&job.file_id),
                relative_path: paths.get(&job.file_id).cloned(),
                state: match job.state.as_str() {
                    "PENDING" => beatseam_api::JobStateDto::Pending,
                    "RUNNING" => beatseam_api::JobStateDto::Running,
                    "DONE" => beatseam_api::JobStateDto::Done,
                    _ => beatseam_api::JobStateDto::Skipped,
                },
                attempts: job.attempts,
                last_error: job.last_error,
                last_error_stage: job.last_error_stage,
                skipped_at_ms: job.skipped_at_ms,
                updated_at_ms: job.updated_at_ms,
            })
            .collect();
        Ok((items, next_cursor))
    }

    pub async fn list_failures(&self, limit: u32, file_id: Option<String>) -> laravel::Result<Vec<ScanFailureDto>> {
        let failures = self.queue.list_failures(limit, file_id).await?;
        let paths = self.relative_paths(&failures.iter().map(|failure| failure.file_id.clone()).collect::<Vec<_>>()).await?;
        Ok(failures
            .into_iter()
            .map(|failure| ScanFailureDto {
                id: failure.id,
                track_id: beatseam_api::encode_track_key(&failure.file_id),
                relative_path: paths.get(&failure.file_id).cloned(),
                stage: failure.stage,
                attempt: failure.attempt,
                error: failure.error,
                will_retry: failure.will_retry,
                worker_id: failure.worker_id,
                at_ms: failure.at_ms,
            })
            .collect())
    }

    pub async fn retry_skipped(&self, file_id: Option<String>) -> laravel::Result<u64> {
        let requeued = self.queue.retry_skipped(file_id).await?;
        if requeued > 0 {
            self.emit_changed();
            self.process_until_settled().await?;
            self.emit_changed();
        }
        Ok(requeued)
    }
}

fn empty_summary() -> ScanLastDto {
    ScanLastDto {
        started_at_ms: 0.0,
        finished_at_ms: 0.0,
        roots: 0,
        tracks: 0,
        queued: 0,
        jobs: JobCountsDto {
            pending: 0,
            retrying: 0,
            running: 0,
            done: 0,
            skipped: 0,
        },
    }
}

#[allow(dead_code)]
fn _counts(_: JobCounts) {}
