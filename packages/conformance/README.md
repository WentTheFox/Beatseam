# `@beatseam/conformance`

Target-agnostic server API suites. Every suite takes a `ConformanceBackend` and talks to the server
at its `url` over real HTTP; the same suite factories run against the TS server (`apps/server/test/conformance/*.test.ts`)
and, once it exists, `beatseam-server`.

## The backend contract

`ConformanceBackend` (`src/backend.ts`) has:

* `db`: a raw-SQL helper on the shared Postgres schema, for resets, seeding and assertions the wire API
  can't express (expired sessions, disabled users, change-log writes). Both servers share the schema, so
  no ORM is involved.
* `clock`: the TOTP clock. Suites generate codes from it and advance it (`await clock.advance()`), and the
  backend keeps every running server in sync.
* `start(options)`: runs one server against `options.libraryRoot` with environment overrides, returning
  a `ConformanceServer` with the test hooks the suites need:
  * `scan()` / `waitForScan()` — run or join/wait for the scan stack.
  * `compactSync()` / `purgeExpired()` — run the sync-history compaction and auth housekeeping jobs.
  * `generatedSetupToken()` — the first-run setup token when none was configured.
  * `StartOptions.failAnalysis` — deterministic analysis-failure test hook (its error message is
    `analysis failed (test hook)`).
* `close()`: tears down every server and the DB pool.

The TS implementation is `apps/server/test/conformance/tsBackend.ts` (an in-process Nest app with an
injectable clock, a Prisma analyzer override for `failAnalysis`, and `db.reset()` truncating every table
plus the change sequence). A future Rust adapter should spawn `beatseam-server` with its `test-hooks`
feature and forward the same controls.
