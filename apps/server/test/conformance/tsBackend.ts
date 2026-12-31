import path from 'node:path';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import pg from 'pg';
import type { INestApplication } from '@nestjs/common';
import type { NestExpressApplication } from '@nestjs/platform-express';
import { Test } from '@nestjs/testing';
import { AppModule } from '../../src/app.module.js';
import { CLOCK, AuthService } from '../../src/auth/auth.service.js';
import { configureHttp } from '../../src/http.js';
import { mountLegacyRoutes } from '../../src/legacy.js';
import { mountWebApp } from '../../src/web.js';
import { ScanWorkers } from '../../src/scanner/scanWorkers.js';
import { ScannerService } from '../../src/scanner/scanner.service.js';
import { ANALYZE_FILE } from '../../src/scanner/tokens.js';
import { SyncService } from '../../src/sync/sync.service.js';
import { ConformanceDb, TOTP_WINDOW_MS, type ConformanceBackend, type ConformanceServer, type StartOptions, type TestClock } from '@beatseam/conformance';
import { realAnalyze } from '../scanStack.js';
import { TEST_DATABASE_URL } from '../testDatabase.js';

const TOUCHED_ENV = [
  'BEATSEAM_ORIGIN',
  'BEATSEAM_SETUP_TOKEN',
  'DATABASE_URL',
  'BEATSEAM_LIBRARY_ROOT',
  'BEATSEAM_SCAN_ON_START',
  'BEATSEAM_DATA_DIR',
  'BEATSEAM_AUTH_RATE_LIMIT',
  'BEATSEAM_DEVICE_WAIT_MS',
  'BEATSEAM_SCAN_BACKOFF_MS',
  'BEATSEAM_SCAN_WORKERS',
  'BEATSEAM_LYRICS_ROOTS',
] as const;

/** The TS server implementation of the conformance hooks: an in-process Nest app with an injectable clock. */
export function createTsBackend(): ConformanceBackend {
  const pool = new pg.Pool({ connectionString: TEST_DATABASE_URL });
  const db = new ConformanceDb(pool);
  let nowMs = Date.now();
  const apps = new Set<{ app: INestApplication; restoreEnv: () => void }>();

  const clock: TestClock = {
    now: () => nowMs,
    advance: async (windows = 1) => {
      nowMs += windows * TOTP_WINDOW_MS;
    },
  };

  const start = async (options: StartOptions): Promise<ConformanceServer> => {
    const keys = new Set<string>([...TOUCHED_ENV, ...Object.keys(options.env ?? {})]);
    const saved = new Map<string, string | undefined>();
    for (const key of keys) saved.set(key, process.env[key]);
    const restoreEnv = () => {
      for (const [key, value] of saved) {
        if (value === undefined) delete process.env[key];
        else process.env[key] = value;
      }
    };
    // The defaults below mirror the ones the old per-file suites set up. The env snapshot is
    // restored when this instance closes, so an extra server (different rate limit, setup token,
    // ...) doesn't leak into the default one.
    const dataDir = options.env?.BEATSEAM_DATA_DIR ?? await mkdtemp(path.join(tmpdir(), 'beatseam-data-'));
    const ownsDataDir = options.env?.BEATSEAM_DATA_DIR === undefined;
    delete process.env.BEATSEAM_ORIGIN;
    process.env.BEATSEAM_SETUP_TOKEN = 'none';
    Object.assign(process.env, {
      DATABASE_URL: TEST_DATABASE_URL,
      BEATSEAM_LIBRARY_ROOT: options.libraryRoot,
      BEATSEAM_SCAN_ON_START: 'false',
      BEATSEAM_DATA_DIR: dataDir,
      BEATSEAM_AUTH_RATE_LIMIT: '1000',
      BEATSEAM_DEVICE_WAIT_MS: '1500',
      BEATSEAM_SCAN_BACKOFF_MS: '0',
      ...options.env,
    });

    const failing = new Set(options.failAnalysis ?? []);
    const moduleRef = await Test.createTestingModule({ imports: [AppModule] })
      .overrideProvider(CLOCK)
      .useValue(clock.now)
      .overrideProvider(ANALYZE_FILE)
      .useValue(async (absolutePath: string) => {
        if (failing.has(path.basename(absolutePath))) throw new Error('analysis failed (test hook)');
        return realAnalyze(absolutePath);
      })
      .compile();
    const app = moduleRef.createNestApplication<NestExpressApplication>();
    configureHttp(app);
    if (options.legacy) mountLegacyRoutes(app, { libraryRoot: options.libraryRoot, lyricsRootIds: new Set() });
    if (options.webDist) mountWebApp(app, options.webDist);
    await app.init();
    await app.listen(0);
    const url = (await app.getUrl()).replace('[::1]', 'localhost');
    const entry = { app, restoreEnv };
    apps.add(entry);

    return {
      url,
      close: async () => {
        if (!apps.delete(entry)) return;
        await app.close();
        restoreEnv();
        if (ownsDataDir) await rm(dataDir, { recursive: true, force: true });
      },
      scan: async () => {
        await app.get(ScannerService).scanAll();
      },
      waitForScan: async () => {
        await app.get(ScanWorkers).waitUntilSettled();
      },
      compactSync: async () => app.get(SyncService).compact(),
      purgeExpired: async () => {
        await app.get(AuthService).purgeExpired();
      },
      generatedSetupToken: async () => app.get(AuthService).generatedSetupToken,
    };
  };

  return {
    name: 'ts',
    db,
    clock,
    start,
    close: async () => {
      // Suites close their own servers; this is the safety net if one forgot.
      for (const entry of [...apps]) {
        apps.delete(entry);
        await entry.app.close();
        entry.restoreEnv();
      }
      await pool.end();
    },
  };
}
