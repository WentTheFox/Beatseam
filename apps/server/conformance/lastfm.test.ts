// The port of ../test/lastfm.test.ts. It runs against the Rust server only: the TypeScript one takes its stand-in for
// Last.fm in process, the Rust one (built with `test-hooks`) as a URL.
import { mkdtemp, rm } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { LastFmConnectResultDto, LastFmStatusDto } from '@beatseam/api';
import { setUpAdmin, setUpUser, TestClient, type ConformanceServer } from '@beatseam/conformance';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { createRustBackend } from './rustBackend.js';

const backend = createRustBackend();
const clock = backend.clock;
let server: ConformanceServer;
let fake: Server;
let base: string;
let url: string;
let admin: TestClient;

/** A stand-in for ws.audioscrobbler.com: records what it was asked and answers as the test says. */
const lastFm = {
  calls: [] as Record<string, string>[],
  approved: false,
  /** Replaces the answer for one method: an error code, or 'down' for no answer at all. */
  fail: new Map<string, number | 'down'>(),
};

function answer(method: string): unknown {
  const failure = lastFm.fail.get(method);
  if (typeof failure === 'number') return { error: failure, message: `Last.fm error ${failure}` };
  if (method === 'auth.getToken') return { token: 'tok-1' };
  if (method === 'auth.getSession') return lastFm.approved ? { session: { name: 'Sam_FM', key: 'sk-secret-123' } } : { error: 14, message: 'Unauthorized Token' };
  return {};
}

beforeAll(async () => {
  fake = createServer((req, res) => {
    let body = '';
    req.on('data', (chunk) => (body += chunk));
    req.on('end', () => {
      const params = Object.fromEntries(new URLSearchParams(body || (req.url?.split('?')[1] ?? '')));
      lastFm.calls.push(params);
      if (lastFm.fail.get(params.method!) === 'down') return void req.socket.destroy();
      res.setHeader('content-type', 'application/json');
      res.end(JSON.stringify(answer(params.method!)));
    });
  });
  await new Promise<void>((resolve) => fake.listen(0, '127.0.0.1', resolve));
  base = await mkdtemp(path.join(tmpdir(), 'beatseam-lastfm-'));
  server = await backend.start({ libraryRoot: base, env: { BEATSEAM_TEST_LASTFM_URL: `http://127.0.0.1:${(fake.address() as AddressInfo).port}/` } });
  url = server.url;
}, 60_000);

beforeEach(async () => {
  await backend.db.reset();
  lastFm.calls.length = 0;
  lastFm.approved = false;
  lastFm.fail.clear();
  admin = (await setUpAdmin(url, clock)).client;
});

afterAll(async () => {
  await server.close();
  await backend.close();
  fake.close();
  await rm(base, { recursive: true, force: true });
});

const post = (c: TestClient, p: string, json?: unknown) => c.fetch(p, { method: 'POST', json: json ?? {} });
const entry = (over: Record<string, unknown> = {}) => ({ artist: 'Ann', track: 'Song', timestamp: 1_700_000_000, album: 'Album', durationSeconds: 200, ...over });

async function connected(client = admin) {
  await post(client, '/api/v1/lastfm/connect');
  lastFm.approved = true;
  expect((await post(client, '/api/v1/lastfm/complete')).status).toBe(200);
  lastFm.calls.length = 0;
}

describe('connecting', () => {
  it('walks through token, approval and session, keeping the session sealed', async () => {
    expect(await admin.json<LastFmStatusDto>('/api/v1/lastfm')).toEqual({ connected: false, username: null });
    const { authUrl } = await admin.json<LastFmConnectResultDto>('/api/v1/lastfm/connect', { method: 'POST', json: {} });
    expect(authUrl).toContain('https://www.last.fm/api/auth/');
    expect(authUrl).toContain('token=tok-1');

    const early = await post(admin, '/api/v1/lastfm/complete');
    expect(early.status).toBe(409);
    expect(await early.json()).toMatchObject({ code: 'not_authorized' });

    lastFm.approved = true;
    expect(await (await post(admin, '/api/v1/lastfm/complete')).json()).toEqual({ connected: true, username: 'Sam_FM' });
    expect(await admin.json<LastFmStatusDto>('/api/v1/lastfm')).toEqual({ connected: true, username: 'Sam_FM' });

    const row = await backend.db.one<{ session_key_enc: string; pending_token: string | null }>('SELECT session_key_enc, pending_token FROM lastfm_connections');
    expect(row.session_key_enc).toBeTruthy();
    expect(row.session_key_enc).not.toContain('sk-secret-123');
    expect(row.pending_token).toBeNull();
  });

  it('refuses to complete with nothing in progress, and disconnecting forgets the link', async () => {
    const nothing = await post(admin, '/api/v1/lastfm/complete');
    expect(nothing.status).toBe(400);
    expect(await nothing.json()).toMatchObject({ code: 'no_pending_connect' });
    await connected();
    expect(await (await admin.fetch('/api/v1/lastfm', { method: 'DELETE' })).json()).toEqual({ connected: false, username: null });
    expect(await backend.db.count('lastfm_connections')).toBe(0);
  });

  it('is per user', async () => {
    await connected();
    const { client: bob } = await setUpUser(admin, url, clock, 'bob');
    expect(await bob.json<LastFmStatusDto>('/api/v1/lastfm')).toEqual({ connected: false, username: null });
    expect((await post(bob, '/api/v1/lastfm/scrobbles', { entries: [entry()] })).status).toBe(409);
  });
});

describe('scrobbling and now playing', () => {
  it("sends them to Last.fm with the user's session, signed", async () => {
    await connected();
    expect((await post(admin, '/api/v1/lastfm/now-playing', { artist: 'Ann', track: 'Song', album: null, durationSeconds: 200 })).status).toBe(204);
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry(), entry({ track: 'Two', timestamp: 1_700_000_300 })] })).status).toBe(204);
    expect(lastFm.calls[0]).toMatchObject({ method: 'track.updateNowPlaying', sk: 'sk-secret-123', artist: 'Ann', track: 'Song', duration: '200' });
    expect(lastFm.calls[1]).toMatchObject({ method: 'track.scrobble', sk: 'sk-secret-123', 'artist[0]': 'Ann', 'track[1]': 'Two', 'timestamp[1]': '1700000300' });
    expect(lastFm.calls[1]!.api_sig).toMatch(/^[0-9a-f]{32}$/);
  });

  it('is a 409 until connected, and rejects malformed or oversized batches', async () => {
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry()] })).status).toBe(409);
    await connected();
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: [] })).status).toBe(400);
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: Array.from({ length: 51 }, () => entry()) })).status).toBe(400);
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry({ timestamp: -5 })] })).status).toBe(400);
  });

  it('says whether to retry: 422 when Last.fm refuses, 502 when it cannot be reached', async () => {
    await connected();
    lastFm.fail.set('track.scrobble', 6);
    const refused = await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry()] });
    expect(refused.status).toBe(422);
    expect(await refused.json()).toMatchObject({ code: 'lastfm_rejected', lastFmCode: 6 });

    lastFm.fail.set('track.scrobble', 'down');
    const down = await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry()] });
    expect(down.status).toBe(502);
    expect(await down.json()).toMatchObject({ code: 'lastfm_unreachable' });
  });

  it('disconnects when Last.fm says the session is dead', async () => {
    await connected();
    lastFm.fail.set('track.scrobble', 9);
    expect((await post(admin, '/api/v1/lastfm/scrobbles', { entries: [entry()] })).status).toBe(422);
    expect(await admin.json<LastFmStatusDto>('/api/v1/lastfm')).toEqual({ connected: false, username: null });
  });

  it('needs a sign-in', async () => {
    expect((await new TestClient(url).fetch('/api/v1/lastfm')).status).toBe(401);
  });
});
