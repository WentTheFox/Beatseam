import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { CreateUserResultDto } from '@beatseam/api';
import { describe, expect, it } from 'vitest';
import { setUpAdmin, TestClient } from '@beatseam/conformance';
import { createTsBackend } from './conformance/tsBackend.js';

// The legacy `/api/roots` + `/library` routes are being retired (not ported to the Rust server):
// this stays a TS-server-only suite until the TS app stops calling them.
describe('legacy file routes', () => {
  it('are behind the same sign-in, with writes limited to admins', async () => {
    const backend = createTsBackend();
    const base = await mkdtemp(path.join(tmpdir(), 'beatseam-legacy-'));
    await mkdir(path.join(base, 'Music'), { recursive: true });
    await writeFile(path.join(base, 'Music', 'a.txt'), 'hello');
    const server = await backend.start({ libraryRoot: base, legacy: true });
    try {
      const legacyUrl = server.url;
      const guest = new TestClient(legacyUrl);
      expect((await guest.fetch('/library/Music/a.txt')).status).toBe(401);
      expect((await guest.fetch('/api/roots')).status).toBe(401);
      expect((await guest.fetch('/api/v1/health')).status).toBe(200); // the public v1 routes are not caught by it

      await backend.db.reset();
      const { client: admin } = await setUpAdmin(legacyUrl, backend.clock);
      expect(await (await admin.fetch('/library/Music/a.txt')).text()).toBe('hello');
      expect((await admin.fetch('/api/roots')).status).toBe(200);
      const put = (client: TestClient, headers: Record<string, string> = {}) =>
        client.fetch('/api/roots/Music/file?path=list.m3u8', { method: 'PUT', body: '#EXTM3U\n', headers: { 'content-type': 'text/plain', ...headers } });
      expect((await put(admin, { origin: 'https://evil.example' })).status).toBe(403);
      expect((await put(admin)).status).toBe(204);

      const { invite } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'viewer', displayName: 'V' });
      const viewer = new TestClient(legacyUrl);
      await viewer.post('/api/v1/auth/invites/redeem', { inviteToken: invite.inviteToken });
      expect((await viewer.fetch('/library/Music/a.txt')).status).toBe(403); // not enrolled yet
      await backend.clock.advance();
      await viewer.enrollPasswordAndTotp(backend.clock);
      expect((await viewer.fetch('/library/Music/a.txt')).status).toBe(200);
      expect((await put(viewer)).status).toBe(403);
    } finally {
      await server.close();
      await backend.close();
      await rm(base, { recursive: true, force: true });
    }
  });
});
