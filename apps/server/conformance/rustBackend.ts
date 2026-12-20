import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import pg from 'pg';
import { ConformanceDb, TOTP_WINDOW_MS, type ConformanceBackend, type ConformanceServer, type StartOptions, type TestClock } from '@beatseam/conformance';
import { TEST_DATABASE_URL } from '../test/testDatabase.js';

const dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(dirname, '../../..');
const crateDir = path.join(repoRoot, 'crates/beatseam-server');

function serverBinary(): string {
  if (process.env.BEATSEAM_SERVER_BIN) return process.env.BEATSEAM_SERVER_BIN;
  const exe = process.platform === 'win32' ? 'beatseam-server.exe' : 'beatseam-server';
  return path.join(repoRoot, 'target', 'debug', exe);
}

/** A stable valid APP_KEY for the Laravel framework layer (the Beatseam auth crypto has its own BEATSEAM_SECRET_KEY). */
const APP_KEY = `base64:${Buffer.alloc(32, 7).toString('base64')}`;

interface Running {
  url: string;
  clockMs: number;
}

async function postTestHook(server: Running, hook: string, body?: unknown): Promise<unknown> {
  const response = await fetch(`${server.url}/__test/${hook}`, {
    method: 'POST',
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`POST /__test/${hook} -> ${response.status}: ${await response.text()}`);
  const text = await response.text();
  return text.length > 0 ? (JSON.parse(text) as unknown) : undefined;
}

async function getTestHook(server: Running, hook: string): Promise<unknown> {
  const response = await fetch(`${server.url}/__test/${hook}`);
  if (!response.ok) throw new Error(`GET /__test/${hook} -> ${response.status}: ${await response.text()}`);
  return (await response.json()) as unknown;
}

/** Spawns a beatseam-server built with `--features test-hooks` for the conformance suites. */
export function createRustBackend(): ConformanceBackend {
  const pool = new pg.Pool({ connectionString: TEST_DATABASE_URL });
  const db = new ConformanceDb(pool);
  let nowMs = Date.now();
  const servers = new Set<Running>();

  const setClock = async (server: Running, ms: number): Promise<void> => {
    await postTestHook(server, 'clock', { nowMs: ms });
    server.clockMs = ms;
  };

  const clock: TestClock = {
    now: () => nowMs,
    advance: async (windows = 1) => {
      nowMs += windows * TOTP_WINDOW_MS;
      await Promise.all([...servers].map((server) => setClock(server, nowMs)));
    },
  };

  const start = async (options: StartOptions): Promise<ConformanceServer> => {
    const binary = serverBinary();
    if (!existsSync(binary)) {
      throw new Error(`beatseam-server binary not found at ${binary}; build it with: cargo build -p beatseam-server --features test-hooks`);
    }
    const dataDir = options.env?.BEATSEAM_DATA_DIR ?? (await mkdtemp(path.join(tmpdir(), 'beatseam-data-')));
    const ownsDataDir = options.env?.BEATSEAM_DATA_DIR === undefined;
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      APP_ENV: 'production',
      APP_DEBUG: 'false',
      APP_KEY,
      APP_BASE_PATH: crateDir,
      SERVER_HOST: '127.0.0.1',
      SERVER_PORT: '0',
      SERVER_SHUTDOWN_TIMEOUT: '1',
      DATABASE_URL: TEST_DATABASE_URL,
      BEATSEAM_SETUP_TOKEN: 'none',
      BEATSEAM_LIBRARY_ROOT: options.libraryRoot,
      BEATSEAM_SCAN_ON_START: 'false',
      BEATSEAM_DATA_DIR: dataDir,
      BEATSEAM_AUTH_RATE_LIMIT: '1000',
      BEATSEAM_DEVICE_WAIT_MS: '1500',
      BEATSEAM_SCAN_BACKOFF_MS: '0',
      BEATSEAM_TEST_FAIL_ANALYSIS: (options.failAnalysis ?? []).join(','),
      ...options.env,
    };
    delete env.BEATSEAM_ORIGIN;
    if (options.webDist) env.BEATSEAM_WEB_DIST = options.webDist;

    const child = spawn(binary, [], { cwd: crateDir, env, stdio: ['ignore', 'pipe', 'pipe'] });
    const recent: string[] = [];
    const remember = (line: string) => {
      recent.push(line);
      if (recent.length > 40) recent.shift();
    };

    const url = await new Promise<string>((resolve, reject) => {
      let settled = false;
      const out = createInterface({ input: child.stdout! });
      const err = createInterface({ input: child.stderr! });
      const onLine = (line: string) => {
        remember(line);
        const match = /Server running at `http:\/\/127\.0\.0\.1:(\d+)`/.exec(line);
        if (match && !settled) {
          settled = true;
          resolve(`http://127.0.0.1:${match[1]}`);
        }
      };
      out.on('line', onLine);
      err.on('line', onLine);
      child.once('error', (error) => {
        if (settled) return;
        settled = true;
        reject(error);
      });
      child.once('exit', (code, signal) => {
        if (settled) return;
        settled = true;
        reject(new Error(`beatseam-server exited before listening (code ${code}, signal ${signal}):\n${recent.join('\n')}`));
      });
    });

    const server: Running = { url, clockMs: 0 };
    const pendingScans = new Set<Promise<unknown>>();
    const kill = async () => {
      await Promise.allSettled([...pendingScans]);
      if (child.exitCode !== null) return;
      const exited = once(child, 'exit');
      child.kill();
      await exited;
    };

    try {
      await setClock(server, nowMs);
    } catch (error) {
      await kill();
      if (ownsDataDir) await rm(dataDir, { recursive: true, force: true });
      throw error;
    }
    servers.add(server);

    let closed = false;
    return {
      url,
      close: async () => {
        if (closed) return;
        closed = true;
        servers.delete(server);
        await kill();
        if (ownsDataDir) await rm(dataDir, { recursive: true, force: true });
      },
      scan: async () => {
        const pending = postTestHook(server, 'scan');
        pendingScans.add(pending);
        void pending.catch(() => undefined);
        try {
          await pending;
        } finally {
          pendingScans.delete(pending);
        }
      },
      waitForScan: async () => {
        await postTestHook(server, 'wait-for-scan');
      },
      compactSync: async () => {
        const result = (await postTestHook(server, 'compact-sync')) as { removed: number };
        return result.removed;
      },
      purgeExpired: async () => {
        await postTestHook(server, 'purge-expired');
      },
      generatedSetupToken: async () => {
        const result = (await getTestHook(server, 'setup-token')) as { token: string | null };
        return result.token ?? undefined;
      },
    };
  };

  return {
    name: 'rust',
    db,
    clock,
    start,
    close: async () => {
      for (const server of [...servers]) servers.delete(server);
      await pool.end();
    },
  };
}
