import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import { IDBKeyRange, indexedDB } from "fake-indexeddb";

import { DtedTerrain, initSync, productIdentity } from "../pkg/sidereon.js";
import {
  BrowserExactProductCache,
  ExactCachePruneOptionsError,
  ExactCacheSingleFlightOptionsError,
  ExactCacheSingleFlightTimeoutError,
} from "../exact-cache.js";

initSync({
  module: readFileSync(new URL("../pkg/sidereon_bg.wasm", import.meta.url)),
});

function idbRequest(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function idbComplete(transaction) {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () => reject(transaction.error);
  });
}

class TestLockManager {
  #tails = new Map();

  request(name, { signal, ifAvailable = false }, operation) {
    if (ifAvailable && this.#tails.has(name)) return Promise.resolve(operation(null));
    const predecessor = this.#tails.get(name) ?? Promise.resolve();
    let release;
    const held = new Promise((resolve) => {
      release = resolve;
    });
    const tail = predecessor.catch(() => {}).then(() => held);
    this.#tails.set(name, tail);
    return predecessor
      .catch(() => {})
      .then(() => {
        if (signal?.aborted) throw signal.reason;
        return operation({ name });
      })
      .finally(() => {
        release();
        if (this.#tails.get(name) === tail) this.#tails.delete(name);
      });
  }
}

Object.defineProperty(globalThis, "indexedDB", {
  configurable: true,
  value: indexedDB,
});
Object.defineProperty(globalThis, "IDBKeyRange", {
  configurable: true,
  value: IDBKeyRange,
});
Object.defineProperty(globalThis.navigator, "locks", {
  configurable: true,
  value: new TestLockManager(),
});

let databaseSequence = 0;

function databaseName(label) {
  databaseSequence += 1;
  return `sidereon-exact-cache-${label}-${process.pid}-${Date.now()}-${databaseSequence}`;
}

function exactCacheFixture() {
  return {
    identity: productIdentity("cod_prd1", "ionex", 2026, 7, 16),
    source: "direct",
    product: new TextEncoder().encode("validated IONEX"),
    archive: new TextEncoder().encode("distributor archive"),
    provenance: new TextEncoder().encode('{"source":"direct"}'),
  };
}

test("browser DTED filesystem roots report the supported byte-backed route", () => {
  assert.throws(
    () => new DtedTerrain("/tiles"),
    (error) =>
      error.name === "TypeError" &&
      /filesystem roots are unsupported in WebAssembly/.test(error.message) &&
      /MmapTerrain\.fromBytes/.test(error.message),
  );
});

test("browser cache coordinates one acquisition and rejects stored-byte corruption", async () => {
  const name = `sidereon-exact-cache-test-${process.pid}-${Date.now()}`;
  const first = await BrowserExactProductCache.open({ name });
  const second = await BrowserExactProductCache.open({ name });
  const identity = productIdentity("cod_prd1", "ionex", 2026, 7, 16);
  const source = "direct";
  const product = new TextEncoder().encode("validated IONEX");
  const archive = new TextEncoder().encode("distributor archive");
  const provenance = new TextEncoder().encode('{"source":"direct"}');
  let acquired = 0;
  let releaseFirst;
  const firstMayPublish = new Promise((resolve) => {
    releaseFirst = resolve;
  });
  let firstEntered;
  const entered = new Promise((resolve) => {
    firstEntered = resolve;
  });

  const firstTask = first.withLock(identity, source, async (cache) => {
    assert.equal(await cache.read(), null);
    acquired += 1;
    firstEntered();
    await firstMayPublish;
    return cache.publish(product, archive, provenance);
  });
  await entered;
  await assert.rejects(
    second.withLock(identity, source, () => undefined, { timeoutMs: 0 }),
    /timed out waiting for exact-cache lock/,
  );
  const secondTask = second.withLock(identity, source, async (cache) => {
    const hit = await cache.read();
    if (hit === null) acquired += 1;
    return hit;
  });
  releaseFirst();

  const [published, reused] = await Promise.all([firstTask, secondTask]);
  assert.equal(acquired, 1);
  assert.equal(reused.entryId, published.entryId);
  assert.equal(await first.withLock(identity, source, () => true, { timeoutMs: 0 }), true);
  await assert.rejects(
    first.withLock(
      identity,
      source,
      async () => {
        await new Promise((resolve) => setTimeout(resolve, 5));
        throw new Error("operation failed after lock acquisition");
      },
      { timeoutMs: 1 },
    ),
    /operation failed after lock acquisition/,
  );
  assert.deepEqual(reused.product, product);
  assert.deepEqual(reused.archive, archive);
  assert.deepEqual(reused.provenance, provenance);

  const base = `${source}\0${identity.cacheKey}`;
  const orphanId = "ffffffffffffffffffffffffffffffff";
  const orphanKey = `${base}\0${orphanId}`;
  const seedOrphan = first.database.transaction(["entries"], "readwrite", {
    durability: "strict",
  });
  seedOrphan.objectStore("entries").add(
    {
      product: new Uint8Array(),
      archive: new Uint8Array(),
      provenance: new Uint8Array(),
    },
    orphanKey,
  );
  await idbComplete(seedOrphan);
  await second.withLock(identity, source, (cache) => cache.cleanupAbandoned());
  const inspectCleanup = first.database.transaction(["entries"], "readonly");
  assert.equal(await idbRequest(inspectCleanup.objectStore("entries").get(orphanKey)), undefined);
  await idbComplete(inspectCleanup);

  const transaction = first.database.transaction(["entries"], "readwrite", {
    durability: "strict",
  });
  const entries = transaction.objectStore("entries");
  const key = `${base}\0${published.entryId}`;
  const stored = await idbRequest(entries.get(key));
  stored.product = new TextEncoder().encode("corrupt product");
  entries.put(stored, key);
  await idbComplete(transaction);

  await assert.rejects(first.read(identity, source), /identity, source, or bytes/);
  first.close();
  second.close();
  await idbRequest(indexedDB.deleteDatabase(name));
});

test("single-flight returns a pre-committed hit without entering acquisition", async () => {
  const name = databaseName("single-flight-hit");
  const cache = await BrowserExactProductCache.open({ name });
  const { identity, source, product, archive, provenance } = exactCacheFixture();
  const published = await cache.withLock(identity, source, (locked) =>
    locked.publish(product, archive, provenance),
  );
  let fetchInvoked = false;

  const opened = await cache.openSingleFlight(identity, source);
  if (opened.kind === "owner") {
    fetchInvoked = true;
    await opened.owner.abandon();
  }

  assert.equal(opened.kind, "hit");
  assert.equal(fetchInvoked, false);
  assert.equal(opened.entry.entryId, published.entryId);
  assert.deepEqual(opened.entry.product, product);
  assert.deepEqual(opened.entry.archive, archive);
  assert.deepEqual(opened.entry.provenance, provenance);

  cache.close();
  await idbRequest(indexedDB.deleteDatabase(name));
});

test("single-flight owner publishes and the next open returns a hit", async () => {
  const name = databaseName("single-flight-owner");
  const first = await BrowserExactProductCache.open({ name });
  const second = await BrowserExactProductCache.open({ name });
  const { identity, source, product, archive, provenance } = exactCacheFixture();

  const opened = await first.openSingleFlight(identity, source);
  assert.equal(opened.kind, "owner");
  await opened.owner.heartbeat();
  const published = await opened.owner.publish(product, archive, provenance);

  const reused = await second.openSingleFlight(identity, source);
  assert.equal(reused.kind, "hit");
  assert.equal(reused.entry.entryId, published.entryId);
  assert.deepEqual(reused.entry.product, product);

  first.close();
  second.close();
  await idbRequest(indexedDB.deleteDatabase(name));
});

test("single-flight maps a bounded wait on a held owner to its timeout error", async () => {
  const name = databaseName("single-flight-timeout");
  const first = await BrowserExactProductCache.open({ name });
  const second = await BrowserExactProductCache.open({ name });
  const { identity, source } = exactCacheFixture();
  const options = {
    pollIntervalMs: 1,
    heartbeatIntervalMs: 20,
    livenessTimeoutMs: 50,
    waitTimeoutMs: 5,
  };

  const held = await first.openSingleFlight(identity, source, options);
  assert.equal(held.kind, "owner");
  await assert.rejects(
    second.openSingleFlight(identity, source, options),
    ExactCacheSingleFlightTimeoutError,
  );
  await held.owner.abandon();

  first.close();
  second.close();
  await idbRequest(indexedDB.deleteDatabase(name));
});

test("single-flight rejects invalid duration options with its typed error", async () => {
  const name = databaseName("single-flight-options");
  const cache = await BrowserExactProductCache.open({ name });
  const { identity, source, product, archive, provenance } = exactCacheFixture();
  await cache.withLock(identity, source, (locked) => locked.publish(product, archive, provenance));

  for (const options of [
    { pollIntervalMs: 0 },
    { heartbeatIntervalMs: 10, livenessTimeoutMs: 10 },
    { waitTimeoutMs: Number.NaN },
    { pollIntervalMs: "soon" },
  ]) {
    await assert.rejects(
      cache.openSingleFlight(identity, source, options),
      ExactCacheSingleFlightOptionsError,
    );
  }

  cache.close();
  await idbRequest(indexedDB.deleteDatabase(name));
});

// Three committed products of 30, 20 and 10 bytes with commit times 1000, 2000
// and 3000 ms before `now`.
async function prunableCache(label) {
  const name = databaseName(label);
  const cache = await BrowserExactProductCache.open({ name });
  const now = Date.now();
  const products = [];
  for (const [index, bytes] of [30, 20, 10].entries()) {
    const identity = productIdentity("cod_prd1", "ionex", 2026, 7, 14 + index);
    const part = new Uint8Array(bytes / 5);
    const { entryId } = await cache.withLock(identity, "direct", (locked) =>
      locked.publish(new Uint8Array((bytes * 3) / 5), part, part),
    );
    const committedAtMs = now - 3000 + 1000 * index;
    await editMarker(cache, identity, (marker) => ({ ...marker, committedAtMs }));
    products.push({ identity, entryId, bytes, committedAtMs, cacheKey: identity.cacheKey });
  }
  return { cache, products };
}

async function editMarker(cache, identity, edit) {
  const transaction = cache.database.transaction("markers", "readwrite");
  const store = transaction.objectStore("markers");
  const key = `direct\0${identity.cacheKey}`;
  store.put(edit(await idbRequest(store.get(key))), key);
  await idbComplete(transaction);
}

async function countRecords(cache, store) {
  return idbRequest(cache.database.transaction(store).objectStore(store).count());
}

const pruned = (report) => report.items.map((item) => [item.cacheKey, item.reason, item.action]);

test("prune refuses a call without a limit and invalid limits", async () => {
  const cache = await BrowserExactProductCache.open({ name: databaseName("prune-options") });
  for (const options of [
    undefined,
    {},
    { dryRun: true },
    { maxAgeMs: null, maxTotalBytes: null },
    { maxAgeMs: -1 },
    { maxAgeMs: NaN },
    { maxTotalBytes: 1.5 },
    { maxTotalBytes: -1 },
    { maxAgeMs: 0, dryRun: "yes" },
    null,
    [],
  ]) {
    await assert.rejects(
      cache.prune(options),
      (error) => error instanceof ExactCachePruneOptionsError && error instanceof TypeError,
    );
  }
  assert.deepEqual(await cache.prune({ maxTotalBytes: 0 }), {
    dryRun: false,
    entriesSeen: 0,
    bytesBefore: 0,
    bytesAfter: 0,
    bytesRemoved: 0,
    bytesOverLimit: 0,
    items: [],
  });
  cache.close();
});

test("prune removes by age, then the oldest commits by total size", async () => {
  const { cache, products } = await prunableCache("prune-selection");
  const [oldest, middle, newest] = products;
  const limits = { maxAgeMs: 2500, maxTotalBytes: 15 };

  const planned = await cache.prune({ ...limits, dryRun: true });
  assert.equal(planned.dryRun, true);
  assert.equal(await countRecords(cache, "entries"), 3);
  assert.equal(await countRecords(cache, "markers"), 3);

  const report = await cache.prune(limits);
  assert.deepEqual({ ...planned, dryRun: false }, report);
  assert.deepEqual(pruned(report), [
    [oldest.cacheKey, "age", "removed"],
    [middle.cacheKey, "total_size", "removed"],
  ]);
  assert.deepEqual(report.items[0], {
    source: "direct",
    cacheKey: oldest.cacheKey,
    entryId: oldest.entryId,
    bytes: 30,
    committedAtMs: oldest.committedAtMs,
    reason: "age",
    action: "removed",
    detail: null,
  });
  assert.deepEqual(
    [report.entriesSeen, report.bytesBefore, report.bytesAfter, report.bytesRemoved],
    [3, 60, 10, 50],
  );
  assert.equal(report.bytesOverLimit, 0);
  assert.equal(await cache.read(oldest.identity, "direct"), null);
  assert.equal(await cache.read(middle.identity, "direct"), null);
  assert.equal((await cache.read(newest.identity, "direct")).entryId, newest.entryId);
  assert.equal(await countRecords(cache, "entries"), 1);
  assert.equal(await countRecords(cache, "markers"), 1);
  cache.close();
});

test("prune removes an entry that is exactly as old as the maximum age", async (t) => {
  const { cache, products } = await prunableCache("prune-exact-age");
  const [oldest, middle] = products;
  t.mock.method(Date, "now", () => middle.committedAtMs + 2500);
  const report = await cache.prune({ maxAgeMs: 2500, dryRun: true });
  assert.deepEqual(
    report.items.map((item) => item.cacheKey),
    [oldest.cacheKey, middle.cacheKey],
  );
  cache.close();
});

test("a misspelled option is refused by name and nothing is removed", async () => {
  const { cache, products } = await prunableCache("misspelled-options");
  for (const [options, key] of [
    [{ maxTotalBytes: 0, dryrun: true }, "dryrun"],
    [{ maxAgeMs: 0, maxTotalByte: 1e9 }, "maxTotalByte"],
  ]) {
    await assert.rejects(
      cache.prune(options),
      (error) =>
        error instanceof ExactCachePruneOptionsError &&
        error.message.startsWith(`unknown property '${key}'`),
    );
  }
  assert.equal(await countRecords(cache, "entries"), 3);
  const { identity } = products[0];
  await assert.rejects(
    cache.openSingleFlight(identity, "direct", { waitTimeoutMS: 1 }),
    /unknown property 'waitTimeoutMS'/,
  );
  await assert.rejects(
    cache.withLock(identity, "direct", () => {}, { timeoutMS: 1 }),
    /unknown property 'timeoutMS'/,
  );
  await assert.rejects(BrowserExactProductCache.open({ nme: "x" }), /unknown property 'nme'/);
  cache.close();
});

test("prune keeps entries without a commit time by age and takes them first by size", async () => {
  const { cache, products } = await prunableCache("prune-old-records");
  const newest = products[2];
  // The marker record of 4.7.0.
  await editMarker(cache, newest.identity, ({ entry, marker }) => ({ entry, marker }));

  const byAge = await cache.prune({ maxAgeMs: 0, dryRun: true });
  assert.deepEqual(
    byAge.items.map((item) => item.cacheKey),
    [products[0].cacheKey, products[1].cacheKey],
  );
  const bySize = await cache.prune({ maxTotalBytes: 50 });
  assert.deepEqual(pruned(bySize), [[newest.cacheKey, "total_size", "removed"]]);
  assert.equal(bySize.items[0].committedAtMs, null);
  cache.close();
});

test("publish records the commit time on both paths", async () => {
  const cache = await BrowserExactProductCache.open({ name: databaseName("commit-time") });
  const { identity, source, product, archive, provenance } = exactCacheFixture();
  const other = productIdentity("cod_prd1", "ionex", 2026, 7, 17);
  const before = Date.now();
  await cache.withLock(identity, source, (locked) => locked.publish(product, archive, provenance));
  const opened = await cache.openSingleFlight(other, source);
  await opened.owner.publish(product, archive, provenance);
  const store = cache.database.transaction("markers").objectStore("markers");
  const markers = await idbRequest(store.getAll());
  assert.equal(markers.length, 2);
  for (const { committedAtMs } of markers) {
    assert.ok(committedAtMs >= before && committedAtMs <= Date.now());
  }
  cache.close();
});

test("prune skips a locked, an in-flight and a changed entry", async () => {
  const { cache, products } = await prunableCache("prune-skips");
  const [locked, inFlight, changed] = products;
  const transaction = cache.database.transaction("inFlight", "readwrite");
  transaction
    .objectStore("inFlight")
    .put({ ownerToken: "owner" }, `direct\0${inFlight.identity.cacheKey}`);
  await idbComplete(transaction);

  // Another entry is committed between the selection and the removal.
  const list = cache._listEntries;
  cache._listEntries = async () => {
    const entries = await list.call(cache);
    const bytes = new Uint8Array(1);
    await cache.withLock(changed.identity, "direct", (entry) => entry.publish(bytes, bytes, bytes));
    return entries;
  };
  const report = await cache.withLock(locked.identity, "direct", () =>
    cache.prune({ maxTotalBytes: 0 }),
  );
  cache._listEntries = list;
  assert.deepEqual(pruned(report), [
    [locked.cacheKey, "total_size", "skipped_locked"],
    [inFlight.cacheKey, "total_size", "skipped_in_flight"],
    [changed.cacheKey, "total_size", "skipped_changed"],
  ]);
  assert.deepEqual([report.bytesRemoved, report.bytesAfter, report.bytesOverLimit], [0, 60, 60]);
  assert.equal((await cache.read(locked.identity, "direct")).entryId, locked.entryId);
  assert.equal((await cache.read(inFlight.identity, "direct")).entryId, inFlight.entryId);
  assert.notEqual((await cache.read(changed.identity, "direct")).entryId, changed.entryId);

  // The replaced entry is left without a commit and goes with any limit.
  const cleanup = await cache.prune({ maxTotalBytes: 1000 });
  assert.deepEqual(pruned(cleanup), [[changed.cacheKey, "abandoned", "removed"]]);
  assert.equal(cleanup.items[0].entryId, changed.entryId);
  assert.equal(cleanup.bytesBefore, cleanup.bytesAfter);
  assert.equal(cleanup.bytesRemoved, 10);
  cache.close();
});

test("a pruned product can be fetched again", async () => {
  const { cache, products } = await prunableCache("prune-refetch");
  await cache.prune({ maxTotalBytes: 0 });
  const opened = await cache.openSingleFlight(products[0].identity, "direct");
  assert.equal(opened.kind, "owner");
  const bytes = new Uint8Array(3);
  const entry = await opened.owner.publish(bytes, bytes, bytes);
  assert.equal((await cache.read(products[0].identity, "direct")).entryId, entry.entryId);
  cache.close();
});

test("an array in place of cache options names the argument", async () => {
  await assert.rejects(BrowserExactProductCache.open([]), /options must be an object/);
});
