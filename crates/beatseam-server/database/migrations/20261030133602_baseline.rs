// The shared Beatseam schema is created by the existing Prisma migrations (apps/server/prisma/migrations),
// and this no-op handover migration only records that this app now owns its migrations. The Prisma
// `_prisma_migrations` table is left untouched so rolling back to the TS image keeps working.
pub async fn migrate(_tx: &mut laravel::db::Transaction<'_>) -> laravel::Result<()> {
    Ok(())
}
