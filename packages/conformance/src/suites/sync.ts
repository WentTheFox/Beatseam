import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { encodeTrackKey, type Page, type SyncChangesResponseDto, type SyncSnapshotResponseDto, type TrackDto } from '@beatseam/api';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { ConformanceBackend, ConformanceServer } from '../backend.js';
import { setUpAdmin, TestClient } from '../client.js';
import { LocalReplica, sorted } from '../replica.js';

export function defineSyncConformance(backend: ConformanceBackend): void {
  let server: ConformanceServer;
  let url: string;
  let base: string;
  let admin: TestClient;
  const clock = backend.clock;

  async function serverTracks(): Promise<Map<string, TrackDto>> {
    const all = new Map<string, TrackDto>();
    let cursor: string | null = null;
    do {
      const page: Page<TrackDto> = await admin.json(`/api/v1/tracks?limit=100${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`);
      for (const track of page.items) all.set(track.id, track);
      cursor = page.nextCursor;
    } while (cursor);
    return all;
  }

  beforeAll(async () => {
    base = await mkdtemp(path.join(tmpdir(), 'beatseam-sync-'));
    await mkdir(path.join(base, 'Music', 'Album'), { recursive: true });
    for (const [file, hz] of [['Album/a.mp3', 220], ['Album/b.mp3', 330], ['c.mp3', 440], ['d.mp3', 550]] as const) {
      execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', `sine=frequency=${hz}:duration=1`, '-metadata', `title=${file}`, path.join(base, 'Music', file)]);
    }
    await writeFile(path.join(base, 'Music', 'List.m3u8'), '#EXTM3U\nAlbum/b.mp3\nAlbum/a.mp3\n');
    server = await backend.start({ libraryRoot: base, env: { BEATSEAM_SCAN_BACKOFF_MS: '0' } });
    url = server.url;
  }, 60_000);

  beforeEach(async () => {
    await backend.db.reset();
    admin = (await setUpAdmin(url, clock)).client;
  });

  afterAll(async () => {
    await server.close();
    await backend.close();
    await rm(base, { recursive: true, force: true });
  });

  describe('sync feed', () => {
    it('needs a sign-in, and works for a native app token too', async () => {
      expect((await new TestClient(url).fetch('/api/v1/sync/changes?since=0')).status).toBe(401);
      expect((await admin.fetch('/api/v1/sync/changes?since=0')).status).toBe(200);
      expect((await admin.fetch('/api/v1/sync/changes?since=abc')).status).toBe(400);
      expect((await admin.fetch('/api/v1/sync/changes')).status).toBe(400);
    });

    it('starts from a snapshot that matches the server, then follows deltas', async () => {
      await server.scan();
      const replica = new LocalReplica();
      await replica.checkIn(admin);

      expect(replica.tracks.size).toBe(4);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
      expect([...replica.playlists.values()].map((p) => [p.name, p.trackIds.length])).toEqual([['List', 2]]);
      expect(replica.roots.map((r) => r.id)).toContain('Music');

      // Nothing happened since: the next check-in is a single cheap request that changes nothing.
      const before = replica.requests;
      const cursorBefore = replica.cursor;
      await replica.checkIn(admin);
      expect(replica.requests - before).toBe(1);
      expect(replica.cursor).toBe(cursorBefore);
    });

    it('pages a snapshot without repeating or dropping anything, whatever the page size', async () => {
      await server.scan();
      for (const limit of [1, 2, 3, 4, 5, 500]) {
        const replica = new LocalReplica();
        const seen: string[] = [];
        let after: string | undefined;
        do {
          const page = await admin.json<SyncSnapshotResponseDto>(`/api/v1/sync/snapshot?limit=${limit}${after ? `&after=${encodeURIComponent(after)}` : ''}`);
          seen.push(...page.entities.map((e) => `${e.entity}:${e.id}`));
          replica.apply(page.entities);
          after = page.next ?? undefined;
        } while (after);
        expect(seen.length, `limit ${limit}`).toBe(5); // 4 tracks + 1 playlist
        expect(new Set(seen).size, `limit ${limit}`).toBe(5);
        expect(replica.tracks.size).toBe(4);
        expect(replica.playlists.size).toBe(1);
      }
    });

    it('sends each changed entity once, as its latest state, and a tombstone for what was removed', async () => {
      await server.scan();
      const replica = new LocalReplica();
      await replica.checkIn(admin);

      const key = encodeTrackKey('Music:c.mp3');
      // Several changes to one track (and one track's removal) between check-ins.
      await backend.db.query("UPDATE track_metadata SET title = 'First edit' WHERE file_id = 'Music:c.mp3'");
      await backend.db.query("UPDATE track_metadata SET title = 'Second edit' WHERE file_id = 'Music:c.mp3'");
      await backend.db.query("INSERT INTO lyrics_assignments (file_id, lrc_file_id) VALUES ('Music:c.mp3', 'Lyrics:c.lrc')");
      await backend.db.query("DELETE FROM tracks WHERE file_id = 'Music:d.mp3'");

      const page = await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${replica.cursor}`);
      expect(page.hasMore).toBe(false);
      expect(page.changes).toHaveLength(2);
      const changed = page.changes.find((c) => c.entity === 'track' && c.id === key);
      expect(changed).toMatchObject({ track: { title: 'Second edit', hasLyrics: true } });
      expect(page.changes.find((c) => c.entity === 'track' && c.id === encodeTrackKey('Music:d.mp3'))).toEqual({ entity: 'track', id: encodeTrackKey('Music:d.mp3'), track: null });

      await replica.checkIn(admin);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
      expect(replica.tracks.has(encodeTrackKey('Music:d.mp3'))).toBe(false);
    });

    it('reports how many tracks and shared playlists exist, so a client can notice rows it lost', async () => {
      await server.scan();
      const page = await admin.json<SyncChangesResponseDto>('/api/v1/sync/changes?since=0');
      expect(page.totals).toEqual({ tracks: 4, playlists: 1 });
      await backend.db.query("DELETE FROM tracks WHERE file_id = 'Music:d.mp3'");
      expect((await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${page.cursor}`)).totals).toEqual({ tracks: 3, playlists: 1 });
    });

    it('does not re-send a track when a write changed nothing', async () => {
      await server.scan();
      const { cursor } = await admin.json<SyncChangesResponseDto>('/api/v1/sync/changes?since=0');
      await backend.db.query("UPDATE track_metadata SET title = 'Same' WHERE file_id = 'Music:c.mp3'");
      const afterEdit = (await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${cursor}`)).cursor;
      await backend.db.query("UPDATE track_metadata SET title = 'Same' WHERE file_id = 'Music:c.mp3'");
      expect((await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${afterEdit}`)).changes).toEqual([]);
    });

    it('pages deltas in order with hasMore, and the pages add up to the whole change set', async () => {
      await server.scan();
      const replica = new LocalReplica();
      await replica.checkIn(admin);
      for (const file of ['Album/a.mp3', 'Album/b.mp3', 'c.mp3', 'd.mp3']) {
        await backend.db.query('UPDATE track_metadata SET album = $1 WHERE file_id = $2', [`edited ${file}`, `Music:${file}`]);
      }
      const first = await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${replica.cursor}&limit=3`);
      expect(first.hasMore).toBe(true);
      expect(first.changes).toHaveLength(3);
      const second = await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${first.cursor}&limit=3`);
      expect(second.hasMore).toBe(false);
      expect(second.changes).toHaveLength(1);

      await replica.checkIn(admin, 2);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
    });

    it('demands a resync for a cursor from before the trimmed history, or from a different database', async () => {
      await server.scan();
      const { cursor } = await admin.json<SyncChangesResponseDto>('/api/v1/sync/changes?since=0');
      const stale = await admin.fetch('/api/v1/sync/changes?since=0');
      expect(stale.status).toBe(200); // history still covers it

      await backend.db.query("UPDATE changes SET at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '100 days'");
      await backend.db.query("UPDATE track_metadata SET title = 'recent' WHERE file_id = 'Music:c.mp3'");
      expect(await server.compactSync()).toBeGreaterThan(0);

      const gone = await admin.fetch('/api/v1/sync/changes?since=0');
      expect(gone.status).toBe(410);
      expect(await gone.json()).toMatchObject({ code: 'resync_required' });
      expect((await admin.fetch(`/api/v1/sync/changes?since=${BigInt(cursor) + 1000n}`)).status).toBe(410); // from the future
      // A cursor at or past the floor is still fine, and the recent change survived.
      expect((await admin.json<SyncChangesResponseDto>(`/api/v1/sync/changes?since=${cursor}`)).changes.length).toBe(1);

      // A client that hits the 410 recovers on its own, with a snapshot.
      const replica = new LocalReplica();
      replica.cursor = '0';
      await replica.checkIn(admin);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
    });

    it('converges to the server after any mix of adds, edits and removals, however it is chunked', async () => {
      await server.scan();
      const replica = new LocalReplica();
      await replica.checkIn(admin, 2);

      let seed = 12345;
      const random = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
      const ids = Array.from({ length: 12 }, (_, i) => `Music:gen/${String(i).padStart(2, '0')}.mp3`);
      for (let round = 0; round < 15; round++) {
        for (let op = 0; op < 1 + Math.floor(random() * 6); op++) {
          const fileId = ids[Math.floor(random() * ids.length)]!;
          const roll = random();
          if (roll < 0.45) {
            await backend.db.query(
              `INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms)
               VALUES ($1, 'Music', $2, 1, $3)
               ON CONFLICT (file_id) DO UPDATE SET last_modified_ms = EXCLUDED.last_modified_ms`,
              [fileId, fileId.slice(6), round],
            );
          } else if (roll < 0.75) {
            await backend.db.query(
              `INSERT INTO track_metadata (file_id, title, artists, size_bytes, last_modified_ms, parser_version)
               VALUES ($1, $2, ARRAY[]::text[], 1, 1, 1)
               ON CONFLICT (file_id) DO UPDATE SET title = EXCLUDED.title`,
              [fileId, `t${round}-${op}`],
            );
          } else {
            await backend.db.query('DELETE FROM tracks WHERE file_id = $1', [fileId]);
          }
        }
        if (random() < 0.6) await replica.checkIn(admin, 1 + Math.floor(random() * 4)); // sometimes skip a round: bigger gaps
      }
      await replica.checkIn(admin, 3);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
    });

    it('cannot skip a slow transaction that commits after a faster, later one (deterministic)', async () => {
      const replica = new LocalReplica();
      await replica.checkIn(admin);
      const make = (name: string) => [`Music:order/${name}.mp3`, `order/${name}.mp3`];
      const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

      const slowClient = await backend.db.pool.connect();
      const fastClient = await backend.db.pool.connect();
      try {
        await slowClient.query('BEGIN');
        const [slowId, slowPath] = make('slow');
        await slowClient.query('INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms) VALUES ($1, $2, $3, 1, 1)', [slowId, 'Music', slowPath]);
        await pause(150);

        await fastClient.query('BEGIN');
        const [fastId, fastPath] = make('fast');
        // `slow` holds the change-log advisory lock; `fast` blocks on it until `slow` commits.
        const fastInsert = fastClient.query('INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms) VALUES ($1, $2, $3, 1, 1)', [fastId, 'Music', fastPath]);

        await pause(150);
        await replica.checkIn(admin); // a client checks in while `slow` is still open
        expect([...replica.tracks.values()].map((t) => t.relativePath)).toEqual([]);
        await slowClient.query('COMMIT');
        await fastInsert;
        await fastClient.query('COMMIT');

        await replica.checkIn(admin);
        expect([...replica.tracks.values()].map((t) => t.relativePath).sort()).toEqual(['order/fast.mp3', 'order/slow.mp3']);
      } finally {
        await slowClient.query('ROLLBACK').catch(() => undefined);
        await fastClient.query('ROLLBACK').catch(() => undefined);
        slowClient.release();
        fastClient.release();
      }
    });

    it('never misses a change that commits out of order while a client is reading', async () => {
      const replica = new LocalReplica();
      await replica.checkIn(admin);
      const ids = Array.from({ length: 24 }, (_, i) => `Music:race/${String(i).padStart(2, '0')}.mp3`);
      let writersDone = false;

      // Transactions of very different durations, started together: without ordered revisions, a quick
      // one would commit a higher rev before a slow one commits a lower one, and a reader in between
      // would advance past the slow one for good.
      const writers = Promise.all(
        ids.map((fileId, i) =>
          backend.db.transaction(async (client) => {
            await client.query('INSERT INTO tracks (file_id, root_id, relative_path, size_bytes, last_modified_ms) VALUES ($1, $2, $3, 1, $4)', [fileId, 'Music', fileId.slice(6), i]);
            await client.query('SELECT pg_sleep($1)', [((i * 7) % 11) / 100]);
          }),
        ),
      ).finally(() => {
        writersDone = true;
      });

      const reading = (async () => {
        while (!writersDone) {
          await replica.checkIn(admin, 5);
          await new Promise((resolve) => setTimeout(resolve, 5));
        }
      })();
      await Promise.all([writers, reading]);
      await replica.checkIn(admin);

      expect([...replica.tracks.keys()].filter((k) => k.length > 0).length).toBe(24);
      expect(sorted(replica.tracks)).toEqual(sorted(await serverTracks()));
    });
  });
}
