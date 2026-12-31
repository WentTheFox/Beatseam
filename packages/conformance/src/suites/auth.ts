import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { AuthStatusDto, CreateUserResultDto, LoginResultDto, MeDto, SessionSummaryDto, UserSummaryDto } from '@beatseam/api';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { ConformanceBackend, ConformanceServer, StartOptions } from '../backend.js';
import type { TestClock } from '../clock.js';
import { PASSWORD, PASSWORD_HASH, setUpAdmin, TestClient, totpCode } from '../client.js';

export function defineAuthConformance(backend: ConformanceBackend): void {
  let server: ConformanceServer;
  let url: string;
  let base: string;
  const clock: TestClock = backend.clock;

  async function startApp(env: Record<string, string> = {}, options: { legacy?: boolean } = {}): Promise<ConformanceServer> {
    const start: StartOptions = { libraryRoot: base, env };
    if (options.legacy) start.legacy = true;
    return backend.start(start);
  }

  beforeAll(async () => {
    base = await mkdtemp(path.join(tmpdir(), 'beatseam-auth-'));
    server = await startApp();
    url = server.url;
  }, 60_000);

  beforeEach(async () => {
    await backend.db.reset();
    await clock.advance(); // a fresh TOTP window per test
  });

  afterAll(async () => {
    await server.close();
    await backend.close();
    await rm(base, { recursive: true, force: true });
  });

  const anonymous = () => new TestClient(url);

  describe('first sign-up and the closed door', () => {
    it('is open only until the first account exists, and everything else needs a sign-in', async () => {
      const guest = anonymous();
      expect(await guest.json<AuthStatusDto>('/api/v1/auth/status')).toEqual({ setupRequired: true, setupTokenRequired: false });
      expect((await guest.fetch('/api/v1/tracks')).status).toBe(401);
      expect((await guest.fetch('/api/v1/scan')).status).toBe(401);
      expect((await guest.fetch('/api/v1/health')).status).toBe(200);
    });

    it('makes the first sign-up an admin who must enroll a way to sign in again before using anything', async () => {
      const client = anonymous();
      const me = await client.post<MeDto>('/api/v1/auth/setup', { username: 'Alice', displayName: 'Alice A' });
      expect(me).toMatchObject({ username: 'alice', role: 'ADMIN', enrolled: false, via: 'session' });

      const blocked = await client.fetch('/api/v1/tracks');
      expect(blocked.status).toBe(403);
      expect(await blocked.json()).toMatchObject({ code: 'enrollment_required' });

      const { recoveryCodes } = await client.enrollPasswordAndTotp(clock);
      expect(recoveryCodes).toHaveLength(10);
      expect(await client.json<MeDto>('/api/v1/auth/me')).toMatchObject({ enrolled: true, hasPassword: true, totpEnabled: true, recoveryCodesRemaining: 10 });
      expect((await client.fetch('/api/v1/tracks')).status).toBe(200);
      expect(await anonymous().json<AuthStatusDto>('/api/v1/auth/status')).toMatchObject({ setupRequired: false });
    });

    it('refuses any further open sign-up', async () => {
      await setUpAdmin(url, clock);
      const res = await anonymous().fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'mallory', displayName: 'Mallory' } });
      expect(res.status).toBe(403);
      expect(await backend.db.count('users')).toBe(1);
    });

    it('holds an unfinished first sign-up for a grace period, then lets the next attempt replace it so the server cannot be locked out', async () => {
      await anonymous().post('/api/v1/auth/setup', { username: 'abandoned', displayName: 'Gone' });
      // Still within the grace period: somebody else may not displace them.
      expect((await anonymous().fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'impatient', displayName: 'I' } })).status).toBe(403);
      expect(await backend.db.query('SELECT username FROM users')).toEqual([{ username: 'abandoned' }]);

      await backend.db.query("UPDATE users SET created_at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '20 minutes'");
      const client = anonymous();
      await client.post('/api/v1/auth/setup', { username: 'second', displayName: 'Second' });
      expect(await backend.db.query('SELECT username FROM users')).toEqual([{ username: 'second' }]);
    });

    it('makes its own setup token when none is configured, and shows it only in the server log', async () => {
      const generated = await startApp({ BEATSEAM_SETUP_TOKEN: '' });
      try {
        const token = (await generated.generatedSetupToken())!;
        expect(token).toBeTruthy();
        const client = new TestClient(generated.url);
        expect(await client.json<AuthStatusDto>('/api/v1/auth/status')).toEqual({ setupRequired: true, setupTokenRequired: true });
        expect((await client.fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'alice', displayName: 'A' } })).status).toBe(403);
        expect((await client.fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'alice', displayName: 'A', setupToken: ' ' + token + ' ' } })).status).toBe(201);
        // Still needed while the account is unfinished: a later visitor can't take over without it.
        await backend.db.query("UPDATE users SET created_at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '60 minutes'");
        expect((await new TestClient(generated.url).fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'mallory', displayName: 'M' } })).status).toBe(403);
        expect(await backend.db.value("SELECT count(*)::int FROM users WHERE username = 'mallory'")).toBe(0);
      } finally {
        await generated.close();
      }
    });

    it('skips the setup token entirely with BEATSEAM_SETUP_TOKEN=none', async () => {
      const open = await startApp({ BEATSEAM_SETUP_TOKEN: 'none' });
      try {
        expect(await open.generatedSetupToken()).toBeUndefined();
        expect(await new TestClient(open.url).json<AuthStatusDto>('/api/v1/auth/status')).toEqual({ setupRequired: true, setupTokenRequired: false });
      } finally {
        await open.close();
      }
    });

    it('survives simultaneous first sign-ups with exactly one winner', async () => {
      const results = await Promise.all(['a', 'b', 'c', 'd'].map((n) => anonymous().fetch('/api/v1/auth/setup', { method: 'POST', json: { username: `user-${n}`, displayName: n } })));
      expect(results.map((r) => r.status).sort()).toEqual([201, 403, 403, 403]);
      expect(await backend.db.count('users')).toBe(1);
      expect(await backend.db.count('sessions')).toBe(1);
    });

    it('requires BEATSEAM_SETUP_TOKEN for the first sign-up when one is configured', async () => {
      const guarded = await startApp({ BEATSEAM_SETUP_TOKEN: 'let-me-in' });
      try {
        const client = new TestClient(guarded.url);
        expect(await client.json<AuthStatusDto>('/api/v1/auth/status')).toMatchObject({ setupTokenRequired: true });
        expect((await client.fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'alice', displayName: 'A' } })).status).toBe(403);
        expect((await client.fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'alice', displayName: 'A', setupToken: 'wrong' } })).status).toBe(403);
        expect((await client.fetch('/api/v1/auth/setup', { method: 'POST', json: { username: 'alice', displayName: 'A', setupToken: 'let-me-in' } })).status).toBe(201);
      } finally {
        await guarded.close();
      }
    });

    it('validates usernames', async () => {
      const bad = ['ab', 'has space', '-leading', 'x'.repeat(40), ''];
      for (const username of bad) {
        expect((await anonymous().fetch('/api/v1/auth/setup', { method: 'POST', json: { username, displayName: 'X' } })).status).toBe(400);
      }
    });
  });

  describe('password + TOTP sign-in', () => {
    it('needs the second factor, burns each TOTP code once, and accepts a recovery code once', async () => {
      const { secret, recoveryCodes } = await setUpAdmin(url, clock);
      const login = async () => {
        const client = anonymous();
        const step1 = await client.json<LoginResultDto>('/api/v1/auth/login/password', { method: 'POST', json: { username: 'admin', password: PASSWORD } });
        expect(step1.status).toBe('mfa_required');
        return { client, mfaToken: (step1 as { mfaToken: string }).mfaToken };
      };

      // The password alone does not sign in.
      const first = await login();
      expect((await first.client.fetch('/api/v1/auth/me')).status).toBe(401);

      await clock.advance();
      const code = totpCode(secret, clock);
      const ok = await first.client.json<LoginResultDto>('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: first.mfaToken, code } });
      expect(ok).toMatchObject({ status: 'ok', me: { username: 'admin', enrolled: true } });
      expect((await first.client.fetch('/api/v1/auth/me')).status).toBe(200);

      // The same code again (a replay inside its window) is refused.
      const replay = await login();
      expect((await replay.client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: replay.mfaToken, code } })).status).toBe(401);

      // A recovery code works, once, in any case/format.
      const viaRecovery = await login();
      const recovery = recoveryCodes[0]!.toLowerCase().replace('-', ' ');
      expect((await viaRecovery.client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: viaRecovery.mfaToken, recoveryCode: recovery } })).status).toBe(200);
      const again = await login();
      expect((await again.client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: again.mfaToken, recoveryCode: recoveryCodes[0]! } })).status).toBe(401);
      expect((await first.client.json<MeDto>('/api/v1/auth/me')).recoveryCodesRemaining).toBe(9);
    });

    it('gives the same answer for a wrong password, an unknown user, and a password-only account', async () => {
      await setUpAdmin(url, clock);
      await backend.db.query(
        "INSERT INTO users (id, username, display_name, password_hash) VALUES ('pwonly', 'pwonly', 'No TOTP', $1)",
        [PASSWORD_HASH],
      );
      const attempt = async (username: string, password: string) => {
        const res = await anonymous().fetch('/api/v1/auth/login/password', { method: 'POST', json: { username, password } });
        return [res.status, await res.json()] as const;
      };
      const wrong = await attempt('admin', 'not the password!');
      expect(wrong[0]).toBe(401);
      expect(await attempt('nobody', PASSWORD)).toEqual(wrong);
      // Right password, but a password alone is not a way to sign in.
      expect(await attempt('pwonly', PASSWORD)).toEqual(wrong);
    });

    it('gives up on a half-finished sign-in after too many wrong second factors', async () => {
      const { secret } = await setUpAdmin(url, clock);
      const client = anonymous();
      const { mfaToken } = await client.json<{ mfaToken: string }>('/api/v1/auth/login/password', { method: 'POST', json: { username: 'admin', password: PASSWORD } });
      for (let i = 0; i < 5; i++) {
        expect((await client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken, code: '000000' } })).status).toBe(401);
      }
      await clock.advance();
      // Even the right code is refused now: the attempt is spent and the password step must be redone.
      expect((await client.fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken, code: totpCode(secret, clock) } })).status).toBe(401);
    });

    it('requires exactly one of code / recoveryCode', async () => {
      const res = await anonymous().fetch('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken: 'x', code: '123456', recoveryCode: 'AAAAA-AAAAA' } });
      expect(res.status).toBe(400);
    });
  });

  describe('sessions and request safety', () => {
    it('refuses cookie-authenticated writes without the API header or from a foreign origin', async () => {
      const { client } = await setUpAdmin(url, clock);
      expect((await client.fetch('/api/v1/scan', { method: 'POST', csrf: false })).status).toBe(403);
      expect((await client.fetch('/api/v1/scan', { method: 'POST', headers: { origin: 'https://evil.example' } })).status).toBe(403);
      expect((await client.fetch('/api/v1/scan', { method: 'POST', headers: { origin: url } })).status).toBe(202);
      // Reads are not affected by either rule.
      expect((await client.fetch('/api/v1/auth/me', { csrf: false })).status).toBe(200);
    });

    it('rejects an unsafe request from a foreign origin even before sign-in', async () => {
      const res = await anonymous().fetch('/api/v1/auth/login/password', { method: 'POST', headers: { origin: 'https://evil.example' }, json: { username: 'a', password: 'b' } });
      expect(res.status).toBe(403);
    });

    it('sets a hardened cookie', async () => {
      const res = await fetch(`${url}/api/v1/auth/setup`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ username: 'cookie', displayName: 'C' }) });
      const cookie = res.headers.getSetCookie().find((c) => c.startsWith('beatseam_session='))!;
      expect(cookie).toMatch(/HttpOnly/i);
      expect(cookie).toMatch(/SameSite=Lax/i);
      expect(cookie).toMatch(/Path=\//i);
    });

    it('lists sessions, revokes one, and logs out', async () => {
      const { client, secret } = await setUpAdmin(url, clock);
      // A second browser signs in.
      const other = anonymous();
      const { mfaToken } = await other.json<{ mfaToken: string }>('/api/v1/auth/login/password', { method: 'POST', json: { username: 'admin', password: PASSWORD } });
      await clock.advance();
      await other.post('/api/v1/auth/login/totp', { mfaToken, code: totpCode(secret, clock) });

      const sessions = await client.json<SessionSummaryDto[]>('/api/v1/auth/sessions');
      expect(sessions).toHaveLength(2);
      expect(sessions.filter((s) => s.current)).toHaveLength(1);
      const theirs = sessions.find((s) => !s.current)!;
      expect((await client.fetch(`/api/v1/auth/sessions/${theirs.id}`, { method: 'DELETE' })).status).toBe(204);
      expect((await other.fetch('/api/v1/auth/me')).status).toBe(401);

      expect((await client.fetch('/api/v1/auth/logout', { method: 'POST' })).status).toBe(204);
      expect((await client.fetch('/api/v1/auth/me')).status).toBe(401);
    });

    it('asks for a fresh sign-in before credential changes once a session has gone stale', async () => {
      const { client } = await setUpAdmin(url, clock);
      await backend.db.query("UPDATE sessions SET authenticated_at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '60 minutes'");
      const res = await client.fetch('/api/v1/auth/password', { method: 'POST', json: { password: 'another long password' } });
      expect(res.status).toBe(403);
      expect(await res.json()).toMatchObject({ code: 'reauth_required' });
      // Reading is unaffected.
      expect((await client.fetch('/api/v1/auth/me')).status).toBe(200);
    });

    it('will not turn TOTP off for someone with no passkey to fall back on', async () => {
      const { client, secret } = await setUpAdmin(url, clock);
      await clock.advance();
      expect((await client.fetch('/api/v1/auth/totp/disable', { method: 'POST', json: { code: totpCode(secret, clock) } })).status).toBe(409);
    });
  });

  describe('admin-created users', () => {
    it('creates a user who enrolls through a one-time link, and can then use the app but not administer it', async () => {
      const { client: admin } = await setUpAdmin(url, clock);
      const created = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'Bob', displayName: 'Bob B' });
      expect(created.user).toMatchObject({ username: 'bob', role: 'USER', enrolled: false, disabled: false });

      // Until Bob enrolls there is no way to sign in as him.
      expect((await anonymous().fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'bob', password: PASSWORD } })).status).toBe(401);

      const bob = anonymous();
      expect(await bob.post<MeDto>('/api/v1/auth/invites/redeem', { inviteToken: created.invite.inviteToken })).toMatchObject({ username: 'bob', enrolled: false });
      // The link works once.
      expect((await anonymous().fetch('/api/v1/auth/invites/redeem', { method: 'POST', json: { inviteToken: created.invite.inviteToken } })).status).toBe(401);

      expect((await bob.fetch('/api/v1/tracks')).status).toBe(403);
      await bob.enrollPasswordAndTotp(clock);
      expect((await bob.fetch('/api/v1/tracks')).status).toBe(200);
      expect((await bob.fetch('/api/v1/users')).status).toBe(403);
      expect((await bob.fetch('/api/v1/scan')).status).toBe(403);
      expect((await bob.fetch('/api/v1/users', { method: 'POST', json: { username: 'eve', displayName: 'E' } })).status).toBe(403);

      expect((await admin.json<UserSummaryDto[]>('/api/v1/users')).map((u) => [u.username, u.role, u.enrolled])).toEqual([
        ['admin', 'ADMIN', true],
        ['bob', 'USER', true],
      ]);
    });

    it('rejects duplicate usernames, unknown and expired links', async () => {
      const { client: admin } = await setUpAdmin(url, clock);
      expect((await admin.fetch('/api/v1/users', { method: 'POST', json: { username: 'admin', displayName: 'Dup' } })).status).toBe(409);
      expect((await anonymous().fetch('/api/v1/auth/invites/redeem', { method: 'POST', json: { inviteToken: 'nope' } })).status).toBe(401);

      const { invite } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'late', displayName: 'Late' });
      await backend.db.query("UPDATE invites SET expires_at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '1 second'");
      expect((await anonymous().fetch('/api/v1/auth/invites/redeem', { method: 'POST', json: { inviteToken: invite.inviteToken } })).status).toBe(401);
    });

    it('replaces an outstanding link when a new one is issued', async () => {
      const { client: admin } = await setUpAdmin(url, clock);
      const { user, invite } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'carol', displayName: 'C' });
      const replacement = await admin.post<{ inviteToken: string }>(`/api/v1/users/${user.id}/invite`);
      expect((await anonymous().fetch('/api/v1/auth/invites/redeem', { method: 'POST', json: { inviteToken: invite.inviteToken } })).status).toBe(401);
      expect((await anonymous().fetch('/api/v1/auth/invites/redeem', { method: 'POST', json: { inviteToken: replacement.inviteToken } })).status).toBe(200);
    });

    it('disabling a user ends their sessions at once, and the last active admin cannot be removed', async () => {
      const { client: admin, me } = await setUpAdmin(url, clock);
      const { user, invite } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'dave', displayName: 'D' });
      const dave = anonymous();
      await dave.post('/api/v1/auth/invites/redeem', { inviteToken: invite.inviteToken });
      await dave.enrollPasswordAndTotp(clock);
      expect((await dave.fetch('/api/v1/tracks')).status).toBe(200);

      expect((await admin.json<UserSummaryDto>(`/api/v1/users/${user.id}`, { method: 'PATCH', json: { disabled: true } })).disabled).toBe(true);
      expect((await dave.fetch('/api/v1/tracks')).status).toBe(401);
      expect((await anonymous().fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'dave', password: PASSWORD } })).status).toBe(401);

      expect((await admin.fetch(`/api/v1/users/${me.id}`, { method: 'PATCH', json: { disabled: true } })).status).toBe(409);
      expect((await admin.fetch(`/api/v1/users/${me.id}`, { method: 'PATCH', json: { role: 'USER' } })).status).toBe(409);
      // With a second admin it is allowed.
      const { user: second } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'erin', displayName: 'E', role: 'ADMIN' });
      expect((await admin.fetch(`/api/v1/users/${second.id}`, { method: 'PATCH', json: { role: 'ADMIN' } })).status).toBe(200);
      expect((await admin.fetch(`/api/v1/users/${me.id}`, { method: 'PATCH', json: { role: 'USER' } })).status).toBe(200);
    });
  });

  describe('rate limiting', () => {
    it('throttles repeated sign-in attempts per address and username', async () => {
      const limited = await startApp({ BEATSEAM_AUTH_RATE_LIMIT: '3' });
      try {
        const client = new TestClient(limited.url);
        const statuses: number[] = [];
        for (let i = 0; i < 5; i++) {
          statuses.push((await client.fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'someone', password: 'guess' } })).status);
        }
        expect(statuses).toEqual([401, 401, 401, 429, 429]);
        // A different username has its own budget.
        expect((await client.fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'another', password: 'guess' } })).status).toBe(401);
      } finally {
        await limited.close();
      }
    });
  });

  describe('failed sign-in totals', () => {
    it('locks an account after repeated failures from any mix of addresses, and a good sign-in is then refused too', async () => {
      const strict = await startApp();
      try {
        await setUpAdmin(strict.url, clock);
        const guesser = new TestClient(strict.url);
        const attempt = (password: string) => guesser.fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'Admin', password } });
        for (let i = 0; i < 20; i++) expect((await attempt('not the password!')).status).toBe(401);
        // The name's case doesn't matter, and even the right password is refused for now.
        expect((await attempt(PASSWORD)).status).toBe(429);
        // Another account is unaffected.
        expect((await guesser.fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: 'someone-else', password: 'x' } })).status).toBe(401);
      } finally {
        await strict.close();
      }
    }, 120_000);

    it('limits one address trying many different usernames', async () => {
      const strict = await startApp();
      try {
        const sprayer = new TestClient(strict.url);
        let blockedAt = -1;
        for (let i = 0; i < 110 && blockedAt < 0; i++) {
          const res = await sprayer.fetch('/api/v1/auth/login/password', { method: 'POST', json: { username: `user${i}`, password: 'guess' } });
          if (res.status === 429) blockedAt = i;
          else expect(res.status).toBe(401);
        }
        expect(blockedAt).toBe(100);
      } finally {
        await strict.close();
      }
    }, 180_000);
  });

  describe('session lifetime and credential changes', () => {
    it('signs out every other session when the password changes, but not the one that changed it', async () => {
      const { client, recoveryCodes } = await setUpAdmin(url, clock);
      const other = anonymous();
      const { mfaToken } = await other.json<{ mfaToken: string }>('/api/v1/auth/login/password', { method: 'POST', json: { username: 'admin', password: PASSWORD } });
      await other.json('/api/v1/auth/login/totp', { method: 'POST', json: { mfaToken, recoveryCode: recoveryCodes[0] } });
      expect((await other.fetch('/api/v1/auth/me')).status).toBe(200);

      expect((await client.fetch('/api/v1/auth/password', { method: 'POST', json: { password: 'another long password' } })).status).toBe(204);
      expect((await other.fetch('/api/v1/auth/me')).status).toBe(401);
      expect((await client.fetch('/api/v1/auth/me')).status).toBe(200);
    });

    it('ends a session at its hard age limit even though it is still in use', async () => {
      const { client } = await setUpAdmin(url, clock);
      expect((await client.fetch('/api/v1/auth/me')).status).toBe(200);
      await backend.db.query("UPDATE sessions SET created_at = (NOW() AT TIME ZONE 'UTC') - INTERVAL '91 days'");
      expect((await client.fetch('/api/v1/auth/me')).status).toBe(401);
    });
  });

  describe('web app hosting', () => {
    it('serves the app and falls back to index.html for page routes, without shadowing the API', async () => {
      const dist = path.join(base, 'web');
      await mkdir(dist, { recursive: true });
      await writeFile(path.join(dist, 'index.html'), '<!doctype html><title>Beatseam</title>');
      await writeFile(path.join(dist, 'app.js'), 'console.log(1)');
      const nest = await backend.start({ libraryRoot: base, webDist: dist });
      try {
        const guest = new TestClient(nest.url);
        const home = await guest.fetch('/');
        expect(home.status).toBe(200);
        expect(await home.text()).toContain('<title>Beatseam</title>');
        expect(await (await guest.fetch('/app.js')).text()).toBe('console.log(1)');
        expect(await (await guest.fetch('/playlists/some-id')).text()).toContain('<title>Beatseam</title>');
        // API paths are not swallowed by the fallback.
        expect(await (await guest.fetch('/api/v1/health')).json()).toMatchObject({ status: 'ok' });
        expect((await guest.fetch('/api/v1/auth/status')).status).toBe(200);
        expect((await guest.fetch('/api/v1/no-such-route')).status).toBe(404);
        expect((await guest.fetch('/api/v1/tracks')).status).toBe(401);
      } finally {
        await nest.close();
      }
    });
  });

  describe('housekeeping', () => {
    it('purges expired sessions, challenges, codes, spent invites and long-revoked tokens, and nothing else', async () => {
      const { client: admin, me } = await setUpAdmin(url, clock);
      const { user } = await admin.post<CreateUserResultDto>('/api/v1/users', { username: 'old', displayName: 'Old' });

      await backend.db.query("INSERT INTO sessions (id, user_id, expires_at) VALUES ('expired-session', $1, (NOW() AT TIME ZONE 'UTC') - INTERVAL '1 second')", [me.id]);
      await backend.db.query(
        `INSERT INTO auth_challenges (id, purpose, expires_at) VALUES
          ('old-challenge', 'mfa', (NOW() AT TIME ZONE 'UTC') - INTERVAL '1 second'),
          ('live-challenge', 'mfa', (NOW() AT TIME ZONE 'UTC') + INTERVAL '60 seconds')`,
      );
      await backend.db.query(
        `INSERT INTO device_grants (id, device_code_hash, user_code, device_name, expires_at) VALUES
          ('grant-a', 'a', 'AAAA-AAAA', 'x', (NOW() AT TIME ZONE 'UTC') - INTERVAL '1 second'),
          ('grant-b', 'b', 'BBBB-BBBB', 'y', (NOW() AT TIME ZONE 'UTC') + INTERVAL '60 seconds')`,
      );
      await backend.db.query("INSERT INTO invites (id, token_hash, user_id, expires_at) VALUES ('stale-invite-id', 'stale-invite', $1, (NOW() AT TIME ZONE 'UTC') - INTERVAL '10 days')", [user.id]);
      await backend.db.query(
        `INSERT INTO device_tokens (id, user_id, name, token_hash, revoked_at) VALUES
          ('gone-id', $1, 'gone', 't1', (NOW() AT TIME ZONE 'UTC') - INTERVAL '100 days'),
          ('recently-revoked-id', $1, 'recently revoked', 't2', (NOW() AT TIME ZONE 'UTC') - INTERVAL '1 day'),
          ('active-id', $1, 'active', 't3', NULL)`,
        [me.id],
      );

      await server.purgeExpired();

      expect((await backend.db.query<{ id: string }>('SELECT id FROM sessions')).map((s) => s.id)).not.toContain('expired-session');
      expect(await backend.db.count('sessions')).toBe(1); // the admin's own, still valid
      expect((await backend.db.query<{ id: string }>('SELECT id FROM auth_challenges')).map((c) => c.id)).toEqual(['live-challenge']);
      expect((await backend.db.query<{ user_code: string }>('SELECT user_code FROM device_grants')).map((g) => g.user_code)).toEqual(['BBBB-BBBB']);
      expect(await backend.db.query("SELECT * FROM invites WHERE token_hash = 'stale-invite'")).toEqual([]);
      expect(await backend.db.count('invites')).toBe(1); // the fresh one created above
      expect((await backend.db.query<{ name: string }>('SELECT name FROM device_tokens ORDER BY name ASC')).map((t) => t.name)).toEqual(['active', 'recently revoked']);
    });
  });

  describe('account pages', () => {
    it('are served with a strict policy, are not shadowed by the web app, and carry no inline script', async () => {
      const guest = new TestClient(url);
      for (const route of ['/login', '/setup', '/enroll?token=abc', '/device?code=ABCD-EFGH', '/account']) {
        const res = await guest.fetch(route);
        expect(res.status, route).toBe(200);
        expect(res.headers.get('content-type')).toMatch(/text\/html/);
        expect(res.headers.get('content-security-policy')).toContain("script-src 'self'");
        expect(res.headers.get('content-security-policy')).toContain("frame-ancestors 'none'");
        expect(res.headers.get('referrer-policy')).toBe('no-referrer');
        expect(res.headers.get('cache-control')).toBe('no-store');
        const html = await res.text();
        expect(html).toContain('/account-assets/account.js');
        expect(html).not.toMatch(/<script(?![^>]*\bsrc=)[^>]*>/); // every script is an external file
      }
      const script = await guest.fetch('/account-assets/account.js');
      expect(script.headers.get('content-type')).toMatch(/javascript/);
      expect(await script.text()).toContain('startAuthentication');
      expect((await guest.fetch('/account-assets/account.css')).headers.get('content-type')).toMatch(/text\/css/);
      const webauthn = await guest.fetch('/account-assets/webauthn.js');
      expect(webauthn.status).toBe(200);
      expect(await webauthn.text()).toContain('startRegistration');
      // The authenticator step draws its QR code from this script (the CSP allows no third-party one).
      const qr = await guest.fetch('/account-assets/qrcode.js');
      expect(qr.status).toBe(200);
      expect(qr.headers.get('content-type')).toMatch(/javascript/);
      expect(await qr.text()).toContain('getModuleCount');
      expect((await guest.fetch('/account-assets/secret.txt')).status).toBe(404);
      expect((await guest.fetch('/account-assets/..%2Fpackage.json')).status).toBe(404);
    });
  });
}
