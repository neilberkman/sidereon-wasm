import {
  buildExactCacheCommit,
  exactCacheDefaults,
  ExactCacheSingleFlightWait as CoreExactCacheSingleFlightWait,
  verifyExactCacheCommit,
} from "./pkg/sidereon.js";

const MARKERS = "markers";
const ENTRIES = "entries";
const IN_FLIGHT = "inFlight";
const HEARTBEATS = "heartbeats";
const REVISION_ENCODER = new globalThis.TextEncoder();
const ENTRY_ID = /^[0-9a-f]{32}$/;
const MAX_TIMER_DELAY_MS = 2_147_483_647;

const SINGLE_FLIGHT_OPTIONS = [
  "pollIntervalMs",
  "heartbeatIntervalMs",
  "livenessTimeoutMs",
  "waitTimeoutMs",
];

export class ExactCacheSingleFlightOptionsError extends TypeError {
  constructor(message = "invalid exact-cache single-flight options", options) {
    super(message, options);
    this.name = "ExactCacheSingleFlightOptionsError";
  }
}

export class ExactCacheSingleFlightTimeoutError extends Error {
  constructor(message = "timed out waiting for the exact-cache in-flight owner", options) {
    super(message, options);
    this.name = "ExactCacheSingleFlightTimeoutError";
  }
}

export class ExactCacheSingleFlightOwnershipLostError extends Error {
  constructor(message = "exact-cache single-flight ownership was lost", options) {
    super(message, options);
    this.name = "ExactCacheSingleFlightOwnershipLostError";
  }
}

export class ExactCachePruneOptionsError extends TypeError {
  constructor(message = "invalid exact-cache prune options", options) {
    super(message, options);
    this.name = "ExactCachePruneOptionsError";
  }
}

function request(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function complete(transaction) {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () =>
      reject(transaction.error ?? new Error("exact-cache transaction aborted"));
  });
}

async function runTransaction(transaction, operation) {
  const completion = complete(transaction);
  try {
    const result = await operation();
    await completion;
    return result;
  } catch (error) {
    try {
      transaction.abort();
    } catch {
      // The request may already have aborted or completed the transaction.
    }
    await completion.catch(() => {});
    throw error;
  }
}

function bytes(value) {
  return value instanceof Uint8Array ? value : new Uint8Array(value);
}

function entryId() {
  const random = new Uint8Array(16);
  globalThis.crypto.getRandomValues(random);
  return Array.from(random, (value) => value.toString(16).padStart(2, "0")).join("");
}

function baseKey(identity, source) {
  return `${source}\0${identity.cacheKey}`;
}

function entryKey(base, entry) {
  return `${base}\0${entry}`;
}

function monotonicNow() {
  if (typeof globalThis.performance?.now !== "function") {
    throw new Error("BrowserExactProductCache requires performance.now()");
  }
  return globalThis.performance.now();
}

function timerDelay(milliseconds) {
  return Math.min(milliseconds, MAX_TIMER_DELAY_MS);
}

function waitFor(milliseconds) {
  return new Promise((resolve) => globalThis.setTimeout(resolve, timerDelay(milliseconds)));
}

function ownerRevision(inFlight, heartbeat) {
  return JSON.stringify([inFlight, heartbeat]);
}

/** The stated options. Refuses a property that is not in `known` by name. */
function statedOptions(options, known, OptionsError) {
  if (options === undefined || options === null) return {};
  if (Array.isArray(options)) throw new OptionsError("options must be an object, got an array");
  if (typeof options !== "object") throw new OptionsError();
  for (const key of Object.getOwnPropertyNames(options)) {
    if (!known.includes(key)) {
      throw new OptionsError(`unknown property '${key}'; expected one of ${known.join(", ")}`);
    }
  }
  return options;
}

function singleFlightWait(stated, startedMs) {
  const options = statedOptions(stated, SINGLE_FLIGHT_OPTIONS, ExactCacheSingleFlightOptionsError);
  const defaults = exactCacheDefaults();
  const normalized = {
    pollIntervalMs: options.pollIntervalMs ?? defaults.pollIntervalMs,
    heartbeatIntervalMs: options.heartbeatIntervalMs ?? defaults.heartbeatIntervalMs,
    livenessTimeoutMs: options.livenessTimeoutMs ?? defaults.livenessTimeoutMs,
    waitTimeoutMs: options.waitTimeoutMs ?? defaults.waitTimeoutMs,
  };
  try {
    return {
      heartbeatIntervalMs: normalized.heartbeatIntervalMs,
      wait: new CoreExactCacheSingleFlightWait(
        startedMs,
        normalized.pollIntervalMs,
        normalized.heartbeatIntervalMs,
        normalized.livenessTimeoutMs,
        normalized.waitTimeoutMs,
      ),
    };
  } catch (cause) {
    throw new ExactCacheSingleFlightOptionsError(undefined, { cause });
  }
}

function pruneOptions(stated) {
  const options = statedOptions(
    stated,
    ["maxAgeMs", "maxTotalBytes", "dryRun"],
    ExactCachePruneOptionsError,
  );
  const maxAgeMs = options.maxAgeMs ?? null;
  const maxTotalBytes = options.maxTotalBytes ?? null;
  const dryRun = options.dryRun ?? false;
  if (maxAgeMs === null && maxTotalBytes === null) {
    throw new ExactCachePruneOptionsError(
      "exact-cache prune needs a maximum age or a maximum total size",
    );
  }
  if (maxAgeMs !== null && !(Number.isFinite(maxAgeMs) && maxAgeMs >= 0)) {
    throw new ExactCachePruneOptionsError("maxAgeMs must be finite and non-negative");
  }
  if (maxTotalBytes !== null && !(Number.isSafeInteger(maxTotalBytes) && maxTotalBytes >= 0)) {
    throw new ExactCachePruneOptionsError("maxTotalBytes must be a non-negative integer");
  }
  if (typeof dryRun !== "boolean") {
    throw new ExactCachePruneOptionsError("dryRun must be a boolean");
  }
  return { maxAgeMs, maxTotalBytes, dryRun };
}

function eachRecord(source, visit) {
  return new Promise((resolve, reject) => {
    const cursor = source.openCursor();
    cursor.onerror = () => reject(cursor.error);
    cursor.onsuccess = () => {
      const item = cursor.result;
      if (!item) {
        resolve();
        return;
      }
      try {
        visit(item);
        item.continue();
      } catch (error) {
        reject(error);
      }
    };
  });
}

/** Splits an entry key into its cache key and entry id, null for another key. */
function parseEntryKey(key) {
  if (typeof key !== "string") return null;
  const end = key.lastIndexOf("\0");
  if (end < 0 || !ENTRY_ID.test(key.slice(end + 1))) return null;
  return { base: key.slice(0, end), entry: key.slice(end + 1) };
}

/** The selected entries: uncommitted ones, then by age, then by total size. */
function selectForPrune(entries, { maxAgeMs, maxTotalBytes }, nowMs) {
  const selected = entries
    .filter((entry) => !entry.committed)
    .map((entry) => ({ ...entry, reason: "abandoned" }));
  // Entries without a commit time come first in line for the size limit.
  const committed = entries
    .filter((entry) => entry.committed)
    .sort(
      (a, b) =>
        (a.committedAtMs ?? -Infinity) - (b.committedAtMs ?? -Infinity) ||
        (a.base < b.base ? -1 : 1),
    );
  let total = committed.reduce((sum, entry) => sum + entry.bytes, 0);
  const kept = [];
  for (const entry of committed) {
    const old =
      maxAgeMs !== null && entry.committedAtMs !== null && nowMs - entry.committedAtMs >= maxAgeMs;
    if (!old) {
      kept.push(entry);
      continue;
    }
    selected.push({ ...entry, reason: "age" });
    total -= entry.bytes;
  }
  for (const entry of kept) {
    if (maxTotalBytes === null || total <= maxTotalBytes) break;
    selected.push({ ...entry, reason: "total_size" });
    total -= entry.bytes;
  }
  return selected;
}

async function readCommitted(transaction, identity, source, base) {
  const committed = await request(transaction.objectStore(MARKERS).get(base));
  if (committed === undefined) return null;
  const entry = await request(
    transaction.objectStore(ENTRIES).get(entryKey(base, committed.entry)),
  );
  if (entry === undefined) {
    throw new Error("committed exact-cache entry is incomplete");
  }
  const product = bytes(entry.product);
  const archive = bytes(entry.archive);
  const provenance = bytes(entry.provenance);
  const marker = bytes(committed.marker);
  const verified = verifyExactCacheCommit(identity, source, marker, product, archive, provenance);
  if (verified !== committed.entry) {
    throw new Error("exact-cache entry identifier mismatch");
  }
  return {
    entryId: verified,
    product,
    archive,
    provenance,
    marker,
  };
}

async function openDatabase(name) {
  if (typeof globalThis.indexedDB === "undefined") {
    throw new Error("BrowserExactProductCache requires IndexedDB");
  }
  const open = globalThis.indexedDB.open(name, 4);
  open.onupgradeneeded = () => {
    if (!open.result.objectStoreNames.contains(MARKERS)) {
      open.result.createObjectStore(MARKERS);
    }
    if (!open.result.objectStoreNames.contains(ENTRIES)) {
      open.result.createObjectStore(ENTRIES);
    }
    if (!open.result.objectStoreNames.contains(IN_FLIGHT)) {
      open.result.createObjectStore(IN_FLIGHT);
    }
    if (!open.result.objectStoreNames.contains(HEARTBEATS)) {
      open.result.createObjectStore(HEARTBEATS);
    }
  };
  return request(open);
}

class LockedExactCache {
  constructor(owner, identity, source, base) {
    this.owner = owner;
    this.identity = identity;
    this.source = source;
    this.base = base;
  }

  read() {
    return this.owner._read(this.identity, this.source, this.base);
  }

  async publish(product, archive, provenance) {
    product = bytes(product);
    archive = bytes(archive);
    provenance = bytes(provenance);
    const entry = entryId();
    const marker = buildExactCacheCommit(
      this.identity,
      this.source,
      entry,
      product,
      archive,
      provenance,
    );
    const transaction = this.owner.database.transaction([MARKERS, ENTRIES], "readwrite", {
      durability: "strict",
    });
    transaction.objectStore(ENTRIES).add(
      {
        product: product.slice(),
        archive: archive.slice(),
        provenance: provenance.slice(),
      },
      entryKey(this.base, entry),
    );
    transaction
      .objectStore(MARKERS)
      .put({ entry, marker: marker.slice(), committedAtMs: Date.now() }, this.base);
    await complete(transaction);
    return { entryId: entry, product, archive, provenance, marker };
  }

  async cleanupAbandoned() {
    const transaction = this.owner.database.transaction([MARKERS, ENTRIES], "readwrite", {
      durability: "strict",
    });
    const marker = await request(transaction.objectStore(MARKERS).get(this.base));
    const current = marker?.entry;
    const store = transaction.objectStore(ENTRIES);
    const range = globalThis.IDBKeyRange.bound(`${this.base}\0`, `${this.base}\0\uffff`);
    await new Promise((resolve, reject) => {
      const cursor = store.openCursor(range);
      cursor.onerror = () => reject(cursor.error);
      cursor.onsuccess = () => {
        const item = cursor.result;
        if (!item) {
          resolve();
          return;
        }
        if (item.key !== entryKey(this.base, current)) item.delete();
        item.continue();
      };
    });
    await complete(transaction);
  }
}

export class ExactCacheSingleFlightOwner {
  constructor(cache, identity, source, base, ownerToken, heartbeatIntervalMs) {
    this.cache = cache;
    this.identity = identity;
    this.source = source;
    this.base = base;
    this.ownerToken = ownerToken;
    this.heartbeatIntervalMs = heartbeatIntervalMs;
    this.state = "active";
    this.heartbeatError = null;
    this.heartbeatTail = Promise.resolve();
    this.heartbeatTimer = undefined;
    this._scheduleHeartbeat();
  }

  _ownershipLost(cause) {
    return cause instanceof ExactCacheSingleFlightOwnershipLostError
      ? cause
      : new ExactCacheSingleFlightOwnershipLostError(undefined, { cause });
  }

  _ensureActive() {
    if (this.state !== "active") {
      throw new ExactCacheSingleFlightOwnershipLostError();
    }
    if (this.heartbeatError !== null) throw this.heartbeatError;
  }

  _stopHeartbeat() {
    if (this.heartbeatTimer !== undefined) {
      globalThis.clearTimeout(this.heartbeatTimer);
      this.heartbeatTimer = undefined;
    }
  }

  _scheduleHeartbeat() {
    if (this.state !== "active" || this.heartbeatError !== null) return;
    this.heartbeatTimer = globalThis.setTimeout(() => {
      this.heartbeatTimer = undefined;
      void this._queueHeartbeat().then(
        () => this._scheduleHeartbeat(),
        () => {},
      );
    }, timerDelay(this.heartbeatIntervalMs));
  }

  _queueHeartbeat() {
    try {
      this._ensureActive();
    } catch (error) {
      return Promise.reject(error);
    }
    const attempt = this.heartbeatTail.then(() =>
      this.cache._heartbeatSingleFlight(this.base, this.ownerToken),
    );
    this.heartbeatTail = attempt.catch((error) => {
      this.heartbeatError = this._ownershipLost(error);
      this._stopHeartbeat();
    });
    return attempt;
  }

  heartbeat() {
    return this._queueHeartbeat();
  }

  async publish(product, archive, provenance) {
    if (this.state !== "active") {
      throw new ExactCacheSingleFlightOwnershipLostError();
    }
    this.state = "publishing";
    this._stopHeartbeat();
    try {
      await this.heartbeatTail;
      if (this.heartbeatError !== null) throw this.heartbeatError;
      product = bytes(product);
      archive = bytes(archive);
      provenance = bytes(provenance);
      const entry = entryId();
      const marker = buildExactCacheCommit(
        this.identity,
        this.source,
        entry,
        product,
        archive,
        provenance,
      );
      const published = await this.cache._publishSingleFlight(
        this.base,
        this.ownerToken,
        entry,
        product,
        archive,
        provenance,
        marker,
      );
      this.state = "published";
      return published;
    } catch (error) {
      await this.cache._abandonSingleFlight(this.base, this.ownerToken).catch(() => {});
      this.state = "abandoned";
      throw error;
    }
  }

  async abandon() {
    if (this.state !== "active") {
      throw new ExactCacheSingleFlightOwnershipLostError();
    }
    this.state = "abandoning";
    this._stopHeartbeat();
    await this.heartbeatTail;
    try {
      await this.cache._abandonSingleFlight(this.base, this.ownerToken);
    } finally {
      this.state = "abandoned";
    }
  }
}

/**
 * Browser exact-product cache using IndexedDB transactions for single-flight
 * coordination and durable entry publication. `withLock` retains its legacy
 * Web Locks behavior.
 */
export class BrowserExactProductCache {
  static async open(options) {
    const { name } = statedOptions(options, ["name"], TypeError);
    return new BrowserExactProductCache(await openDatabase(name ?? "sidereon-exact-products-v3"));
  }

  constructor(database) {
    this.database = database;
  }

  async withLock(identity, source, operation, options) {
    const timeoutMs = statedOptions(options, ["timeoutMs"], TypeError).timeoutMs ?? exactCacheDefaults().lockTimeoutMs;
    if (!Number.isFinite(timeoutMs) || timeoutMs < 0) {
      throw new TypeError("timeoutMs must be finite and non-negative");
    }
    if (!globalThis.navigator?.locks) {
      throw new Error("BrowserExactProductCache requires the Web Locks API");
    }
    const base = baseKey(identity, source);
    const lockName = `sidereon-exact-cache:${base}`;
    if (timeoutMs === 0) {
      return globalThis.navigator.locks.request(
        lockName,
        { mode: "exclusive", ifAvailable: true },
        (lock) => {
          if (lock === null) throw new Error("timed out waiting for exact-cache lock");
          return operation(new LockedExactCache(this, identity, source, base));
        },
      );
    }
    const controller = new globalThis.AbortController();
    const timer = globalThis.setTimeout(() => controller.abort(), timeoutMs);
    let acquired = false;
    try {
      return await globalThis.navigator.locks.request(
        lockName,
        { mode: "exclusive", signal: controller.signal },
        () => {
          acquired = true;
          globalThis.clearTimeout(timer);
          return operation(new LockedExactCache(this, identity, source, base));
        },
      );
    } catch (error) {
      if (!acquired && controller.signal.aborted) {
        throw new Error("timed out waiting for exact-cache lock", { cause: error });
      }
      throw error;
    } finally {
      globalThis.clearTimeout(timer);
    }
  }

  read(identity, source) {
    return this._read(identity, source, baseKey(identity, source));
  }

  async _read(identity, source, base) {
    const transaction = this.database.transaction([MARKERS, ENTRIES], "readonly");
    return runTransaction(transaction, () => readCommitted(transaction, identity, source, base));
  }

  async openSingleFlight(identity, source, options) {
    const startedMs = monotonicNow();
    const { heartbeatIntervalMs, wait } = singleFlightWait(options, startedMs);
    try {
      const base = baseKey(identity, source);
      const ownerToken = entryId();
      let takeoverRevision;
      while (true) {
        const result = await this._openSingleFlightTransaction(
          identity,
          source,
          base,
          ownerToken,
          takeoverRevision,
        );
        takeoverRevision = undefined;
        if (result.kind === "hit") return result;
        if (result.kind === "owner") {
          return {
            kind: "owner",
            owner: new ExactCacheSingleFlightOwner(
              this,
              identity,
              source,
              base,
              ownerToken,
              heartbeatIntervalMs,
            ),
          };
        }

        const decision = wait.observe(monotonicNow(), REVISION_ENCODER.encode(result.revision));
        if (decision.action === "wait") {
          await waitFor(decision.delayMs);
        } else if (decision.action === "takeover") {
          takeoverRevision = result.revision;
        } else {
          throw new ExactCacheSingleFlightTimeoutError();
        }
      }
    } finally {
      wait.free();
    }
  }

  _openSingleFlightTransaction(identity, source, base, ownerToken, takeoverRevision) {
    const transaction = this.database.transaction(
      [MARKERS, ENTRIES, IN_FLIGHT, HEARTBEATS],
      "readwrite",
      { durability: "strict" },
    );
    return runTransaction(transaction, async () => {
      const committed = await readCommitted(transaction, identity, source, base);
      if (committed !== null) return { kind: "hit", entry: committed };

      const inFlightStore = transaction.objectStore(IN_FLIGHT);
      const heartbeatStore = transaction.objectStore(HEARTBEATS);
      const inFlight = await request(inFlightStore.get(base));
      const heartbeat = await request(heartbeatStore.get(base));
      const revision = ownerRevision(inFlight, heartbeat);
      if (
        inFlight === undefined ||
        (takeoverRevision !== undefined && takeoverRevision === revision)
      ) {
        inFlightStore.put({ ownerToken }, base);
        heartbeatStore.put({ ownerToken, revision: 0 }, base);
        return { kind: "owner" };
      }
      return { kind: "waiter", revision };
    });
  }

  _heartbeatSingleFlight(base, ownerToken) {
    const transaction = this.database.transaction([IN_FLIGHT, HEARTBEATS], "readwrite", {
      durability: "strict",
    });
    return runTransaction(transaction, async () => {
      const inFlight = await request(transaction.objectStore(IN_FLIGHT).get(base));
      const heartbeatStore = transaction.objectStore(HEARTBEATS);
      const heartbeat = await request(heartbeatStore.get(base));
      if (
        inFlight?.ownerToken !== ownerToken ||
        heartbeat?.ownerToken !== ownerToken ||
        !Number.isSafeInteger(heartbeat.revision) ||
        heartbeat.revision < 0 ||
        heartbeat.revision === Number.MAX_SAFE_INTEGER
      ) {
        throw new ExactCacheSingleFlightOwnershipLostError();
      }
      heartbeatStore.put({ ownerToken, revision: heartbeat.revision + 1 }, base);
    });
  }

  _publishSingleFlight(base, ownerToken, entry, product, archive, provenance, marker) {
    const transaction = this.database.transaction(
      [MARKERS, ENTRIES, IN_FLIGHT, HEARTBEATS],
      "readwrite",
      { durability: "strict" },
    );
    return runTransaction(transaction, async () => {
      const inFlight = await request(transaction.objectStore(IN_FLIGHT).get(base));
      if (inFlight?.ownerToken !== ownerToken) {
        throw new ExactCacheSingleFlightOwnershipLostError();
      }
      transaction.objectStore(ENTRIES).add(
        {
          product: product.slice(),
          archive: archive.slice(),
          provenance: provenance.slice(),
        },
        entryKey(base, entry),
      );
      transaction
        .objectStore(MARKERS)
        .put({ entry, marker: marker.slice(), committedAtMs: Date.now() }, base);
      transaction.objectStore(IN_FLIGHT).delete(base);
      transaction.objectStore(HEARTBEATS).delete(base);
      return { entryId: entry, product, archive, provenance, marker };
    });
  }

  _abandonSingleFlight(base, ownerToken) {
    const transaction = this.database.transaction([IN_FLIGHT, HEARTBEATS], "readwrite", {
      durability: "strict",
    });
    return runTransaction(transaction, async () => {
      const inFlightStore = transaction.objectStore(IN_FLIGHT);
      const inFlight = await request(inFlightStore.get(base));
      if (inFlight?.ownerToken === ownerToken) {
        inFlightStore.delete(base);
        transaction.objectStore(HEARTBEATS).delete(base);
      }
    });
  }

  /**
   * Remove committed entries by age and total size, and entries that no commit
   * names. At least one of `maxAgeMs` and `maxTotalBytes` has to be given.
   *
   * First every entry committed at least `maxAgeMs` ago is selected, then the
   * oldest commits until the committed entries together have at most
   * `maxTotalBytes`. This is the order of commits and not of last use. Entries of
   * 4.7.0 and earlier have no commit time: they are never removed by age and are
   * the first to go for the size limit.
   *
   * An entry is skipped while its lock is held and while a single-flight owner
   * is recorded for the same product, also when the page of that owner is gone. The
   * prune never waits. A commit and its
   * entry are deleted in one transaction, so a read gives the complete entry or
   * a miss. With `dryRun` the same selection and tests are made and nothing is
   * changed.
   */
  async prune(options) {
    const limits = pruneOptions(options);
    if (!globalThis.navigator?.locks) {
      throw new Error("BrowserExactProductCache requires the Web Locks API");
    }
    const entries = await this._listEntries();
    const committed = entries.filter((entry) => entry.committed);
    const bytesBefore = committed.reduce((sum, entry) => sum + entry.bytes, 0);
    const report = {
      dryRun: limits.dryRun,
      entriesSeen: committed.length,
      bytesBefore,
      bytesAfter: bytesBefore,
      bytesRemoved: 0,
      bytesOverLimit: 0,
      items: [],
    };
    for (const entry of selectForPrune(entries, limits, Date.now())) {
      let action;
      let detail = null;
      try {
        action = await this._pruneEntry(entry, limits.dryRun);
      } catch (error) {
        action = "failed";
        detail = String(error);
      }
      if (action === "removed") {
        report.bytesRemoved += entry.bytes;
        if (entry.committed) report.bytesAfter -= entry.bytes;
      }
      const [source, cacheKey] = entry.base.split("\0");
      report.items.push({
        source,
        cacheKey,
        entryId: entry.entry,
        bytes: entry.bytes,
        committedAtMs: entry.committedAtMs,
        reason: entry.reason,
        action,
        detail,
      });
    }
    if (limits.maxTotalBytes !== null) {
      report.bytesOverLimit = Math.max(0, report.bytesAfter - limits.maxTotalBytes);
    }
    return report;
  }

  async _listEntries() {
    const transaction = this.database.transaction([MARKERS, ENTRIES], "readonly");
    return runTransaction(transaction, async () => {
      const markers = new Map();
      await eachRecord(transaction.objectStore(MARKERS), (item) => {
        markers.set(item.key, item.value);
      });
      const entries = [];
      await eachRecord(transaction.objectStore(ENTRIES), (item) => {
        const key = parseEntryKey(item.key);
        if (key === null) return;
        const marker = markers.get(key.base);
        const { product, archive, provenance } = item.value;
        const committed = marker?.entry === key.entry;
        entries.push({
          ...key,
          committed,
          committedAtMs: (committed ? marker.committedAtMs : undefined) ?? null,
          bytes: product.byteLength + archive.byteLength + provenance.byteLength,
        });
      });
      return entries;
    });
  }

  _pruneEntry({ base, entry, committed }, dryRun) {
    return globalThis.navigator.locks.request(
      `sidereon-exact-cache:${base}`,
      { mode: "exclusive", ifAvailable: true },
      (lock) => {
        if (lock === null) return "skipped_locked";
        const transaction = this.database.transaction(
          [MARKERS, ENTRIES, IN_FLIGHT],
          dryRun ? "readonly" : "readwrite",
          { durability: "strict" },
        );
        return runTransaction(transaction, async () => {
          if ((await request(transaction.objectStore(IN_FLIGHT).get(base))) !== undefined) {
            return "skipped_in_flight";
          }
          const marker = await request(transaction.objectStore(MARKERS).get(base));
          if ((marker?.entry === entry) !== committed) return "skipped_changed";
          if (!dryRun) {
            if (committed) transaction.objectStore(MARKERS).delete(base);
            transaction.objectStore(ENTRIES).delete(entryKey(base, entry));
          }
          return "removed";
        });
      },
    );
  }

  close() {
    this.database.close();
  }
}
