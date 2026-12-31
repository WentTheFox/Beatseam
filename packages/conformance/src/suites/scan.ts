import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { encodeTrackKey, type Page, type ScanFailureDto, type ScanJobDto, type ScanStatusDto } from '@beatseam/api';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ConformanceBackend, ConformanceServer } from '../backend.js';
import { setUpAdmin, TestClient } from '../client.js';

export function defineScanConformance(backend: ConformanceBackend): void {
  let server: ConformanceServer;
  let base: string;
  let client: TestClient;
  const get = (p: string) => client.fetch(p);
  const json = async <T>(p: string): Promise<T> => (await get(p)).json() as Promise<T>;

  beforeAll(async () => {
    base = await mkdtemp(path.join(tmpdir(), 'beatseam-scanapi-'));
    await mkdir(path.join(base, 'Music'));
    for (const name of ['good.mp3', 'bad.mp3']) {
      execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=1', path.join(base, 'Music', name)]);
    }
    server = await backend.start({
      libraryRoot: base,
      env: { BEATSEAM_SCAN_BACKOFF_MS: '0', BEATSEAM_SCAN_WORKERS: '2' },
      failAnalysis: ['bad.mp3'],
    });
    await backend.db.reset();
    client = (await setUpAdmin(server.url, backend.clock)).client;
    await server.scan();
  }, 60_000);

  afterAll(async () => {
    await server.close();
    await backend.close();
    await rm(base, { recursive: true, force: true });
  });

  describe('scan observability API', () => {
    it('reports queue counts and worker stats', async () => {
      const status = await json<ScanStatusDto>('/api/v1/scan');
      expect(status.running).toBe(false);
      expect(status.jobs).toEqual({ pending: 0, retrying: 0, running: 0, done: 1, skipped: 1 });
      expect(status.last).toMatchObject({ roots: 1, tracks: 2, queued: 2, jobs: { done: 1, skipped: 1 } });
      expect(status.workers).toMatchObject({ workers: 2, succeeded: 1, failedAttempts: 3, skipped: 1, inFlight: 0 });
    });

    it('lists the skipped (hopeless) tracks with why', async () => {
      const page = await json<Page<ScanJobDto>>('/api/v1/scan/jobs');
      expect(page.items).toEqual([
        expect.objectContaining({
          trackId: encodeTrackKey('Music:bad.mp3'),
          relativePath: 'bad.mp3',
          state: 'SKIPPED',
          attempts: 3,
          lastErrorStage: 'analysis',
          lastError: 'analysis failed (test hook)',
        }),
      ]);
      expect((await json<Page<ScanJobDto>>('/api/v1/scan/jobs?state=DONE')).items.map((j) => j.relativePath)).toEqual(['good.mp3']);
      expect((await get('/api/v1/scan/jobs?state=NOPE')).status).toBe(400);
    });

    it('lists every failed attempt, newest first, optionally for one track', async () => {
      const failures = await json<ScanFailureDto[]>('/api/v1/scan/failures');
      expect(failures.map((f) => [f.relativePath, f.stage, f.attempt, f.willRetry])).toEqual([
        ['bad.mp3', 'analysis', 3, false],
        ['bad.mp3', 'analysis', 2, true],
        ['bad.mp3', 'analysis', 1, true],
      ]);
      expect(await json<ScanFailureDto[]>(`/api/v1/scan/failures?trackId=${encodeTrackKey('Music:good.mp3')}`)).toEqual([]);
      expect((await get('/api/v1/scan/failures?trackId=!!!')).status).toBe(400);
    });

    it('retries skipped tracks on request', async () => {
      const res = await client.fetch(`/api/v1/scan/retry?trackId=${encodeTrackKey('Music:bad.mp3')}`, { method: 'POST' });
      expect(await res.json()).toEqual({ requeued: 1 });
      await server.waitForScan();
      // Still hopeless, so it burns another full set of attempts and lands back in SKIPPED.
      expect((await json<ScanStatusDto>('/api/v1/scan')).jobs.skipped).toBe(1);
      expect((await json<ScanFailureDto[]>('/api/v1/scan/failures')).length).toBe(6);
    });
  });

  describe('scan events', () => {
    it('streams a "changed" event when a scan starts, so the admin page needn\'t poll', async () => {
      const controller = new AbortController();
      const res = await client.fetch('/api/v1/scan/events', { signal: controller.signal });
      expect(res.status).toBe(200);
      expect(res.headers.get('content-type')).toMatch(/text\/event-stream/);
      const reader = res.body!.getReader();
      void server.scan();
      let received = '';
      const decoder = new TextDecoder();
      while (!received.includes('event: changed')) {
        const { value, done } = await reader.read();
        if (done) break;
        received += decoder.decode(value);
      }
      controller.abort();
      expect(received).toContain('event: changed');
    });

    it('is for admins only', async () => {
      expect((await new TestClient(client.baseUrl).fetch('/api/v1/scan/events')).status).toBe(401);
    });
  });
}
