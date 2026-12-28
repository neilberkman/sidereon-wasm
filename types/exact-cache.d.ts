import type { GnssProductIdentity } from "../pkg/sidereon.js";

export interface ExactCacheEntry {
  entryId: string;
  product: Uint8Array;
  archive: Uint8Array;
  provenance: Uint8Array;
  marker: Uint8Array;
}

export interface LockedExactCache {
  read(): Promise<ExactCacheEntry | null>;
  publish(
    product: Uint8Array,
    archive: Uint8Array,
    provenance: Uint8Array,
  ): Promise<ExactCacheEntry>;
  cleanupAbandoned(): Promise<void>;
}

export interface ExactCacheSingleFlightOptions {
  pollIntervalMs?: number | null;
  heartbeatIntervalMs?: number | null;
  livenessTimeoutMs?: number | null;
  waitTimeoutMs?: number | null;
}

export class ExactCacheSingleFlightOptionsError extends TypeError {}

export class ExactCacheSingleFlightTimeoutError extends Error {}

export class ExactCacheSingleFlightOwnershipLostError extends Error {}

export class ExactCacheSingleFlightOwner {
  private constructor();
  heartbeat(): Promise<void>;
  publish(
    product: Uint8Array,
    archive: Uint8Array,
    provenance: Uint8Array,
  ): Promise<ExactCacheEntry>;
  abandon(): Promise<void>;
}

export type ExactCacheSingleFlightOpen =
  { kind: "hit"; entry: ExactCacheEntry } | { kind: "owner"; owner: ExactCacheSingleFlightOwner };

export interface ExactCachePruneOptions {
  /** Remove entries committed at least this many milliseconds ago. */
  maxAgeMs?: number | null;
  /** Remove the oldest commits until the committed entries have at most this many bytes. */
  maxTotalBytes?: number | null;
  /** Make the same selection and tests and change nothing. */
  dryRun?: boolean | null;
}

export interface ExactCachePruneItem {
  source: string;
  cacheKey: string;
  entryId: string;
  /** Bytes of product, archive and provenance. */
  bytes: number;
  /** Unix time of the commit; null for entries of 4.7.0 and earlier and without a commit. */
  committedAtMs: number | null;
  reason: "age" | "total_size" | "abandoned";
  action: "removed" | "skipped_locked" | "skipped_in_flight" | "skipped_changed" | "failed";
  /** Text of the error of a failed operation. */
  detail: string | null;
}

/** In a dry run every number is what the same prune would give. */
export interface ExactCachePruneReport {
  dryRun: boolean;
  /** Committed entries found. */
  entriesSeen: number;
  /** Bytes of the committed entries before and after the prune. */
  bytesBefore: number;
  bytesAfter: number;
  /**
   * Bytes of all removed entries. Entries without a commit (`"abandoned"`) count here and not in
   * `bytesBefore` and `bytesAfter`.
   */
  bytesRemoved: number;
  /**
   * Bytes above maxTotalBytes that remain because entries were skipped or failed. A download
   * whose page was closed leaves its record behind, and the entry of that product is then always
   * skipped (`"skipped_in_flight"`), so later prunes may not reach the limit either.
   */
  bytesOverLimit: number;
  items: ExactCachePruneItem[];
}

/** Neither a maximum age nor a maximum size is given, or a value is not valid. */
export class ExactCachePruneOptionsError extends TypeError {}

export class BrowserExactProductCache {
  static open(options?: { name?: string | null }): Promise<BrowserExactProductCache>;
  withLock<T>(
    identity: GnssProductIdentity,
    source: string,
    operation: (cache: LockedExactCache) => Promise<T> | T,
    /** The wait for the lock; 30 minutes when left out, as for another owner's download. */
    options?: { timeoutMs?: number | null },
  ): Promise<T>;
  read(identity: GnssProductIdentity, source: string): Promise<ExactCacheEntry | null>;
  openSingleFlight(
    identity: GnssProductIdentity,
    source: string,
    options?: ExactCacheSingleFlightOptions,
  ): Promise<ExactCacheSingleFlightOpen>;
  /**
   * Remove committed entries by age and total size. A call without a limit and an unknown property
   * of `options` are errors, and nothing is removed.
   */
  prune(options: ExactCachePruneOptions): Promise<ExactCachePruneReport>;
  close(): void;
}
