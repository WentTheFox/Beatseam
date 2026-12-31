import pg from 'pg';
import type { PoolClient, QueryResultRow } from 'pg';

/** Small raw-SQL helper on the shared Postgres test schema; both servers use the same tables. */
export class ConformanceDb {
  constructor(readonly pool: pg.Pool) {}

  async query<T extends QueryResultRow = QueryResultRow>(sql: string, params: unknown[] = []): Promise<T[]> {
    const result = await this.pool.query<T>(sql, params);
    return result.rows;
  }

  async one<T extends QueryResultRow = QueryResultRow>(sql: string, params: unknown[] = []): Promise<T> {
    const rows = await this.query<T>(sql, params);
    const row = rows[0];
    if (!row) throw new Error(`Expected a row for query: ${sql}`);
    return row;
  }

  async value<T = unknown>(sql: string, params: unknown[] = []): Promise<T> {
    const row = await this.one<QueryResultRow>(sql, params);
    return Object.values(row)[0] as T;
  }

  async count(table: string): Promise<number> {
    return Number(await this.value(`SELECT count(*)::int AS n FROM "${table}"`));
  }

  async transaction<T>(fn: (client: PoolClient) => Promise<T>): Promise<T> {
    const client = await this.pool.connect();
    try {
      await client.query('BEGIN');
      const result = await fn(client);
      await client.query('COMMIT');
      return result;
    } catch (error) {
      await client.query('ROLLBACK').catch(() => undefined);
      throw error;
    } finally {
      client.release();
    }
  }

  async reset(): Promise<void> {
    await this.pool.query(
      `TRUNCATE TABLE
        tracks, playlists, track_metadata, track_analysis, cover_art, embedded_lyrics, lyrics_reports,
        lyrics_scopes, lyrics_assignments, track_jobs, track_job_failures, kv, changes, applied_mutations,
        users, auth_challenges, device_grants, lastfm_connections, credentials, recovery_codes, sessions,
        device_tokens, invites, user_playlists, playback_states, user_settings
      RESTART IDENTITY CASCADE`,
    );
    await this.pool.query('ALTER SEQUENCE change_rev_seq RESTART WITH 1');
  }
}
