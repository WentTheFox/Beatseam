import { execFileSync } from 'node:child_process';
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { encodeTrackKey, lyricsReportListSchema, lyricsSchema } from '@beatseam/api';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ConformanceBackend, ConformanceServer } from '../backend.js';
import { setUpAdmin, setUpUser, TestClient } from '../client.js';

function tone(file: string, title: string, artist: string): void {
  execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=2', '-metadata', `title=${title}`, '-metadata', `artist=${artist}`, file]);
}

export function defineLyricsConformance(backend: ConformanceBackend): void {
  let server: ConformanceServer;
  let base: string;
  let client: TestClient;
  let url: string;
  const clock = backend.clock;

  beforeAll(async () => {
    base = await mkdtemp(path.join(tmpdir(), 'beatseam-lyrics-'));
    await mkdir(path.join(base, 'Music'), { recursive: true });
    await mkdir(path.join(base, 'Lyrics'), { recursive: true });
    tone(path.join(base, 'Music', 'Song One.mp3'), 'Song One', 'Ann');
    tone(path.join(base, 'Music', 'Song Two.mp3'), 'Song Two', 'Bob');
    await writeFile(path.join(base, 'Lyrics', 'Song One.lrc'), '[lang:pt]\n[00:01.00]ola\n[00:05.00]mundo\n');
    await writeFile(path.join(base, 'Lyrics', 'Song One.en.lrc'), '[00:01.10]hello\n[00:05.00]world\n');

    server = await backend.start({ libraryRoot: base, env: { BEATSEAM_LYRICS_ROOTS: 'Lyrics' } });
    url = server.url;
    await backend.db.reset();
    client = (await setUpAdmin(url, clock)).client;
    await server.scan();
  }, 60_000);

  afterAll(async () => {
    await server.close();
    await backend.close();
    await rm(base, { recursive: true, force: true });
  });

  describe('GET /api/v1/tracks/:key/lyrics', () => {
    it('serves the matched lyrics parsed, with the translation lines attached', async () => {
      const res = await client.fetch(`/api/v1/tracks/${encodeTrackKey('Music:Song One.mp3')}/lyrics`);
      expect(res.status).toBe(200);
      const lyrics = lyricsSchema.parse(await res.json());
      expect(lyrics.synced).toBe(true);
      expect(lyrics.tags.lang).toBe('pt');
      expect(lyrics.lines).toEqual([
        { timeSeconds: 1, text: 'ola', translation: 'hello' },
        { timeSeconds: 5, text: 'mundo', translation: 'world' },
      ]);
    });

    it('is a 404 for a track with no lyrics, and needs a sign-in', async () => {
      expect((await client.fetch(`/api/v1/tracks/${encodeTrackKey('Music:Song Two.mp3')}/lyrics`)).status).toBe(404);
      const stranger = new TestClient(client.baseUrl);
      expect((await stranger.fetch(`/api/v1/tracks/${encodeTrackKey('Music:Song One.mp3')}/lyrics`)).status).toBe(401);
    });
  });

  // One ordinary user for the file: each new account moves the test clock a TOTP window ahead of the server's.
  let ordinaryUser: TestClient | undefined;
  async function bob(): Promise<TestClient> {
    return (ordinaryUser ??= (await setUpUser(client, url, clock, 'bob')).client);
  }

  const key = (name: string) => encodeTrackKey(`Music:${name}.mp3`);
  const put = (p: string, json: unknown) => client.fetch(p, { method: 'PUT', json });

  describe('changing a track\'s lyrics', () => {
    it('lists the candidate files and what is assigned now', async () => {
      const res = await client.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/source`);
      expect(res.status).toBe(200);
      const source = (await res.json()) as { assigned: string | null; candidates: { id: string; name: string }[] };
      expect(source.assigned).toBe('Lyrics:Song One.lrc');
      expect(source.candidates.map((c) => c.name).sort()).toEqual(['Song One.en.lrc', 'Song One.lrc']);
    });

    it('links a track to a lyrics file and unlinks it again, and the lyrics follow', async () => {
      expect((await put(`/api/v1/tracks/${key('Song Two')}/lyrics/assignment`, { lrcFileId: 'Lyrics:Song One.lrc' })).status).toBe(204);
      expect((await client.fetch(`/api/v1/tracks/${key('Song Two')}/lyrics`)).status).toBe(200);
      expect((await client.json<{ items: { hasLyrics: boolean }[] }>(`/api/v1/tracks?q=Song Two`)).items[0]!.hasLyrics).toBe(true);

      expect((await put(`/api/v1/tracks/${key('Song Two')}/lyrics/assignment`, { lrcFileId: null })).status).toBe(204);
      expect((await client.fetch(`/api/v1/tracks/${key('Song Two')}/lyrics`)).status).toBe(404);
      expect((await put(`/api/v1/tracks/${key('Song Two')}/lyrics/assignment`, { lrcFileId: 'Lyrics:nope.lrc' })).status).toBe(404);
    });

    it('writes edited lines into the assigned file, keeping its tags', async () => {
      const lines = [{ timeSeconds: 2.5, text: 'new one' }, { timeSeconds: 7, text: 'new two' }, { timeSeconds: null, text: 'plain' }];
      expect((await put(`/api/v1/tracks/${key('Song One')}/lyrics`, { lines })).status).toBe(204);
      const written = await readFile(path.join(base, 'Lyrics', 'Song One.lrc'), 'utf8');
      expect(written).toBe('[lang:pt]\n[00:02.50]new one\n[00:07.00]new two\nplain\n');
      const lyrics = lyricsSchema.parse(await (await client.fetch(`/api/v1/tracks/${key('Song One')}/lyrics`)).json());
      expect(lyrics.lines[0]).toMatchObject({ timeSeconds: 2.5, text: 'new one' });
    });

    it('refuses to save for a track with no lyrics file, and rejects malformed lines', async () => {
      const none = await put(`/api/v1/tracks/${key('Song Two')}/lyrics`, { lines: [{ timeSeconds: 1, text: 'x' }] });
      expect(none.status).toBe(409);
      expect(await none.json()).toMatchObject({ code: 'no_lyrics_assigned' });
      expect((await put(`/api/v1/tracks/${key('Song One')}/lyrics`, { lines: [{ timeSeconds: -3, text: 'x' }] })).status).toBe(400);
      expect((await put(`/api/v1/tracks/${key('Song One')}/lyrics`, { lines: 'no' })).status).toBe(400);
    });

    it('says so when the lyrics folder is read-only', async () => {
      if (process.platform === 'win32') return;
      await chmod(path.join(base, 'Lyrics', 'Song One.lrc'), 0o444);
      try {
        const res = await put(`/api/v1/tracks/${key('Song One')}/lyrics`, { lines: [{ timeSeconds: 1, text: 'x' }] });
        // (a user with write access regardless, e.g. root, can't be made read-only this way)
        if (process.getuid?.() !== 0) {
          expect(res.status).toBe(409);
          expect(await res.json()).toMatchObject({ code: 'lyrics_read_only' });
        }
      } finally {
        await chmod(path.join(base, 'Lyrics', 'Song One.lrc'), 0o644);
      }
    });

    it('is for admins only', async () => {
      const user = await bob();
      expect((await user.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/source`)).status).toBe(403);
      expect((await user.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/assignment`, { method: 'PUT', json: { lrcFileId: null } })).status).toBe(403);
      expect((await user.fetch(`/api/v1/tracks/${key('Song One')}/lyrics`, { method: 'PUT', json: { lines: [] } })).status).toBe(403);
      // Reading is for everyone.
      expect((await user.fetch(`/api/v1/tracks/${key('Song One')}/lyrics`)).status).toBe(200);
    });
  });

  describe('reporting bad lyrics', () => {
    it('lets any user flag a track, once per user and track, and only admins review the list', async () => {
      const carol = await bob();
      expect((await carol.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/report`, { method: 'POST', json: { reason: 'wrong language' } })).status).toBe(204);
      // Reporting again replaces the earlier report instead of piling up.
      expect((await carol.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/report`, { method: 'POST', json: { reason: 'a screenplay, not lyrics' } })).status).toBe(204);
      expect((await carol.fetch(`/api/v1/tracks/${key('Song Two')}/lyrics/report`, { method: 'POST', json: {} })).status).toBe(204);

      const reports = lyricsReportListSchema.parse(await client.json('/api/v1/lyrics/reports'));
      expect(reports.map((r) => [r.relativePath, r.reason, r.reportedBy])).toEqual(expect.arrayContaining([['Song One.mp3', 'a screenplay, not lyrics', 'bob'], ['Song Two.mp3', null, 'bob']]));
      expect(reports.filter((r) => r.relativePath === 'Song One.mp3')).toHaveLength(1);

      expect((await carol.fetch('/api/v1/lyrics/reports')).status).toBe(403);
      const one = reports.find((r) => r.relativePath === 'Song Two.mp3')!;
      expect((await carol.fetch(`/api/v1/lyrics/reports/${one.id}`, { method: 'DELETE' })).status).toBe(403);
      expect((await client.fetch(`/api/v1/lyrics/reports/${one.id}`, { method: 'DELETE' })).status).toBe(204);
      expect((await client.fetch(`/api/v1/lyrics/reports/${one.id}`, { method: 'DELETE' })).status).toBe(404);
    });

    it('rejects an unknown track, an oversized reason, and a stranger', async () => {
      expect((await client.fetch(`/api/v1/tracks/${key('Nope')}/lyrics/report`, { method: 'POST', json: {} })).status).toBe(404);
      expect((await client.fetch(`/api/v1/tracks/${key('Song One')}/lyrics/report`, { method: 'POST', json: { reason: 'x'.repeat(501) } })).status).toBe(400);
      expect((await new TestClient(client.baseUrl).fetch(`/api/v1/tracks/${key('Song One')}/lyrics/report`, { method: 'POST', json: {} })).status).toBe(401);
    });
  });
}
