// The schema is the one `apps/server`'s Prisma migrations build. A database that server ran already has it, and
// this changes nothing; a new one gets it here. Either way Prisma's history stays true, so rolling back to the
// TypeScript image keeps working.
pub async fn migrate(tx: &mut laravel::db::Transaction<'_>) -> laravel::Result<()> {
    crate::prisma::apply(tx).await
}
