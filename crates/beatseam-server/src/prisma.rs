//! Creates the schema from the Prisma migrations of `apps/server`, recorded the way Prisma records them, so the
//! same database can go to and fro between the two servers.

use laravel::db::Transaction;
use sha2::{Digest, Sha256};

macro_rules! migration {
    ($name:literal) => {
        ($name, include_str!(concat!("../../../apps/server/prisma/migrations/", $name, "/migration.sql")))
    };
}

/// Every Prisma migration, oldest first.
const MIGRATIONS: &[(&str, &str)] = &[
    migration!("20261030133602_init"),
    migration!("20261030152026_auth"),
    migration!("20261030152110_scan_jobs"),
    migration!("20261030154201_invites_for_users"),
    migration!("20261030154347_session_authenticated_at"),
    migration!("20261030162456_sync_changes"),
    migration!("20261030163524_user_data"),
    migration!("20261030195125_lastfm"),
    migration!("20261031150000_embedded_lyrics"),
    migration!("20261031160000_lyrics_reports"),
];

/// The table `prisma migrate` keeps its history in, as Prisma creates it.
const HISTORY: &str = r#"CREATE TABLE IF NOT EXISTS "_prisma_migrations" (
    "id" VARCHAR(36) PRIMARY KEY NOT NULL,
    "checksum" VARCHAR(64) NOT NULL,
    "finished_at" TIMESTAMPTZ,
    "migration_name" VARCHAR(255) NOT NULL,
    "logs" TEXT,
    "rolled_back_at" TIMESTAMPTZ,
    "started_at" TIMESTAMPTZ NOT NULL DEFAULT now(),
    "applied_steps_count" INTEGER NOT NULL DEFAULT 0
)"#;

/// Runs the migrations this database hasn't had. One that Prisma started and never finished is an error, as it is
/// for Prisma: the schema is in an unknown state.
pub async fn apply(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(HISTORY).unprepared().await?;
    for &(name, sql) in MIGRATIONS {
        let unfinished = tx
            .query(r#"SELECT count(*) FROM "_prisma_migrations" WHERE migration_name = $1 AND finished_at IS NULL AND rolled_back_at IS NULL"#)
            .bind(name)
            .scalar::<i64>()
            .await?;
        if unfinished.unwrap_or(0) > 0 {
            return Err(std::io::Error::other(format!("the database migration {name} failed before; see Prisma's `migrate resolve`")).into());
        }
        let applied = tx
            .query(r#"SELECT count(*) FROM "_prisma_migrations" WHERE migration_name = $1 AND finished_at IS NOT NULL AND rolled_back_at IS NULL"#)
            .bind(name)
            .scalar::<i64>()
            .await?;
        if applied.unwrap_or(0) > 0 {
            continue;
        }
        tx.query(sql).unprepared().await?;
        tx.query(r#"INSERT INTO "_prisma_migrations" (id, checksum, migration_name, finished_at, applied_steps_count) VALUES ($1, $2, $3, now(), 1)"#)
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(checksum(sql))
            .bind(name)
            .statement()
            .await?;
    }
    Ok(())
}

/// Prisma's checksum of a migration file. A Windows checkout has `\r\n` line endings, which the repository does not.
fn checksum(sql: &str) -> String {
    Sha256::digest(sql.replace("\r\n", "\n").as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_prisma_migration_is_listed() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/server/prisma/migrations");
        let mut found: Vec<String> = std::fs::read_dir(folder)
            .expect("the Prisma migrations")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        let listed: Vec<&str> = super::MIGRATIONS.iter().map(|(name, _)| *name).collect();
        assert_eq!(listed, found);
    }
}
