/** Mutable test clock. `now()` is synchronous for TOTP code generation; `advance()` updates every running server. */
export interface TestClock {
  now(): number;
  /** Opens `windows` fresh 30-second TOTP windows (default: one). */
  advance(windows?: number): Promise<void>;
}

export const TOTP_WINDOW_MS = 30_000;
