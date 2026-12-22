import { afterAll, describe, expect, it } from 'vitest';
import { createRustBackend } from './rustBackend.js';

describe('the Rust conformance backend', () => {
  const backend = createRustBackend();
  afterAll(() => backend.close());

  it('starts beatseam-server and serves health with the hardening headers', async () => {
    const server = await backend.start({ libraryRoot: process.cwd() });
    try {
      const response = await fetch(`${server.url}/api/v1/health`);
      expect(response.status).toBe(200);
      expect(await response.json()).toEqual({ status: 'ok', database: 'up' });
      expect(response.headers.get('x-beatseam-api-versions')).toBe('1');
      expect(response.headers.get('x-content-type-options')).toBe('nosniff');
      expect(response.headers.get('x-frame-options')).toBe('DENY');
      expect(response.headers.get('referrer-policy')).toBe('no-referrer');
      expect(response.headers.get('x-powered-by')).toBeNull();
    } finally {
      await server.close();
    }
  });

  it('keeps every running server on the shared TestClock', async () => {
    const first = await backend.start({ libraryRoot: process.cwd() });
    const second = await backend.start({ libraryRoot: process.cwd() });
    try {
      const readClock = async (url: string) => ((await (await fetch(`${url}/__test/clock`)).json()) as { nowMs: number }).nowMs;
      const before = backend.clock.now();
      expect(await readClock(first.url)).toBe(before);
      expect(await readClock(second.url)).toBe(before);
      await backend.clock.advance();
      expect(await readClock(first.url)).toBe(before + 30_000);
      expect(await readClock(second.url)).toBe(before + 30_000);
    } finally {
      await first.close();
      await second.close();
    }
  });
});
