use laravel::db;
use laravel::time::Timestamp;

use crate::auth::principal::ms;

pub const LEASE_MS: i64 = 15 * 60_000;
pub const MAX_ERROR_LENGTH: usize = 2000;

#[derive(Clone, Debug)]
pub struct ClaimedJob {
    pub file_id: String,
    pub fingerprint: String,
    pub attempts: i32,
    pub metadata_done: bool,
    pub analysis_done: bool,
}

#[derive(db::FromRow)]
struct ClaimedRow {
    file_id: String,
    fingerprint: String,
    attempts: i32,
    metadata_done: bool,
    analysis_done: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct JobCounts {
    pub pending: u64,
    pub retrying: u64,
    pub running: u64,
    pub done: u64,
    pub skipped: u64,
}

impl JobCounts {
    pub fn into_dto(self) -> beatseam_api::JobCountsDto {
        beatseam_api::JobCountsDto {
            pending: self.pending,
            retrying: self.retrying,
            running: self.running,
            done: self.done,
            skipped: self.skipped,
        }
    }
}

pub struct JobSummaryRow {
    pub file_id: String,
    pub state: String,
    pub attempts: u64,
    pub last_error: Option<String>,
    pub last_error_stage: Option<String>,
    pub skipped_at_ms: Option<f64>,
    pub updated_at_ms: f64,
}

pub struct FailureRow {
    pub id: u64,
    pub file_id: String,
    pub stage: String,
    pub attempt: u64,
    pub error: String,
    pub will_retry: bool,
    pub worker_id: String,
    pub at_ms: f64,
}

pub struct JobQueue;

impl JobQueue {
    pub fn new() -> Self {
        Self
    }

    pub async fn enqueue(&self, tracks: &[(String, String)]) -> laravel::Result<u64> {
        let mut queued = 0u64;
        for (file_id, fingerprint) in tracks {
            let file_id = file_id.clone();
            let fingerprint = fingerprint.clone();
            let result = db::query!(
                "INSERT INTO track_jobs (file_id, fingerprint, updated_at)
                 VALUES ({file_id}, {fingerprint}, now())
                 ON CONFLICT (file_id) DO UPDATE SET
                   fingerprint = EXCLUDED.fingerprint, state = 'PENDING', attempts = 0, run_after = now(),
                   locked_by = NULL, lock_expires_at = NULL, metadata_done = false, analysis_done = false,
                   last_error = NULL, last_error_stage = NULL, skipped_at = NULL, finished_at = NULL, updated_at = now()
                 WHERE track_jobs.fingerprint <> EXCLUDED.fingerprint AND track_jobs.state <> 'RUNNING'"
            )
            .insert()
            .await?;
            if result.rows_affected() > 0 {
                queued += 1;
            }
        }
        Ok(queued)
    }

    pub async fn claim(&self, worker_id: &str) -> laravel::Result<Option<ClaimedJob>> {
        let worker_id = worker_id.to_owned();
        let row = db::query!(
            "WITH next AS (
               SELECT file_id FROM track_jobs
               WHERE (state = 'PENDING' AND run_after <= now()) OR (state = 'RUNNING' AND lock_expires_at < now())
               ORDER BY run_after, created_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED
             )
             UPDATE track_jobs j SET
               state = 'RUNNING', attempts = j.attempts + 1, locked_by = {worker_id},
               lock_expires_at = now() + interval '15 minutes', updated_at = now()
             FROM next WHERE j.file_id = next.file_id
             RETURNING j.file_id, j.fingerprint, j.attempts, j.metadata_done, j.analysis_done"
        )
        .update_returning_as::<ClaimedRow>()
        .await?;
        Ok(row.map(|row| ClaimedJob {
            file_id: row.file_id,
            fingerprint: row.fingerprint,
            attempts: row.attempts,
            metadata_done: row.metadata_done,
            analysis_done: row.analysis_done,
        }))
    }

    pub async fn mark_stage_done(&self, file_id: &str, worker_id: &str, stage: &str) -> laravel::Result<()> {
        let file_id = file_id.to_owned();
        let worker_id = worker_id.to_owned();
        if stage == "metadata" {
            db::query!(
                "UPDATE track_jobs SET metadata_done = true, updated_at = now()
                 WHERE file_id = {file_id} AND locked_by = {worker_id} AND state = 'RUNNING'"
            )
            .update()
            .await?;
        } else {
            db::query!(
                "UPDATE track_jobs SET analysis_done = true, updated_at = now()
                 WHERE file_id = {file_id} AND locked_by = {worker_id} AND state = 'RUNNING'"
            )
            .update()
            .await?;
        }
        Ok(())
    }

    pub async fn complete(&self, file_id: &str, worker_id: &str) -> laravel::Result<()> {
        let file_id = file_id.to_owned();
        let worker_id = worker_id.to_owned();
        db::query!(
            "UPDATE track_jobs SET state = 'DONE', locked_by = NULL, lock_expires_at = NULL, last_error = NULL,
               last_error_stage = NULL, finished_at = now(), updated_at = now()
             WHERE file_id = {file_id} AND locked_by = {worker_id} AND state = 'RUNNING'"
        )
        .update()
        .await?;
        Ok(())
    }

    pub async fn fail(
        &self,
        job: &ClaimedJob,
        worker_id: &str,
        stage: &str,
        error: &str,
        max_attempts: u32,
        backoff_base_ms: u64,
    ) -> laravel::Result<bool> {
        let message: String = error.chars().take(MAX_ERROR_LENGTH).collect();
        let will_retry = (job.attempts as u64) < u64::from(max_attempts);
        let file_id = job.file_id.clone();
        let stage = stage.to_owned();
        let attempt = job.attempts;
        let worker_id = worker_id.to_owned();
        db::query!(
            "INSERT INTO track_job_failures (file_id, stage, attempt, error, will_retry, worker_id)
             VALUES ({file_id}, {stage}, {attempt}, {message}, {will_retry}, {worker_id})"
        )
        .insert()
        .await?;
        let worker_id = worker_id.clone();
        if will_retry {
            let exponent = (job.attempts - 1).max(0) as u32;
            let backoff_ms = backoff_base_ms.saturating_mul(4u64.saturating_pow(exponent)) as i64;
            db::query!(
                "UPDATE track_jobs SET state = 'PENDING', locked_by = NULL, lock_expires_at = NULL,
                   last_error = {message}, last_error_stage = {stage},
                   run_after = now() + ({backoff_ms}::bigint * interval '1 millisecond'), updated_at = now()
                 WHERE file_id = {file_id} AND locked_by = {worker_id} AND state = 'RUNNING'"
            )
            .update()
            .await?;
        } else {
            db::query!(
                "UPDATE track_jobs SET state = 'SKIPPED', locked_by = NULL, lock_expires_at = NULL,
                   last_error = {message}, last_error_stage = {stage}, skipped_at = now(), updated_at = now()
                 WHERE file_id = {file_id} AND locked_by = {worker_id} AND state = 'RUNNING'"
            )
            .update()
            .await?;
        }
        Ok(will_retry)
    }

    pub async fn has_work(&self) -> laravel::Result<bool> {
        let count: i64 = db::query!("SELECT COUNT(*) AS count FROM track_jobs WHERE state IN ('PENDING', 'RUNNING')")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        Ok(count > 0)
    }

    pub async fn wait_ms_until_next(&self) -> laravel::Result<Option<f64>> {
        let row = db::query!(
            "SELECT GREATEST(EXTRACT(EPOCH FROM (MIN(CASE WHEN state = 'PENDING' THEN run_after ELSE lock_expires_at END) - now())) * 1000, 0)::double precision AS wait_ms
             FROM track_jobs WHERE state IN ('PENDING', 'RUNNING')"
        )
        .select_one_as::<WaitRow>()
        .await?;
        Ok(row.and_then(|row| row.wait_ms))
    }

    pub async fn is_settled(&self) -> laravel::Result<bool> {
        let count: i64 = db::query!(
            "SELECT COUNT(*) AS count FROM track_jobs
             WHERE (state = 'PENDING' AND run_after <= now()) OR state = 'RUNNING'"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        Ok(count == 0)
    }

    pub async fn counts(&self) -> laravel::Result<JobCounts> {
        #[derive(db::FromRow)]
        struct Row {
            pending: i64,
            retrying: i64,
            running: i64,
            done: i64,
            skipped: i64,
        }
        let row = db::query!(
            "SELECT COUNT(*) FILTER (WHERE state = 'PENDING') AS pending,
                    COUNT(*) FILTER (WHERE state = 'PENDING' AND attempts > 0) AS retrying,
                    COUNT(*) FILTER (WHERE state = 'RUNNING') AS running,
                    COUNT(*) FILTER (WHERE state = 'DONE') AS done,
                    COUNT(*) FILTER (WHERE state = 'SKIPPED') AS skipped
             FROM track_jobs"
        )
        .select_one_as::<Row>()
        .await?;
        Ok(match row {
            Some(row) => JobCounts {
                pending: row.pending.max(0) as u64,
                retrying: row.retrying.max(0) as u64,
                running: row.running.max(0) as u64,
                done: row.done.max(0) as u64,
                skipped: row.skipped.max(0) as u64,
            },
            None => JobCounts::default(),
        })
    }

    pub async fn list(&self, state: &str, limit: u32, cursor: Option<String>) -> laravel::Result<Vec<JobSummaryRow>> {
        let state = state.to_owned();
        let cursor = cursor.filter(|value| !value.is_empty());
        let limit = i64::from(limit);
        #[derive(db::FromRow)]
        struct Row {
            file_id: String,
            state: String,
            attempts: i32,
            last_error: Option<String>,
            last_error_stage: Option<String>,
            skipped_at: Option<Timestamp>,
            updated_at: Timestamp,
        }
        let rows = db::query!(
            "SELECT file_id, state::text AS state, attempts, last_error, last_error_stage, skipped_at, updated_at
             FROM track_jobs
             WHERE state = {state}::\"JobState\" AND ({cursor}::text IS NULL OR file_id > {cursor})
             ORDER BY file_id ASC LIMIT {limit}"
        )
        .select_as::<Row>()
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| JobSummaryRow {
                file_id: row.file_id,
                state: row.state,
                attempts: row.attempts.max(0) as u64,
                last_error: row.last_error,
                last_error_stage: row.last_error_stage,
                skipped_at_ms: row.skipped_at.map(|at| ms(at) as f64),
                updated_at_ms: ms(row.updated_at) as f64,
            })
            .collect())
    }

    pub async fn list_failures(&self, limit: u32, file_id: Option<String>) -> laravel::Result<Vec<FailureRow>> {
        let file_id = file_id.filter(|value| !value.is_empty());
        let limit = i64::from(limit);
        #[derive(db::FromRow)]
        struct Row {
            id: i64,
            file_id: String,
            stage: String,
            attempt: i32,
            error: String,
            will_retry: bool,
            worker_id: String,
            at: Timestamp,
        }
        let rows = db::query!(
            "SELECT id::bigint AS id, file_id, stage, attempt, error, will_retry, worker_id, at
             FROM track_job_failures
             WHERE ({file_id}::text IS NULL OR file_id = {file_id})
             ORDER BY id DESC LIMIT {limit}"
        )
        .select_as::<Row>()
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| FailureRow {
                id: row.id.max(0) as u64,
                file_id: row.file_id,
                stage: row.stage,
                attempt: row.attempt.max(0) as u64,
                error: row.error,
                will_retry: row.will_retry,
                worker_id: row.worker_id,
                at_ms: ms(row.at) as f64,
            })
            .collect())
    }

    pub async fn retry_skipped(&self, file_id: Option<String>) -> laravel::Result<u64> {
        let file_id = file_id.filter(|value| !value.is_empty());
        let affected = db::query!(
            "UPDATE track_jobs SET state = 'PENDING', attempts = 0, run_after = now(), skipped_at = NULL,
               last_error = NULL, last_error_stage = NULL, metadata_done = false, analysis_done = false,
               updated_at = now()
             WHERE state = 'SKIPPED' AND ({file_id}::text IS NULL OR file_id = {file_id})"
        )
        .update()
        .await?;
        Ok(affected)
    }

    pub async fn prune_failures(&self, retain_ms: i64) -> laravel::Result<u64> {
        let affected = db::query!(
            "DELETE FROM track_job_failures WHERE at < now() - ({retain_ms}::bigint * interval '1 millisecond')"
        )
        .delete()
        .await?;
        Ok(affected)
    }
}

impl Default for JobQueue {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(db::FromRow)]
struct WaitRow {
    wait_ms: Option<f64>,
}
