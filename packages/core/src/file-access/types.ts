import type { ParsedLyrics } from '../lyrics/lrc';
/**
 * Opaque handle to a file inside a user-granted root directory.
 * Shape is intentionally minimal - platform adapters attach whatever
 * native handle/URI they need internally and expose only this surface.
 */
export interface FileRef {
  /** Stable within a root grant; used as the identity key for library/analysis rows. */
  id: string;
  name: string;
  /** Path relative to the root directory that was granted, for display and m3u8 resolution. */
  relativePath: string;
  sizeBytes: number;
  lastModifiedMs: number;
}

export interface DirectoryEntry {
  type: 'file' | 'directory';
  name: string;
  /** Path relative to the granted root; pass to listDirectory/readFile* to descend or read. */
  relativePath: string;
  /** Present when type is 'file'. */
  file?: FileRef;
}

/**
 * One user-granted root (a folder the user picked, which may contain
 * playlists and audio in any nested structure).
 */
export interface GrantedRoot {
  id: string;
  displayName: string;
  /**
   * Defaults to 'library' when absent (older stored roots, and every
   * adapter/root that predates this field). 'lyrics' marks a root granted
   * purely to hold .lrc files via requestRoot('lyrics') - refresh() must
   * never scan one of these for playlists/tracks, so picking an independent
   * lyrics folder via a real OS directory picker doesn't leave a phantom
   * empty "library" entry behind (the exact problem that used to force
   * picking a lyrics folder as a subfolder of an already-granted music root
   * instead - see addLyricsFolder in apps/web/src/App.tsx).
   */
  kind?: 'library' | 'lyrics';
  /**
   * Defaults to true when absent. False for a root the user can't actually
   * remove - currently just the self-hosted server's operator-mounted roots
   * (server mode's revokeRoot() is a permanent no-op there: the
   * volume mount is what grants it, so removing it from the UI would either
   * do nothing or, worse, look like it worked while the folder reappears on
   * the next refresh). Lets the UI hide/disable the remove control instead
   * of offering an action that can't do what it says.
   */
  removable?: boolean;
}

/**
 * The single, centralized point of contact for touching a user's files on
 * every platform (web, Android, Windows, and the self-hosted server) -
 * every concrete adapter (fileAccess.ts, fileAccess.android.ts,
 * fileAccess.windows.ts, serverFileAccess.ts) implements exactly this
 * surface and nothing more.
 *
 * Read-only apart from one deliberate exception - writeFileText, added for
 * playlist-from-folder generation (see createPlaylistFromFolder) - rather
 * than the fully read-only contract this interface used to have. Each
 * adapter's underlying permission request was originally scoped to match a
 * read-only posture: fileAccess.android.ts's old (pre-MANAGE_EXTERNAL_STORAGE)
 * SAF grant used to mask out FLAG_GRANT_WRITE_URI_PERMISSION
 * (patches/react-native-scoped-storage.patch, still relevant to
 * fileAccess.windows.ts, which still uses that library) even though the OS
 * grants read+write by default, and fileAccess.ts's showDirectoryPicker
 * still requests `{ mode: 'read' }` up front - write access there is
 * requested lazily, only when writeFileText is actually called (see
 * getRootOrThrow's 'readwrite' mode there), rather than widening every
 * root's grant just because one feature occasionally needs to write.
 * Android's current adapter needs no such lazy upgrade: MANAGE_EXTERNAL_STORAGE
 * is an all-or-nothing read+write grant for the whole of external storage,
 * so there's no separate write permission to request.
 * fileAccess.windows.ts and serverFileAccess.ts don't support writing -
 * see CLAUDE.md's housekeeping TODO - and throw a clear error rather than
 * silently no-op.
 */
export interface FileAccessCallOptions {
  /**
   * Default true. When false, this call must never prompt the user (no
   * requestPermission()-equivalent) - it's running from idle/background
   * scheduling rather than a real user gesture, and browsers reject (throw)
   * an attempt to prompt outside one. Adapters with no such permission
   * model (Android, Windows, the self-hosted server backend) ignore this
   * entirely - only the web adapter's showDirectoryPicker-backed grants
   * have teeth here. See createBackgroundFileAccess.
   */
  allowPrompt?: boolean;
}

/** Thrown instead of prompting when a call is marked allowPrompt: false and the underlying grant needs re-confirming - see FileAccessCallOptions. */
export class FileAccessPermissionPendingError extends Error {
  constructor(rootDisplayName: string) {
    super(`Read permission for "${rootDisplayName}" needs to be re-granted, but this call isn't allowed to prompt for it.`);
    this.name = 'FileAccessPermissionPendingError';
  }
}

export interface FileAccess {
  /** Prompts the platform's directory picker and persists the grant. `kind` (default 'library') is stored on the resulting GrantedRoot - see its doc. */
  requestRoot(kind?: 'library' | 'lyrics'): Promise<GrantedRoot | null>;
  /** Roots granted in a previous session, restored without re-prompting. */
  listGrantedRoots(): Promise<GrantedRoot[]>;
  revokeRoot(rootId: string): Promise<void>;

  /** Lists one level (immediate children only) of a directory; callers recurse via walkDirectory. */
  listDirectory(rootId: string, relativePath?: string, opts?: FileAccessCallOptions): Promise<DirectoryEntry[]>;

  readFileBytes(ref: FileRef, opts?: FileAccessCallOptions): Promise<ArrayBuffer>;
  readFileText(ref: FileRef, opts?: FileAccessCallOptions): Promise<string>;

  /**
   * When present, an absolute, same-origin HTTP(S) URL the file's bytes can
   * be fetched from with Range support - used by ensureTrackMetadata to
   * read only the small header/footer chunks tag parsing needs (via
   * readTagsFromUrl) instead of a full readFileBytes download. No current
   * client adapter has such a URL to give (server mode syncs tags instead);
   * ensureTrackMetadata falls back to readFileBytes. Optional per call, so a
   * wrapping adapter can return undefined for a backend without one.
   */
  getStreamUrl?(ref: FileRef): string | undefined;

  /**
   * When present, hands over a track's lyrics ready-made instead of leaving the caller to find and parse
   * .lrc files - the server-backed source, where the server already matched and parsed them. Resolves
   * `undefined` when this source has no say (the caller then does it the file way), `null` for "no lyrics".
   */
  loadLyrics?(trackFileId: string): Promise<ParsedLyrics | null | undefined>;

  /**
   * When present, a real content hash for `ref` computed WITHOUT the
   * caller having to download the file - see @beatseam/core's
   * TrackMetadata.contentHash and ensureTrackMetadata's forceRefresh doc,
   * which is what this exists for. apps/server's own adapter implements it
   * (it hashes its local copy); the client adapters read the bytes and hash
   * those instead. Same optional-per-call shape as getStreamUrl.
   */
  getContentHash?(ref: FileRef): Promise<string | null>;

  /**
   * Creates (or overwrites) a text file at `relativePath` under `rootId` -
   * the one write operation this interface exposes, added specifically for
   * playlist-from-folder generation (see createPlaylistFromFolder). The
   * parent directory must already exist; this does not create missing
   * intermediate directories (every current call site writes into a
   * folder it just finished walking, so that's never needed in practice).
   * Throws on platforms/adapters that don't support writing yet
   * (fileAccess.windows.ts, serverFileAccess.ts) - see this interface's
   * own doc comment.
   */
  writeFileText(rootId: string, relativePath: string, contents: string): Promise<void>;
}
