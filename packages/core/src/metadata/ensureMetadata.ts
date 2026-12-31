import type { FileAccess, FileRef } from '../file-access/types';
import type { LibraryStore } from '../library-store/types';
import { hashBytes } from './contentHash';
import type { CoverArtResizer } from './coverArtResizer';
import { DURATION_PREFIX_BYTES, durationPrefixBytesNeeded, parseDurationSeconds } from './parseDuration';
import { readTags, readTagsFromUrl } from './readTags';
import type { CoverArtBytes, TrackMetadata } from './types';

/** Bumped whenever readTags' behavior changes, so already-scanned files get re-read instead of keeping a stale result forever - same role as ANALYSIS_ALGORITHM_VERSION. (v2: also extracts cover art. v3: downscales/cuts off oversized art instead of storing it verbatim - a bump here is what gets already-v2-scanned tracks' oversized art reprocessed, not just newly-scanned ones. v4: contentHash. v5: durationSeconds. v6: durationSeconds for MP3s whose ID3 tag outgrows the default duration prefix, which had stored null.) */
export const METADATA_PARSER_VERSION = 6;

/** Cover art is only ever displayed at small thumbnail sizes - shrink it toward this before storing. */
export const COVER_ART_MAX_DIMENSION_PX = 300;

/**
 * Hard fallback for any track a CoverArtResizer isn't available for, or
 * doesn't manage to shrink enough: some embedded art is a needlessly
 * full-resolution scan (a real one seen in testing: ~1MB raw) despite only
 * ever being displayed at a small thumbnail size - drop it entirely rather
 * than let a handful of oversized outliers dominate the library's storage
 * footprint. A file over this simply gets no stored art, same as one with
 * none.
 */
const MAX_COVER_ART_BYTES = 500_000;

/**
 * Fetches up to `maxBytes` from the start of `url` via a Range request -
 * used to get parseDurationSeconds a prefix without downloading the whole
 * file, on the same streamUrl path that already avoids that for tag
 * parsing (see ensureTrackMetadata). apps/server's static file mount
 * already honors Range (see its own doc comment), so this is a real
 * partial transfer there, not a full download truncated client-side -
 * but this slices the response regardless, in case some other
 * FileAccess.getStreamUrl source ever doesn't honor Range and returns
 * the whole body instead.
 */
async function fetchPrefix(url: string, maxBytes: number): Promise<Uint8Array | null> {
  try {
    const res = await fetch(url, { headers: { Range: `bytes=0-${maxBytes - 1}` } });
    if (!res.ok && res.status !== 206) return null;
    const buffer = await res.arrayBuffer();
    const bytes = new Uint8Array(buffer);
    return bytes.length > maxBytes ? bytes.subarray(0, maxBytes) : bytes;
  } catch {
    return null;
  }
}

/** True if a stored TrackMetadata can still be trusted for the given file - see TrackMetadata's field docs and isAnalysisFresh (the same pattern, for analysis results). */
export function isMetadataFresh(
  existing: TrackMetadata | null,
  ref: Pick<FileRef, 'sizeBytes' | 'lastModifiedMs'>,
): existing is TrackMetadata {
  return (
    existing !== null &&
    existing.sizeBytes === ref.sizeBytes &&
    existing.lastModifiedMs === ref.lastModifiedMs &&
    existing.parserVersion === METADATA_PARSER_VERSION
  );
}

/**
 * Weaker than isMetadataFresh - doesn't need the file's current
 * size/mtime, just whether the metadata came from the current parser
 * version. useTrackMetadata displays a result immediately even when it's
 * from an older version (so title/artist don't regress to the filename
 * while a background rescan is still catching up to this track), so UI
 * code gating some OTHER lazy fetch on "metadata is confirmed current"
 * (see useCoverArt) needs this instead of a plain null check - the
 * stale-but-non-null case is exactly when that other fetch would race
 * ahead of the rescan and never retry.
 */
export function isMetadataCurrent(metadata: TrackMetadata | null): boolean {
  return metadata?.parserVersion === METADATA_PARSER_VERSION;
}

/**
 * Downscales art via the given resizer when it's larger than
 * COVER_ART_MAX_DIMENSION_PX (the resizer itself also treats "already
 * small enough" as a no-op, returning null - this only calls it at all to
 * avoid the overhead when the size cutoff alone will pass it through
 * untouched anyway), falls back to the raw bytes if there's no resizer or
 * it declines, and finally drops anything still over MAX_COVER_ART_BYTES.
 * Returns raw bytes, not an encoded string - it's up to each LibraryStore
 * adapter how to persist/serve them (see LibraryStore.putCoverArt's doc).
 */
async function resolveCoverArt(
  coverArt: CoverArtBytes | null,
  resizer: CoverArtResizer | undefined,
): Promise<CoverArtBytes | null> {
  if (!coverArt) return null;
  let { mimeType, data } = coverArt;
  if (resizer && data.length > MAX_COVER_ART_BYTES) {
    const resized = await resizer.resize(data, mimeType, COVER_ART_MAX_DIMENSION_PX);
    if (resized) {
      mimeType = resized.mimeType;
      data = resized.bytes;
    }
  }
  if (data.length > MAX_COVER_ART_BYTES) return null;
  return { mimeType, data };
}

/**
 * Two independent scanLibraryMetadata passes over overlapping tracks (e.g.
 * refresh()'s own background pass and a Rescan's onRescanned-triggered one
 * - both fire-and-forget, both idle-chunked, both non-forced - see
 * apps/web/src/App.tsx's refresh() and useLibraryRootActions' rescan()) can
 * land on the same fileId at roughly the same time, especially right after
 * a METADATA_PARSER_VERSION bump makes a real library's entire backlog
 * "not fresh" at once instead of the usual no-op. Without this, both calls
 * would independently read/parse/hash the same file concurrently - real,
 * observed on a large self-hosted library (two notification rows advancing
 * in lockstep over the same tracks). Keyed by fileId only (not by
 * forceRefresh) - a concurrent forceRefresh call joining an in-flight
 * non-forced read still gets a genuinely fresh result, since the in-flight
 * read only exists because a real read was already underway.
 */
const inFlightReads = new Map<string, Promise<TrackMetadata>>();

/**
 * Returns the track's cached metadata if still fresh (isMetadataFresh),
 * otherwise reads the file's bytes, parses whatever tags it has (a file
 * with none still gets a stored result - null title/album, empty artists -
 * so callers can tell "scanned, no tags" apart from "not scanned yet"
 * without re-reading the file every time), and persists it.
 *
 * `resizer`, when given, downscales oversized embedded art before storing
 * it - see resolveCoverArt.
 *
 * `forceRefresh`, when true, skips the isMetadataFresh short-circuit and
 * always re-reads/re-parses/re-hashes - the only way to catch a file whose
 * content changed but whose size and mtime happen not to (see
 * TrackMetadata.contentHash's doc for why that can't be detected any
 * cheaper than this). Not used by the passive background scan
 * (scanLibraryMetadata) - only a caller with an explicit, user-initiated
 * reason to suspect this exact file changed should set it, since it means
 * a real read regardless of what the cheap sizeBytes/lastModifiedMs check
 * would have said.
 *
 * Deliberately synchronous (not `async`) up to the in-flight check/set - see
 * inFlightReads' doc. Everything past that point runs inside
 * ensureTrackMetadataUncached, awaited by whichever caller's `.get()` missed.
 */
export function ensureTrackMetadata(
  store: LibraryStore,
  fileAccess: FileAccess,
  ref: FileRef,
  resizer?: CoverArtResizer,
  options?: { forceRefresh?: boolean },
): Promise<TrackMetadata> {
  const inFlight = inFlightReads.get(ref.id);
  if (inFlight) return inFlight;
  const promise = ensureTrackMetadataUncached(store, fileAccess, ref, resizer, options).finally(() => {
    inFlightReads.delete(ref.id);
  });
  inFlightReads.set(ref.id, promise);
  return promise;
}

async function ensureTrackMetadataUncached(
  store: LibraryStore,
  fileAccess: FileAccess,
  ref: FileRef,
  resizer?: CoverArtResizer,
  options?: { forceRefresh?: boolean },
): Promise<TrackMetadata> {
  const existing = await store.getMetadata(ref.id);
  if (!options?.forceRefresh && isMetadataFresh(existing, ref)) {
    return existing;
  }
  // Prefer a ranged HTTP read over the file's full bytes when the adapter
  // can give us one - see FileAccess.getStreamUrl's doc. Metadata scanning
  // otherwise means downloading every track's entire audio payload just to
  // read a header, which is both wasted bandwidth and (self-hosted, over a
  // real network) the dominant cost of an initial library scan. The
  // direct-bytes path hashes those bytes itself and slices its own prefix
  // for parseDurationSeconds (both free - the bytes are already in hand);
  // the streamUrl path asks the adapter for a hash instead (see
  // FileAccess.getContentHash's doc - only apps/server's adapter
  // implements it, hashing its own local disk copy so the client never
  // has to download the file just for this) and fetches its own small
  // Range request for a duration prefix (fetchPrefix below) - still far
  // cheaper than a full download, just not free the way the direct-bytes
  // path's is.
  const streamUrl = fileAccess.getStreamUrl?.(ref);
  let contentHash: string | null;
  let durationSeconds: number | null;
  let tags;
  if (streamUrl) {
    let durationPrefix: Uint8Array | null;
    [tags, contentHash, durationPrefix] = await Promise.all([
      readTagsFromUrl(streamUrl),
      fileAccess.getContentHash?.(ref) ?? Promise.resolve(null),
      fetchPrefix(streamUrl, DURATION_PREFIX_BYTES),
    ]);
    // A huge ID3 tag pushes the first MP3 frame past the default prefix - fetch just enough more.
    if (durationPrefix && durationPrefixBytesNeeded(durationPrefix, ref.name) > durationPrefix.length) {
      durationPrefix = await fetchPrefix(streamUrl, durationPrefixBytesNeeded(durationPrefix, ref.name));
    }
    durationSeconds = durationPrefix ? parseDurationSeconds(durationPrefix, ref.name, ref.sizeBytes) : null;
  } else {
    const bytes = await fileAccess.readFileBytes(ref);
    const byteArray = new Uint8Array(bytes);
    contentHash = hashBytes(byteArray);
    durationSeconds = parseDurationSeconds(byteArray.subarray(0, durationPrefixBytesNeeded(byteArray, ref.name)), ref.name, ref.sizeBytes);
    tags = await readTags(bytes);
  }
  const result: TrackMetadata = {
    fileId: ref.id,
    title: tags?.title ?? null,
    artists: tags?.artists ?? [],
    album: tags?.album ?? null,
    durationSeconds,
    sizeBytes: ref.sizeBytes,
    lastModifiedMs: ref.lastModifiedMs,
    parserVersion: METADATA_PARSER_VERSION,
    contentHash,
  };
  // Cover art first, metadata second - deliberately in this order. Once
  // metadata.parserVersion reads as current, isMetadataCurrent() is the
  // signal useCoverArt gates its own fetch on, and that hook permanently
  // caches whatever it finds (including a genuine "no art") with no
  // retry - see its doc. Writing metadata first would leave a window
  // where a poll could observe "current metadata, art not written yet"
  // and cache a false negative forever. Always written, even when null -
  // clears stale art from a prior scan if the file changed and no longer
  // has any (or never did).
  await store.putCoverArt(ref.id, await resolveCoverArt(tags?.coverArt ?? null, resizer));
  await store.putMetadata(result);
  return result;
}
