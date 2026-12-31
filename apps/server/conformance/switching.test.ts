// Moving an install between the two servers: the same database, data folder and library, the image swapped. Everything
// a person had set up on one has to work on the other, in both directions (the way there and the way back).
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { encodeTrackKey, type DeviceCodeResultDto, type DeviceWaitResultDto, type LoginResultDto, type MeDto, type PasskeyLoginOptionsDto } from '@beatseam/api';
import { LocalReplica, PASSWORD, setUpAdmin, SoftAuthenticator, sorted, TestClient, totpCode, type ConformanceBackend, type ConformanceServer } from '@beatseam/conformance';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { createTsBackend } from '../test/conformance/tsBackend.js';
import { createRustBackend } from './rustBackend.js';

const rust = createRustBackend();
const ts = createTsBackend();
let base: string;
let dataDir: string;

beforeAll(async () => {
  base = await mkdtemp(path.join(tmpdir(), 'beatseam-switch-'));
  await mkdir(path.join(base, 'Music'), { recursive: true });
  for (const name of ['One', 'Two']) {
    execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=2', '-metadata', `title=${name}`, path.join(base, 'Music', `${name}.mp3`)]);
  }
}, 60_000);

afterAll(async () => {
  await rust.close();
  await ts.close();
  await rm(base, { recursive: true, force: true });
});

const start = (backend: ConformanceBackend) => backend.start({ libraryRoot: base, env: { BEATSEAM_DATA_DIR: dataDir } });
/** Passkeys are tied to the site's host name, which has to be the same one on both sides. */
const siteOf = (server: ConformanceServer) => server.url.replace('127.0.0.1', 'localhost');
const at = (client: TestClient, url: string) => Object.assign(new TestClient(url), { cookie: client.cookie, bearer: client.bearer });

async function library(client: TestClient) {
  const replica = new LocalReplica();
  await replica.checkIn(client);
  return { replica, cursor: replica.cursor, tracks: sorted(replica.tracks), playlists: sorted(replica.userPlaylists), settings: sorted(replica.settings) };
}

describe.each([
  { from: ts, to: rust },
  { from: rust, to: ts },
])('from the $from.name server to the $to.name server', ({ from, to }) => {
  it('keeps sign-ins, passkeys, devices and the library', async () => {
    await from.db.reset();
    dataDir = await mkdtemp(path.join(tmpdir(), 'beatseam-switch-data-'));

    // Set everything up on the first server.
    let server = await start(from);
    let url = siteOf(server);
    await server.scan();
    const { client: browser, secret, recoveryCodes } = await setUpAdmin(url, from.clock);

    const passkey = new SoftAuthenticator({ rpId: 'localhost', origin: url });
    const options = await browser.post<{ challenge: string; user: { id: string } }>('/api/v1/auth/passkeys/register/options');
    await browser.post('/api/v1/auth/passkeys/register/verify', { response: passkey.create(options), name: 'Phone' });

    const app = new TestClient(url);
    const grant = await app.post<DeviceCodeResultDto>('/api/v1/auth/device/code', { deviceName: 'Pixel' });
    expect((await browser.fetch('/api/v1/auth/device/approve', { method: 'POST', json: { userCode: grant.userCode, approve: true } })).status).toBe(204);
    const approval = await app.post<DeviceWaitResultDto>('/api/v1/auth/device/wait', { deviceCode: grant.deviceCode });
    if (approval.status !== 'approved') throw new Error(approval.status);
    app.bearer = approval.token;

    await app.post('/api/v1/mutations', {
      mutations: [
        { type: 'playlist.create', opId: randomUUID(), id: randomUUID(), name: 'Both', trackIds: [encodeTrackKey('Music:Two.mp3'), encodeTrackKey('Music:One.mp3')] },
        { type: 'setting.set', opId: randomUUID(), key: 'theme', value: 'dark' },
      ],
    });
    const before = await library(app);
    expect(before.tracks).toHaveLength(2);
    expect(before.playlists).toHaveLength(1);
    await server.close();

    // Swap the server underneath.
    server = await start(to);
    url = siteOf(server);
    // Each backend has its own test clock; this one has to be later, or a one-time code would count as replayed.
    while (to.clock.now() < from.clock.now() + 60_000) await to.clock.advance();

    expect((await at(browser, url).json<MeDto>('/api/v1/auth/me')).username).toBe('admin');
    expect((await at(app, url).json<MeDto>('/api/v1/auth/me')).username).toBe('admin');

    // A scan of the unchanged library finds nothing to change, so a device has nothing new to fetch.
    await server.scan();
    const after = await library(at(app, url));
    expect(after.tracks).toEqual(before.tracks);
    expect(after.playlists).toEqual(before.playlists);
    expect(after.settings).toEqual(before.settings);
    before.replica.requests = 0;
    await before.replica.checkIn(at(app, url));
    expect(before.replica.cursor).toBe(before.cursor);

    const signIn = async (second: Record<string, string>) => {
      const client = new TestClient(url);
      const first = await client.post<LoginResultDto>('/api/v1/auth/login/password', { username: 'admin', password: PASSWORD });
      if (first.status !== 'mfa_required') throw new Error(first.status);
      return client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: first.mfaToken, ...second } });
    };
    expect((await signIn({ code: totpCode(secret, to.clock) })).status).toBe(200);
    expect((await signIn({ recoveryCode: recoveryCodes[0]! })).status).toBe(200);

    const passkeyClient = new TestClient(url);
    const { challengeId, options: loginOptions } = await passkeyClient.post<PasskeyLoginOptionsDto>('/api/v1/auth/login/passkey/options');
    const assertion = passkey.get(loginOptions as { challenge: string }, { origin: url });
    expect((await passkeyClient.fetch('/api/v1/auth/login/passkey/verify', { method: 'POST', json: { challengeId, response: assertion } })).status).toBe(200);

    await server.close();
    await rm(dataDir, { recursive: true, force: true });
  }, 120_000);
});
