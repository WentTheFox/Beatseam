import type { ConformanceDb } from './db.js';
import type { TestClock } from './clock.js';

export interface StartOptions {
  /** Directory mounted as the library root (containing `Music/`, `Lyrics/`, ...). */
  libraryRoot: string;
  /** Environment overrides for this server instance. */
  env?: Record<string, string>;
  /** TS-only transitional legacy routes; hosts that don't implement them omit this. */
  legacy?: boolean;
  /** Directory of a built web app to serve. */
  webDist?: string;
  /** Basenames whose audio analysis should fail (test hook), with the message `analysis failed (test hook)`. */
  failAnalysis?: string[];
}

export interface ConformanceServer {
  readonly url: string;
  close(): Promise<void>;
  /** Run a full library scan and wait for its jobs to settle. */
  scan(): Promise<void>;
  /** Wait for any already-triggered scan/queue work to settle. */
  waitForScan(): Promise<void>;
  /** Compact the sync change history; returns how many rows were removed. */
  compactSync(): Promise<number>;
  /** Run the auth housekeeping purge. */
  purgeExpired(): Promise<void>;
  /** The generated first-run setup token, when one was generated (not configured). */
  generatedSetupToken(): Promise<string | undefined>;
}

export interface ConformanceBackend {
  readonly name: string;
  readonly db: ConformanceDb;
  readonly clock: TestClock;
  start(options: StartOptions): Promise<ConformanceServer>;
  close(): Promise<void>;
}
