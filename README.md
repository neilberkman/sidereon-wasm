# @neilberkman/sidereon

GNSS and astrodynamics in the browser and in Node: propagate satellites, predict
passes, solve precise positions (SPP / RTK / PPP), and convert between coordinate
frames and time scales. This is the JavaScript and TypeScript interface to the
Sidereon 4.19.0 engine.

The engine is written in Rust and compiled to WebAssembly, so a browser tab or a
Node process gets the same numbers the native builds produce, with no server
round-trip and no native add-on to install. Results are reference-validated: the
SGP4 propagator is a port of `python-sgp4` / Vallado's SGP4 implementation,
frames and time are checked against Skyfield and IERS, and the positioning stack
is checked against IGS products.

## Install

```sh
npm install @neilberkman/sidereon@4.19.0
```

The package is dual ESM/CJS and ships prebuilt wasm with bundled TypeScript
declarations. Use a browser with ES2020 modules, BigInt, and WebAssembly
support for BigInt and reference types. Target ES2020 or later when bundling
the loaders. The examples with top-level `await` need an ES2022 target or
an enclosing async function.

Browser and Node entry points initialize differently:

- **Browser / bundler (ESM):** import the default `init`, `await` it once, then
  call the API. `init()` fetches the `.wasm` relative to the loader. Bundlers
  that move assets may need an explicit URL, as in the esbuild example below.
- **Node (ESM or CommonJS):** `import` and `require` both resolve to the Node
  build, which loads the packaged `.wasm` locally and is ready synchronously.
  There is no `init()` call and no network fetch.

## Choose an entry

npm downloads all three entries together, about 23 MB packed compared with
11 MB for the previous single-entry package. A browser using one entry loads
only that entry's WebAssembly file. The sizes below use gzip at level 9.

| Import path | Use it for | Size |
| --- | --- | ---: |
| `@neilberkman/sidereon/orbits` | SGP4, forces, passes, CCSDS, SPK, attitude, conjunctions and orbit scoring | 4.42 MB |
| `@neilberkman/sidereon/positioning` | GNSS formats and corrections, SPP, velocity, RTK, PPP, integrity, tides and geodesy | 5.56 MB |
| `@neilberkman/sidereon` | The complete API, including simulation and work that combines both subjects | 8.54 MB |

Both smaller entries include time, frames, SP3, RINEX navigation, GNSS
almanacs and broadcast orbit fitting. The same paths work with Node's
`require`. In a browser, initialize each entry you use.

```js
import initOrbits, { ClockInstant, TimeScale } from "@neilberkman/sidereon/orbits";

await initOrbits();
const epoch = ClockInstant.fromUnixSeconds(TimeScale.Utc, 0n);
console.log(epoch.toUnixSeconds());
epoch.free();
```

A handle belongs to the loader instance that created it. Another entry,
a second copy of the package or a worker has its own instance. A copy made
with `structuredClone` or sent by `postMessage` also loses its connection
to WebAssembly. Pass ordinary data or bytes instead. For example, call
`loadSp3` or `parseRinexNav` on the same bytes in each entry. Use a single
full instance when calls need to share handles.

### Bundling two entries with esbuild

Both binaries have the same filename. From an `app.js` beside
`node_modules`, import each binary with the file loader and pass its own URL
to the matching initializer.

```js
import initOrbits from "@neilberkman/sidereon/orbits";
import initPositioning from "@neilberkman/sidereon/positioning";
import orbitFile from "./node_modules/@neilberkman/sidereon/pkg/orbits/sidereon_bg.wasm";
import positionFile from "./node_modules/@neilberkman/sidereon/pkg/positioning/sidereon_bg.wasm";

await initOrbits({ module_or_path: new URL(orbitFile, import.meta.url) });
await initPositioning({ module_or_path: new URL(positionFile, import.meta.url) });
```

```sh
esbuild app.js --bundle --format=esm --loader:.wasm=file --asset-names='[name]-[hash]' --outdir=dist
```

Serve `dist/app.js` and both emitted files together. Use the MIME type
`application/wasm` for the binaries.

## Example: propagate a TLE

Parse a two-line element set, run SGP4, and take look angles (azimuth, elevation,
range) from a ground station. No data files, no setup.

```js
import init, { Tle, GroundStation } from "@neilberkman/sidereon";

await init();

const tle = new Tle(
  "1 25544U 98067A   24001.50000000  .00016717  00000-0  10270-3 0  9009",
  "2 25544  51.6400 208.8657 0002644 250.3037 109.7782 15.49560812999990",
);
const station = new GroundStation(51.5, -0.1, 10.0);

// Epochs are unix microseconds as BigInt64Array.
const t = BigInt(Date.UTC(2024, 0, 1, 12)) * 1000n;
const look = tle.lookAngles(station, new BigInt64Array([t]));
console.log(look.azimuthDeg[0], look.elevationDeg[0], look.rangeKm[0]);
```

`Tle` also gives you `propagate(epochs)` (TEME position/velocity over a
`BigInt64Array` of unix-microsecond epochs) and `findPasses(station, start, end,
minElevationDeg)` for visibility windows. The default search samples by orbital
period, with a 4320 s cap. A positive `timeToleranceS` selects bisection.
Omitting it or passing zero selects the default search. That one can miss dips
below the mask and passes of at most 0.5 s. A search with a positive tolerance
can miss those that lie between two of its samples; a smaller `stepSeconds`
finds them.

CelesTrak GP and NAVCEN source entries, URL builders, and the GP response parser are available without network access. Callers fetch the URL themselves and pass the response bytes to `parseCelestrakGpResponse`. Accepted and rejected records retain their source bytes and typed details. The `records` and `rejected` getters each clone their full collection; retain the returned array when iterating. GP records convert to OMM or SGP4 element sets. Response, record, TLE payload, rejection, rejection reason, checksum warning, OMM, and OMM epoch handles provide `equals` for value comparison; source entries, spans, and element data are plain objects whose fields can be compared structurally. Fitted OMMs can receive their creation date and originator through `fitTle`'s `ommHeader` option.

```js
import { CelestrakGpFormat, celestrakGpUrl, parseCelestrakGpResponse } from "@neilberkman/sidereon";

const url = celestrakGpUrl({ kind: "catalogNumber", value: 25544 }, CelestrakGpFormat.Tle);
const response = await fetch(url);
const catalog = parseCelestrakGpResponse(new Uint8Array(await response.arrayBuffer()), CelestrakGpFormat.Tle);
for (const record of catalog.records) console.log(record.objectName, record.toOmm());
for (const rejected of catalog.rejected) console.log(rejected.lineNumber, rejected.reason.detail);
```

OMM KVN and XML writers require the mandatory CCSDS fields. Use `toKvnStringLenient()` or `toXmlStringLenient()` for partial records, and `withCcsdsHeader(version, creationDate, originator)` to set a validated header.

An OMM uses the same SGP4 kernel through its canonical mean-element bridge:

```js
import { parseOmmKvn, Sgp4Satellite } from "@neilberkman/sidereon";

const omm = parseOmmKvn(ommText);
const satellite = Sgp4Satellite.fromOmm(omm);
const state = satellite.propagate(epochs);
console.log(state.positionKm, state.velocityKmS);
```

An `Sgp4Satellite` has the methods of a `Tle`, and every function that takes
satellites takes both, also in one array: `new Constellation([tle, satellite])`,
`visibleFromSatellites`, `coverageLookAngles`, `findTcaCandidates` and the source
fits of reduced orbits. `Sgp4Satellite.fromElements(elements)` starts from mean
elements, and `encodeTle(elements)` writes their two lines. `encodeOmmJsonArray`
and `encodeOmmCsvArray` write several messages as one text.

`fromOmm` throws a typed `OmmError` when required SGP4 fields are absent or
the message states an incompatible theory, center, frame, or time system.

### Node (ESM or CommonJS)

Both module systems resolve to the Node build, which initializes the wasm while
loading:

```js
import { Tle, GroundStation } from "@neilberkman/sidereon";

const tle = new Tle(line1, line2);
const look = tle.lookAngles(new GroundStation(51.5, -0.1, 10.0), epochs);
```

```js
const { Tle, GroundStation } = require("@neilberkman/sidereon");

const tle = new Tle(line1, line2);
const look = tle.lookAngles(new GroundStation(51.5, -0.1, 10.0), epochs);
```

## Example: precise positioning

Load a precise SP3 ephemeris, hand it pseudoranges, and get a least-squares fix
back.

```js
import init, { loadSp3 } from "@neilberkman/sidereon";

await init();

// SP3-c precise orbits, as bytes (read from a file, fetch, or string).
const sp3 = loadSp3(new TextEncoder().encode(sp3Text));

// GPS L1 pseudoranges (m) for the satellites in view at the epoch.
const solution = sp3.solveSpp({
  observations: [
    { satelliteId: "G08", pseudorangeM: 23825519.8 },
    { satelliteId: "G10", pseudorangeM: 22717690.1 },
    { satelliteId: "G16", pseudorangeM: 20478653.4 },
    { satelliteId: "G18", pseudorangeM: 21768335.2 },
    { satelliteId: "G20", pseudorangeM: 21248327.7 },
    { satelliteId: "G21", pseudorangeM: 20808709.8 },
  ],
  tRxJ2000S: 646272000.0,
  tRxSecondOfDayS: 43200.0,
  dayOfYear: 176.5,
  initialGuess: [4.5e6, 0.5e6, 4.5e6, 0],
  corrections: { ionosphere: false, troposphere: false },
  withGeodetic: true,
});

console.log(solution.positionM); // ECEF m ~ [4484140, 550577, 4487571]
console.log(solution.rxClockS);  // receiver clock bias, seconds
```

`solveRtkFloat` / `solveRtkFixed` and `solvePppFloat` / `solvePppFixed` follow
the same pattern: an options object in, a result object with `Float64Array`
positions and scalar attributes out.

## Exact GNSS product sources

Product identity and distribution are separate. The pure derivation functions
perform no network or file IO:

```js
import {
  defaultSampleForDate,
  distributionLocation,
  ExactSp3Request,
  GnssExactProductSet,
  parseExactSp3,
  productIdentity,
  productSolutionClass,
  Sp3ContentStartConvention,
  sp3ContentStartConvention,
  sp3ContentStartOffsetSeconds,
  sp3MergeInputIdentity,
  supportedSamples,
} from "@neilberkman/sidereon";

const identity = productIdentity("cod", "sp3", 2026, 7, 12);
console.log(identity.officialFilename);
// COD0MGXFIN_20261930000_01D_05M_ORB.SP3

// Once every input has been acquired and validated, bind its complete exact
// artifact record and the full merge policy to one canonical stable ID.
const mergeInput = sp3MergeInputIdentity([artifactRecord], {
  combine: "mean",
  systems: ["G", "E"],
});
console.log(mergeInput.schemaVersion, mergeInput.stableId);
console.log(mergeInput.contributors); // distributor-independent canonical order
// precedenceContributors is defined only when combine is "precedence".

const cddis = distributionLocation(
  "cod",
  "sp3",
  2026,
  7,
  12,
  undefined, // catalog default cadence
  undefined, // no issue time
  "nasa_cddis",
);
console.log(cddis.originalUrl);
console.log(cddis.compression); // gzip

const exactSet = new GnssExactProductSet();
exactSet.addExpected(identity);
exactSet.addAvailable(identity); // add only after content validation
exactSet.validate();

console.log(productSolutionClass("igs", "sp3")); // final
console.log(productSolutionClass("igs", "nav")); // broadcast
console.log(defaultSampleForDate("gfz", "sp3", 2021, 5, 17)); // 15M
console.log(defaultSampleForDate("gfz_ult", "sp3", 2021, 5, 16)); // 05M
console.log(supportedSamples("gfz_ult", "sp3", 2021, 5, 15, "0000"));
// ["15M", "05M"]; the 2100 issue supports only "15M"
const start = sp3ContentStartConvention("gfz_ult", 2022, 9, 7, "0300");
console.log(start === Sp3ContentStartConvention.FilenameEpochMinusOneDay); // true
console.log(sp3ContentStartOffsetSeconds(start)); // -86400n

// Exact acquisition accepts either the official half-open or inclusive epoch
// grid, but rejects malformed, irregular, wrong-cadence, or wrong-span bytes.
const exactRequest = ExactSp3Request.fromIdentity(identity);
const validated = parseExactSp3(decompressedSp3Bytes, exactRequest);
console.log(validated.coverage); // ExactSp3Coverage.HalfOpen or .Inclusive
const sp3 = validated.product;
```

`supportedSamples` reports the complete officially evidenced cadence set for
the selected product date and issue; `productIdentity` rejects any cadence not
in that set. The content-start query is strict catalog metadata: an issue is
required and validated for centers with issue times (the ultra-rapid ones and
`wum_nrt`), while product lines without issue times reject one. Its offset is a
JavaScript `bigint`, matching this interface's other exact `i64` values.
`ExactSp3Request.fromIdentity` applies the same convention internally and does not expose an override.

`artifactRecord` contains the requested and parsed/resolved product identities,
explicit distributor, official filename, decompressed and archive SHA-256/length
pairs, and archive compression. Contributor enumeration does not affect mean or
median IDs. Precedence IDs bind the original order because it determines source
priority. Object-property ordering does not affect any ID; changing an artifact
or effective merge control does. Incomplete, mismatched, duplicate, non-SP3,
and unknown fields are rejected. Byte lengths must be positive integers no
greater than `Number.MAX_SAFE_INTEGER`. Retrieval timestamps, URLs, HTTP metadata,
credentials, cache paths, and retry history are intentionally not accepted as
canonical inputs.

`productCatalog` lists the centers with their products, archives and issues,
`latestUltraIssue` the newest issue of an ultra-rapid product, and
`resolveFirstPublished` the first of several products that an archive listing
has. The names and addresses of terrain tiles, station observations and space
weather have functions of their own, and `hgtToDted` converts an SRTM tile.

`productIdentity` returns publisher, solution class, campaign, date, issue,
coverage span, cadence, official filename, format, and a validated cache key.
`distributionLocation` accepts `direct`, `nasa_cddis`, `local_file`, or
`in_memory` and returns public URL, archive filename, and transport compression.
Historical IGS finals use their official short filename and `unix_compress`
CDDIS packaging; current products use long filenames and `gzip`.
Changing the source cannot change the exact product. Unsupported combinations
throw instead of selecting another center, tier, issue, date, cadence, or
family.

Product derivation is also bounded by the publicly evidenced eras: ESA final
SP3/clock starts 2014-01-05, GFZ rapid SP3/clock starts 2020-05-13, GFZ
ultra-rapid starts 2020-10-06, ESA ultra-rapid starts 2022-10-04, and IGS and
CODE ultra-rapid long names start with GPS week 2238. GFZ ultra-rapid defaults
change from `15M` to `05M` on 2021-05-16. ESA ultra-rapid defaults are `15M`
through the 2025-02-02 `0600` issue and `05M` from the `1200` issue; the
date-only query reports the start-of-day (`0000`) default. CDDIS rejects
unmodeled pre-week-2238 long-name SP3/IONEX locations; the modeled legacy IGS
final `.sp3.Z` family remains available. ESA `ESA0MGNFIN` final SP3 is
direct-only because the catalog does not substitute a different CDDIS family.

`ExactSp3Request`, `parseExactSp3`, and `validateExactSp3` bind declared start,
epoch count, cadence, regular grid, coverage span, mandatory structure, and
optional producing agency to one exact request. `Sp3.declaredEpochCount` and
`Sp3.declaredStartJ2000Seconds` expose the independent header declarations.

`GnssExactProductSet.validate()` rejects an empty declaration, duplicates,
missing products, undeclared products, and same-filename identities with
different prediction metadata. An expected identity without a format version
accepts the one available identity that is equal in every other field; two or
more such identities are refused. `identity.withFormatVersion("IONEX-1.1")`
states the version, and then only this version is accepted. Start dependent
processing only after `validate()` returns successfully. For SP3
observed/predicted timing, use `sp3.predictionSummary()`; do not infer the
boundary from issue times or catalog fields.

Browser and Node callers retain control of `fetch`, Earthdata credentials,
retries, and product-format validation. The decisions of a fetch are functions
that send nothing:

```js
import { productRequestTarget, resolveProductRedirect } from "@neilberkman/sidereon";

let target = productRequestTarget("nasa_cddis", cddis.originalUrl);
let response;
for (let followed = 0; ; followed += 1) {
  response = await fetch(target.url, {
    redirect: "manual",
    headers: headersFor(target.credentials), // built anew for every request
  });
  if (![301, 302, 303, 307, 308].includes(response.status)) break;
  target = resolveProductRedirect(
    "nasa_cddis",
    target.url,
    response.headers.get("location"),
    followed,
  );
}
```

`target.credentials` is `"none"`, `"earthdata_archive"` (a bearer token, never a
password) or `"earthdata_login"`. An address outside the archive of the source
throws `ProductRequestRefusalError`, whose text holds no part of the address. A
browser does not show the target of a redirect to a page, so this loop is for
Node and other servers.

`catalogSourceAction(outcome)` says whether the next source of a catalog list is
asked for one exact product, `summarizeCatalogSources(outcomes)` which attempt
describes a list without a product, and `centerAbsenceIsFailure(reason)` whether
a center failed or only does not have the product. `CommonIssuePlan` finds the
newest issue that all, or a given number, of several centers have. Every center
whose catalog entry lists issues takes part: the ultra-rapid ones and `wum_nrt`
with its hourly issues. Fetch what `step()` names and give the outcome to
`record`.

`candidateWalkStep(candidates, sources, attempts)` leads through several candidates
of a product, such as the issues of a center from the newest to the oldest. If one
source does not have a candidate and another one fails with its login or is
unavailable, it goes on to the older candidate and does not ask the failed source
again. After a wrong file at the second source it goes on too, and asks that source
again there:

```js
const attempts = [];
let product = null;
let step;
while ((step = candidateWalkStep(candidates.length, sources.length, attempts)).kind === "ask") {
  const { candidate, source } = step;
  const answer = await fetchFrom(sources[source], candidates[candidate]);
  if (answer.product) {
    product = answer.product;
    break;
  }
  attempts.push({ candidate, source, outcome: acquisitionFailureOutcome(answer.failure) });
}
// Without a product, step "stopped" has the position of the attempt that is the
// result, and "exhausted" that of the first failure, or null if the product is absent.
```

`acquisitionFailureFromStatus(status, credentialsStated)` names the failure an HTTP
status is, and `acquisitionFailureIsOwnHost(kind)` tells a failure of the own cache,
which ends the whole fetch, from one of a source.

The browser cache validates commit records with the full entry. If you
started with a smaller entry, this loads the full binary too. Initialize it
and create the product identity there before opening the cache.

```js
import initFull, { productIdentity as fullProductIdentity } from "@neilberkman/sidereon";
import { BrowserExactProductCache } from "@neilberkman/sidereon/exact-cache";

await initFull();
const cacheIdentity = fullProductIdentity("cod", "sp3", 2026, 7, 12);
const cache = await BrowserExactProductCache.open();
const opened = await cache.openSingleFlight(cacheIdentity, "nasa_cddis");
let entry;
if (opened.kind === "hit") {
  entry = opened.entry;
} else {
  const owner = opened.owner;
  try {
    // Only the owner fetches and validates. These are the resulting immutable bytes.
    entry = await owner.publish(productBytes, archiveBytes, provenanceBytes);
  } catch (error) {
    await owner.abandon().catch(() => {});
    throw error;
  }
}
```

IndexedDB transactions elect one owner across same-origin tabs and workers.
The owner heartbeat and every takeover decision use the engine's bounded
single-flight policy. Publication writes the immutable entry and marker in one
strict-durability transaction; reads return bytes only after shared schema-v3
verification. Call `owner.abandon()` when acquisition stops before publication.
The legacy `withLock` method remains available for Web Locks callers. It waits up
to 30 minutes for the lock by default, because its holder may be downloading the
product; `timeoutMs` states another time. `exactCacheDefaults()` and
`productRequestDefaults()` return the engine's times and number of attempts, and
`isRetryableProductStatus(status)` tells whether to repeat a request.

`cache.prune({ maxAgeMs, maxTotalBytes, dryRun })` removes entries committed at
least `maxAgeMs` ago, then the oldest commits until the rest has at most
`maxTotalBytes`, and returns a report with one item per selected entry. One of the
two limits has to be given. Entries that are locked or being fetched are skipped.
Entries of 4.7.0 and earlier have no commit time: they are never removed by age
and are the first to go for the size limit.

The format version is part of the cache key. After a miss, read the entries of
`identity.cacheLookupAlternatives()` in their order and accept one if
`identity.isServedByCached(source, entrySource, entryIdentity)` is true for the
source and identity in its provenance.

Node hosts can call `buildExactCacheCommit` and `verifyExactCacheCommit` with
their own storage transaction.

Send credentials only to NASA's documented hosts;
remove URL queries from diagnostics; reject HTML success bodies; validate
content length, compression completion, and hashes; then parse with
`parseExactSp3` for exact acquisition (or `loadSp3` for permissive parsing) or
`loadIonex`. See [NASA CDDIS archive access](https://www.earthdata.nasa.gov/centers/cddis-daac/archive-access)
and [Earthdata Login data access](https://urs.earthdata.nasa.gov/documentation/for_users/data_access/curl_and_wget).

## Example: post-solve integrity

Use `raim` on per-satellite post-fit residuals after a solve. The direct result
has `faultDetected`, `testStatistic`, `threshold`, `worstSat`,
`reducedChiSquare`, `normalizedResiduals`, `rmsM`, `dof`, and `testable`. Raw
`raim` input defaults to solution variances and therefore requires a
`variancesM2` array aligned with `usedSats` and `residualsM`; use
`weights: { isUnit: true }` for explicit unit weights, or pass explicit
inverse-variance weights. Unit weights on metre-scale residuals can make
`faultDetected` saturate near 100%. `raimForSolution` reads the actual variances
and clock count retained by the solution.

```js
import { RaimWeights, raim } from "@neilberkman/sidereon";

const usedSats = ["G01", "G02", "G03", "G04", "G05", "G06"];
const residualsM = [0.2, -0.1, 0.3, 0.2, 9.0, -0.2];
const elevationDeg = [72, 42, 35, 64, 50, 28];
const sigma0M = 0.8;
const weights = Float64Array.from(
  elevationDeg.map((el) => {
    const sinEl = Math.max(Math.sin((el * Math.PI) / 180), 0.2);
    const varianceM2 = (sigma0M / sinEl) ** 2;
    return 1 / varianceM2;
  }),
);
const integrity = raim(
  { usedSats, residualsM },
  { pFa: 1e-3, weights: RaimWeights.bySatellite(usedSats, weights) },
);

console.log(integrity.faultDetected, integrity.testStatistic, integrity.worstSat);
```

`Sp3.fde` uses the solve's own variances by default, tries one exclusion by
default, and rejects a candidate whose residual RMS exceeds 100 m. Set
`weightsMode` to `"unit"` or `"bySatellite"` to select other detection weights;
`maxExclusions` and `maxExclusionRmsM` override the exclusion policy;
`maxIterations` is rejected. Weights by satellite name every used
satellite; an empty list or map is refused. The
accepted `FdeSolution.raim` is the core detection result for the retained
solution. An unresolved fault throws a `PositioningError` with its reason, last
solution, ordered exclusions, and complete RAIM result.

Use `araim(geometry, ism, allocation)` for protection levels from line-of-sight
geometry and an integrity support message. `araimLpv200Allocation()` provides the
default LPV-200 budget. The direct result has `hplM`, `vplM`, `sigmaAccHM`, and
`sigmaAccVM`, plus the detailed monitor fields.

## Example: PROJ EGM96 vertical-grid interpolation

`GeoidGrid.fromProjEgm96Gtx(bytes)` loads the public OSGeo
`egm96_15.gtx` grid. Lookup requires an explicit arithmetic recipe because
valid PROJ builds can differ by one ULP:

```js
import { GeoidGrid, ProjVgridshiftArithmetic } from "@neilberkman/sidereon";

const grid = GeoidGrid.fromProjEgm96Gtx(gtxBytes);
const undulationM = grid.undulationProjRad(
  latitudeRad,
  longitudeRad,
  ProjVgridshiftArithmetic.FusedMultiplyAdd,
);
```

Use `SeparateMultiplyAdd` for a PROJ build without floating-point contraction.
Invalid coordinates throw a `RangeError` whose `kind` is
`"NonFiniteCoordinate"` or `"CoordinateOutsideGrid"`; its `coordinate` field
is `"latitude"` or `"longitude"`, and `detail` carries the complete typed
record.

## RINEX NAV, observation codes, and SBAS text logs

`parseRinexNavLenient(bytes)` delegates to the core lenient NAV parser. It
returns a `RinexNavParse` with supported `records` in file order and `skipped`
diagnostics for malformed supported blocks. `recordCount` and `skippedCount`
are available as convenience getters. Header and UTF-8 failures throw; a
skipped block exposes its `satellite`, starting `line` and core `message`.
`departures` lists what the reader read past, and `other` the blocks it keeps
without evaluating them. A field the message does not state (a CNAV record's
IODE, for example) is `undefined`, never `0`.

`BroadcastRecordJs.evaluate(tSowS)` uses Orekit's orbit and clock arithmetic
for GPS and QZSS CNAV and CNAV-2 records. Its clock includes the record's
single-frequency group-delay correction.

`parseRinexNavFile(bytes)` returns a `RinexNavFile` that keeps every entry of
the file, supported or not, and writes it back with `toRinexString()`.
`header` and `entries` show all of it. `setHeader({ comments: [...] })` changes
values of the header, `retainEntries(keep)` drops blocks, and `pushRecord` and its
relatives add them. `new RinexNavFile({ version: { major: 4, minor: 2 } })` starts
an empty file. An entry with a field that the version of the file cannot hold is
refused when it is added, and the message names the field:
`file.pushGlonassRecord(record.without(["status_flags"]))` adds it without that field.

`store.retain((record) => ...)` keeps the records of a `BroadcastEphemeris` that a
function accepts, `selectRecordAt` and `selectByIssueAt` give the record that is
used at a time or has an issue of data, and `evaluateBroadcastOrbit` with
`evaluateBroadcastClock` take parameters that are not in a record.

`encodeRinexNav(records)` accepts any caller-supplied JavaScript array of
`BroadcastRecordJs` objects and delegates the deterministic RINEX NAV encoding
to the core engine. It throws instead of writing a record set that would not
read back. The call copies the records; the caller frees them.

`rinexObservationFrequencyHz(system, code, rinexVersion, glonassChannel)` and
`rinexObservationWavelengthM(...)` use the core's direct full observation-code
policy, including RINEX-version-dependent mappings and the optional GLONASS
FDMA channel. Unknown combinations return `undefined`; the narrower
`rinexBandFrequencyHz` and `rinexBandWavelengthM` helpers remain available for
canonical band lookups.

`parseSbasEmsLines(text)` and `parseSbasRtklibLines(text)` return full
timestamped `SbasLogBlock` objects from the core engine. Each block exposes
`satellite`/`satelliteId`, GPS `week` and `towS`, the selected wire `form`, raw
`bytes`, its `declaredMessageType`, and `decode(policy?)` for the structured
SBAS message. Malformed recognized blocks throw an engine `Error`; unrelated
lines are ignored. `parseSbasEmsLog(text, options)` and
`parseSbasRtklibLog(text, options)` (`options` is `{ policy?, referenceWeek? }`)
return an `SbasLog` that also reports the lines read as no record
(`skippedLines`), the record lines refused (`refusedLines`) and, under
`policy: "lenient"`, the departures read (`departures`).

## Bias products

`loadBiasSinex(bytes)` and `loadCodeDcb(bytes)` return a `BiasSet`. `header`,
`sourceLines` and `skippedLines` show the file, `codeOsbSeconds`,
`codeDsbSeconds` and `phaseOsbCycles` look up a bias of a satellite, and
`receiverCodeOsbSeconds("GPS", "ALGO", "C1C", tJ2000S)` one of a receiver. A
CODE DCB product is written as Bias-SINEX after
`set.setSinexHeader({ fileAgency, creationEpoch, dataAgency })`.

## Strict and lenient readers

Readers that meet a departure from their format refuse it by default and name
it; `"lenient"` reads it and reports it. This holds for `new Tle` and
`parseTleFile` (checksum digits, reported in `checksumWarnings`),
`decodeRtcm`/`decodeRtcmStream`/`decodeRtcmFrame` and the RTCM encoders,
`decodeSbasMessage` and the SBAS log readers, `loadBiasSinex` and
`loadCodeDcb` (reported in `notices`), and the space-weather lookups
(`sampleAt`, `apHistoryAt`). Functions that read UT1 refuse an instant outside
the UT1 table; each has a `WithValidity` variant that takes `"permissive"`
and returns `{ value, ut1Degraded }`.

CCSDS OMM, OPM, OEM and CDM readers and writers throw `OmmError`, `OpmError`,
`OemError` and `CdmError`; `error.detail` is an `NdmErrorDetail` naming the
engine variant (`kind`) and its fields. A value a message does not carry reads
as `undefined`.

## Numerical forces and propagation

`propagateState` accepts a built-in `forceModel`, optional atmospheric
`drag`, an optional `context`, and an `additionalForces` array. Use
`propagateStateWithSpaceWeather(request, table, context, policy?)` to drive the
configured drag with a weather table (optionally paired with a lookup policy or
fixed indices). The engine evaluates additional forces in array order after
built-in forces and drag.

Use an object with named fields for options. Unknown options raise a
`TypeError` naming the property, including in nested options. Data records
such as observations, samples, stations and messages may have extra fields.
A misspelled optional field on a data record has no effect.

An option or named entry set to `null` or `undefined` normally counts as omitted.
The exceptions for `null` are disabling SP3 speed or residual checks
(`orbitClass`/`speedBound`, `residualToleranceM`, `holdOutToleranceM` or
`orbitResidualTolerance` without another limit), leaving out the gap fit
(`gapFit`) or the product comparison (`productDisagreementBoundM`) of
`sp3OrbitEvents`, disabling media ionosphere corrections, deleting RINEX header
fields and retaining explicit scenario data.

SP3 limits by system or satellite, force parameter scales and satellite clock
series accept a plain object, a `Map` or a `Set` of pairs. Each pair needs both
slots, even when its value is `null` or `undefined`. Here `product` is a loaded
SP3 product and `s` is the package namespace.

```js
const limits = { minSemiMajorAxisM: 2.6e7, maxEccentricity: 0.03 };
product.checkContinuity(undefined, undefined, undefined, {
  systems: new Map([["G", limits]]),
  satellites: new Set([["G02", limits], ["G03", null]]),
});
using qr = new s.NormalizedQrOptions({
  forceParameterScales: new Set([["srp.cr", 0.5]]),
});
using clocks = new s.PppSatelliteClockCorrections(
  new Map([["G01", [[0, 0], [1, 0.05]]]]),
);
```

A known option that the chosen mode does not use is refused as well: `fScale` with
the linear loss, `zonal` with `kind: "two_body"`, `relTol` with Dormand–Prince
8(5,3), other ionosphere coefficients beside `sbasIono`, `met` with
`troposphereModel: "rtklib"`, `nequickGArithmetic: "fast"` in a solve without
NeQuick-G. A value that states what happens anyway and the default of the option
are accepted. The data and the model of a
correction (`klobuchar`, `beidouKlobuchar`, `galileoNequick`, `sbasIono`,
`nequickGArithmetic`, `met`, `troposphereModel`) may stay in a request that states
`corrections.ionosphere` or `corrections.troposphere` as `false`.
`OrbitFitOptions.integratorOptions` refuses `denseOutput`, in the orbit fits and
in `gapFit.fit` of `sp3OrbitEvents`.
The `condCutoff` and
`gdopCutoff` of `OrbitFitOptions.geometryThresholds` must be finite and
positive (`RangeError`).

`muKm3S2` beside `forceModel`, in the requests of `propagateState` and
`propagateStateWithSpaceWeather` and in
`OrbitFitOptions`, applies to `"two_body"`, `"two_body_j2"` and the two-body
gravity of a composite. The Earth Phase A and Earth Phase B force models have
their own gravitational parameter and refuse another value given here. An orbit fit
without `forceModel` uses Earth Phase A, so it refuses `muKm3S2` too.

`sp3OrbitEvents` throws `SatelliteEventError` with `detail.kind`
`"GAP_FIT_OPTIONS"` when no samples can be fitted with `gapFit.fit`, with or
without a gap in the series; `detail.cause` is the refusal of the orbit fit.
Earth Phase B, tides and non-zonal harmonics need a body-fixed frame provider
in `gapFit.fit.propagationContext`. The provider keeps its own UT1 policy, and
a policy that differs from `gapFit.validity` is refused with
`UT1_VALIDITY_MISMATCH` as the cause. `gapFit.validity` is `"permissive"` by
default and a new provider is strict: pass
`provider.withValidity("permissive")`, or set `validity: "strict"`.

Pass shared `ForceModel` handles in `additionalForces` for either propagation
or `OrbitParameterFitOptions`. Concrete force classes such as
`EmpiricalRtnAcceleration` and `SolarRadiationPressure` provide
`asForceModel()`. The original handles remain available after the call.
`OrbitParameterFitOptions.forceModel` returns a handle for the configured
built-in force, including the engine default when omitted. Use that handle
to inspect parameters and evaluate accelerations and partials.
`CompositeForceModel` copies its supplied handles and evaluates them in
input order.

A reusable `StatePropagator` accepts a weather source (table, `{ table, policy }`,
or fixed values) through `setSpaceWeather(source, policy?)` or `spaceWeather` in
its constructor options, matching `OrbitParameterFitOptions`. Pass
`additionalForces` in the final options object of `propagateTo` or
`propagateToWithContext`, or as the final argument of `ephemerisWithContext`.
The state propagator and context-aware covariance options, orbit parameter fit
options, variational integrator options, and context-aware decay requests reject
unknown keys, including in nested configuration objects.

The force APIs expose estimable parameters, replacement parameter values,
state partials and parameter partials. Matrices are flat row-major
`Float64Array`s. Parameter partials contain one consecutive three-vector per
parameter. `propagateVariational` returns the state, state transition matrix,
and sensitivity to selected parameters. `ForceModel.fromOptions` gives the
force of the `forceModel` options as a handle, `stateDerivative` the rates of a
state under a force, and `differenceQuotientPartials` the partials of a force
or of a function of the caller. Each propagation epoch is labeled
in TDB seconds from J2000 and integrated in elapsed Terrestrial Time.
`VariationalEpoch.fromTdbSeconds` derives the elapsed TT from the TDB epochs.

Cannonball solar radiation pressure defaults to apparent-disc lighting,
the WGS84 oblate Earth and lunar occultation. Select `ShadowFunction.Conical`
and `EarthShadowModel.Spherical` to use spherical Earth-only conical lighting.
Earth albedo and thermal radiation pressure can be added to a composite.
Atmospheric drag uses the UT1 Earth rotation and UTC space-weather epochs.

## Ephemerides, Earth orientation and analytic orbits

`DeEphemeris.fromBytes` reads JPL DE data and gives geocentric GCRF Sun and
Moon states and file constants. `sunMoonGcrs` and its epoch-specific
variants evaluate analytic Sun and Moon positions on GCRS axes.
`sunMoonEci` returns mean equator and equinox of date positions.
`gcrsToMeanOfDateVector` and `meanOfDateToGcrsVector` rotate vectors between
GCRS and mean of date; `itrsToTopocentricSkyfield` computes topocentric look
angles with the Skyfield WGS84 geodetic convention.
`Iers2010EarthOrientationProvider` uses daily EOP samples for GCRF–ITRF
orientation, rotation rates, and `EarthOrientation.itrfToGcrfPositionM`.
`Iau2006Rotation` exposes separate GCRS–CIRS and CIRS–ITRS matrices from TT/UT1
or bracketing UTC EOP rows. Attach either data source to a
`PropagationContext` for propagation, covariance, decay or estimation.

`IcgemGravityField.parse` and `fromBytes` read static and time-variable
spherical harmonics, coefficient uncertainties and tide-system metadata.
Field truncation controls the stored degree and order. Gravity built from
the field evaluates the geopotential and perturbing acceleration with the
Holmes–Featherstone recursion, including SI-unit perturbations via
`SphericalHarmonicGravity.bodyFixedPerturbationAtSi`.

`EcksteinHechlerPropagator` handles near-circular zonal orbits using
`CircularElements`. `BrouwerLyddanePropagator` uses `KeplerianElements` for
elliptic zonal orbits. `EcksteinHechlerPropagator` uses the published terms
(`EcksteinHechlerTerms.Published`); `EcksteinHechlerTerms.Orekit` selects those of
Orekit 13.1.10. `BrouwerLyddanePropagator` has optional Orekit-term constructors and element
conversions (`newWithOrekitTerms`, `fromMeanElementsWithOrekitTerms`,
`brouwerLyddaneMeanElementsWithOrekitTerms`,
`brouwerLyddaneOsculatingElementsWithOrekitTerms`). Both expose mean and
osculating conversions, Cartesian states and sampled ephemerides.

## Orbit scoring, parameter estimation and reduced orbits

`scoreOrbit` compares a `PredictedSp3`, `BroadcastOrbit`, or
`OrbitTrajectory` against a precise SP3 reference. With the default inertial
triad, it uses a Hermite reference through up to 11 records in IERS
2010 GCRF with zero daily EOP corrections and direct subdaily tidal
corrections. Prediction horizons use elapsed SI seconds when the source
supplies the original UTC origin. Pass an `Iers2010EarthOrientationProvider` to
`scoreOrbitWithEarthOrientation` to use supplied EOP data. Orientation failures
carry the `OrbitScoreError` detail `earthOrientation`. Both functions use
finite-difference reference velocity for the Earth-fixed triad.
`scoreOrbitWithHermiteReference` also supports Hermite reference velocity
in the Earth-fixed triad. `rtnComponents` uses Orekit's QSW quaternion and
`tnwComponents` uses the tangential–normal–out-of-plane frame.
Reports include per-satellite and per-constellation horizon bins,
radial/transverse/normal errors, SISRE, clock errors and coverage counts.
Configure missing-data handling with `GapPolicy` and frame reconciliation with
`Sp3FrameReconciliationOptions`.

`fitInertialOrbitParameters`, `fitSp3EcefOrbitParameters`, and their formal
covariance variants (`fitInertialOrbitParametersWithFormalCovariance`,
`fitSp3EcefOrbitParametersWithFormalCovariance`, and their `*AndValidity`
forms) fit the initial state and selected named force parameters. The default
normalized-QR Gauss–Newton estimator with Dormand–Prince 8(5,3) reproduces
Orekit 13.1.10's batch estimator. `OrbitParameterFit.iterations` counts
Gauss–Newton steps and `maxIterations` defaults to 40.

The integration method is chosen automatically by default: Dormand–Prince
8(5,3) in state, variational and covariance propagation and with normalized QR,
Dormand–Prince 5(4) with column-scaled. `integrator: "dp54"` selects
Dormand–Prince 5(4) everywhere and `"rk4"` RK4.
`integratorOptions.method` names a method and takes precedence, and
`integratorOptions.integrationSelector: IntegrationSelector.Automatic` states the
automatic choice. A field that the method does not read is refused unless it has
its default value: `relTol` and `initialStepS` with Dormand–Prince 8(5,3), whose
accuracy `absTol` sets, and `absTol`, `relTol`, `minStepS` and `maxStepS` with RK4.
Dormand–Prince 5(4) reads all of them. Use
`NormalizedQrOptions` to customize normalized QR. To restore the 4.2.0
estimator and integrator settings, select `OrbitParameterEstimator.columnScaled()`
with `integrator: "dp54"`, use the standard
`IntegratorOptions` defaults (`absTol: 1e-9`, `minStepS: 1e-6` and
`maxStepS: 3600` in place of the fit-specific defaults), and set
`maxIterations: 25`.

Formal fits return
`FormalOrbitParameterFit` with `FormalOrbitParameterCovariance`, `sigma(name)`,
and `correlation(first, second)`. Its `evaluations` getter reports Orekit's
evaluation count, including the seed evaluation for normalized QR. For
column-scaled fits, it returns `undefined`. The estimate's epoch and any
initial-state seed use TDB. State-only precise-orbit fits (`fitSp3PreciseOrbit`,
`fitSp3EcefPreciseOrbit`, `fitSp3EcefPreciseOrbits`,
`fitAllSp3EcefPreciseOrbits`, `fitPreciseEphemerisSampleOrbit`) default to
`OrbitFitEstimator.Auto` (normalized Gauss–Newton QR with automatic
trust-region recovery); pass `estimator: OrbitFitEstimator.NormalizedQr`,
`OrbitFitEstimator.TrustRegion`, or `orbitFitOptionsTrustRegion(linearSolve?)`
to select an estimator explicitly.

Compact secular reduced-orbit models expose structured elements via
`ReducedOrbitElements` and `ReducedOrbit.orbitElements` (alongside the packed
`Float64Array` on `ReducedOrbit.elements`). `fitGcrsTrustRegion` fits secular
elements to inertial GCRS samples with caller-supplied diagonal parameter
scales, and `positionVelocityGcrsAtOffset` evaluates GCRS position and velocity
at an offset from the reference epoch. Failures from reduced-orbit fitting
and evaluation expose a typed `ReducedOrbitError` with a `detail` payload.
`fitReducedOrbitSource`, `fitPiecewiseReducedOrbitSource` and `driftSource` take
an `Sp3`, a `Tle` or an `Sgp4Satellite`, and `sampleReducedOrbitSource` gives the
samples they use. The `WithValidity` forms take the policy for epochs outside the
UT1 table.
Reduced-orbit fitting uses an unbounded trust-region reflective
algorithm with Reference BLAS/LAPACK 3.12.1. Default SPP uses RTKLIB demo5
`estpos` iteration and `solveSppWithDopplerVelocity` uses RTKLIB demo5 `estvel`
at the SPP fix, with the Earth-rotation term as the derivative of that of the
range (`earthRotation: "rtklibResdop"` states RTKLIB's). Multi-epoch static
positioning and source localization use a trust-region reflective solver with
netlib contraction disabled. These fits take the step of MINPACK's `lmpar`.
`subproblem: "scipy"` selects SciPy's step in `solveStatic`, `fitTle`,
`locateSource`, `locateSourceBatch`, the broadcast fits and the trajectory fit.

## RTKLIB reference positioning, ARAIM and chi-square quantiles

`solveRtklib` runs RTKLIB's single-frequency broadcast SPP estimator using
`RtklibEpoch`, `RtklibSppOptions`, and `RtklibFaultExclusion` (`Off`,
`OnFailure`, `Always`), returning `RtklibSppSolution` or throwing typed
`RtklibSppError` (`invalidInput`, `singular`, `iterationLimit`, `gdop`).
Companion helpers include `Sp3.positionRtklib`, `Sp3.transmitStateRtklib`,
`azimuthElevationRtklib`, `tryAzimuthElevationRtklib`, `dopRtklib`, and
`oceanTideLoadingRtklib`. For coincident positions, `azimuthElevationRtklib`
returns two NaNs and `tryAzimuthElevationRtklib` throws a `RangeError`.
`tryDopRtklib` accepts the same flat azimuth/elevation pairs in radians as
`dopRtklib` and throws for invalid geometry, too few satellites or a singular
system. `oceanTideLoading` uses HARDISP. `oceanTideLoadingArg2` evaluates
the 11-constituent ARG2 model on the same BLQ coefficients.

A single-point, static or fault-exclusion solve corrects the ionosphere and the
troposphere unless `corrections` states a switch as `false`. The ionosphere
coefficients come from the request, else from the broadcast product of the solve:

| System | Model |
|---|---|
| GPS | Klobuchar with the GPS coefficients (`klobuchar`) |
| BeiDou | the BeiDou model with the BeiDou coefficients (`beidouKlobuchar`), else as GPS |
| Galileo | NeQuick-G with the Galileo coefficients (`galileoNequick`), else as GPS; `galileoNequick: "gpsKlobuchar"` states the latter |
| QZSS, NavIC | Klobuchar with their own coefficients inside the area these are for, else as GPS |
| others | as GPS |

A solve over an SP3 product has no coefficients of its own, so its request states
them or turns the ionosphere off. Without any, the solve throws a
`PositioningError` for `klobuchar`. `klobucharGps20040101()` returns the
coefficients RTKLIB takes in this case. `metadata.ionosphereModels` of a solution
says which model corrected each system.

A solve over an `SbasCorrectedEphemeris` whose request states no coefficients takes
the ionosphere grid of the GEO, where the store holds one that is usable at the
receive time. It leaves out the satellites outside of the grid, so that it can have
too few. This holds for rows and for files; `solveWithFallback` takes the grid for its
solve on broadcast only. Stated coefficients, or for files a `galileoIonosphere` other
than `"broadcast"`, keep the models of the table. A row that
`sppInputsFromRinexObs` assembled with the grid has it as `sbasIono`, a handle to free.
With such a row as its request `solveWithFallback` takes the grid for the precise solve
too: leave `sbasIono` out of the request and state the row as `broadcastRequest` for a
precise solve without it. `solveRtklib` takes no grid; assemble its rows over the
navigation product.

`sppInputsFromRinexObs` and `solveSppFromRinexObs` accept
`galileoIonosphere: "broadcast"` (default), `"gpsKlobuchar"` or `"nequickG"`.
`"broadcast"` takes NeQuick-G where the product has Galileo coefficients for the
epoch and the GPS coefficients elsewhere. `"nequickG"` needs them for each epoch
with a Galileo pseudorange. A missing set raises
`MISSING_GALILEO_NEQUICK_COEFFICIENTS` with the epoch index. Each epoch label is read in the header's `TIME OF FIRST
OBS` time system (GPS time when blank; `GLO` is UTC) and converted to GPS time
and the source's query scale (`queryTimeScale`, `rinexSppReceiveTimeScale`); a
label without a target-scale epoch throws `PositioningError` with `detail.kind`
`"UNDEFINED_RECEIVE_TIME"`, `epochIndex`, `observationScale` and `targetScale`.
You can pass each assembled epoch directly to
`nav.solveBroadcast(epoch)`. It carries the broadcast coefficients, surface
meteorology and any robust weighting settings into the solve. `epoch`, the civil
receive label, has to be the instant of `tRxJ2000S`, in the time system of the
file or of the source; a solve refuses another instant with a `RangeError`. A
label that states `tRxJ2000S` itself preserves its fractional seconds.

Every solve, prediction and visibility function over an ephemeris takes any source: `Sp3`, `BroadcastEphemeris`,
samples, interpolants, SSR-corrected and SBAS-corrected ephemerides, or a
function of yours:

```js
const source = new EphemerisFunctionSource(
  (satellite, tJ2000S, remainderS) => {
    const state = myStates.at(satellite, tJ2000S + remainderS);
    return state && { positionEcefM: state.position, clockS: state.clock };
  },
  { timeScale: TimeScale.Gpst },
);
const solution = solveSpp(source, request);
source.free();
```

`null` stands for a satellite without a state. An exception of the function ends
the solve and is thrown as it is. `new IonosphereSetSource(source, { gps, galileo })`
adds ionosphere coefficients to a source. Free both like every handle; the source
inside stays yours. A function does not list its satellites: state `satellites`
where the others can be asked for all of theirs, as in
`gnssVisible(source, stationM, tJ2000S, { satellites: ["G05", "G07"] })`.

`solveSpp(source, request, { strategy })` solves in another operation order;
`describeEstimationStrategy("spp", strategy)` says which.

NeQuick-G is exact by default: the exact value of the published equations for the
given inputs, rounded once to the nearest double. One ray takes about 0.5 ms in
Node.js on an Apple M4. `nequickGArithmetic: "fast"` uses double
arithmetic and takes about half as long. Largest errors of `"fast"` found, by
kind of ray:

| Ray | Relative | TECU |
|---|---|---|
| random, from the ground to navigation satellites, ordinary activity | 2e-12 | 3e-11 |
| with a point just above a row of the MODIP grid | 4e-7 | 4e-6 |
| with an effective ionization level that cancels to nearly 0 | 1e-7 to 1e-4 | 3e-7 to 5e-5 |
| touching a height of 1000 km or 2000 km | 3e-10 | 5e-7 |
| next to the acceptance limit of an integration panel | 7e-3 | 0.52 |

They show the order of magnitude and are not bounds. None of the million random
rays met one of the other cases. A ray that touches the reference sphere can be
refused by one arithmetic and accepted by the other.

Set it on the object given to `nequickGStecTecu` and `nequickGDelayM`, on the
request of a single-point, batch, Doppler, placement, fallback, fault-exclusion
or static solve, in the options of a batch, or in the RINEX options or the solve
options of `solveSppFromRinexObs`. In the last three it applies to every epoch:

```js
const quick = nav.solveBroadcast({ ...request, nequickGArithmetic: "fast" });
const batch = solveSppFromRinexObs(nav, obs, {
  galileoIonosphere: "nequickG",
  nequickGArithmetic: "fast",
});
```

A static solve has one arithmetic: that of its options or of the epochs that state
one. Different stated values are refused.
`"fast"` is refused where the solve does not evaluate NeQuick-G: with
`"gpsKlobuchar"`, without Galileo coefficients or with an SBAS grid. With
`corrections.ionosphere: false` it may stay. Assembled epochs do not carry it: set it again in the request, as
`nav.solveBroadcast({ ...epoch, nequickGArithmetic: "fast" })`; otherwise the solve
is exact.

Every solve is synchronous and blocks its thread, and with it the event loop,
until it returns. Times on an Apple M4 in Node.js for a multi-GNSS epoch
with 39 satellites, 8 of them Galileo on NeQuick-G:

| Solve | `"exact"` | `"fast"` | `"exact"` in 4.7.0 |
|---|---|---|---|
| `solveBroadcast`, `solveSpp`, one epoch | 20 ms | 6 ms | 51 ms |
| `solveSppFromRinexObs`, two epochs | 28 ms | 17 ms | 102 ms |
| `solveSpp` with `robust` | 0.9 s | 0.6 s | 11 s |
| `solveStatic`, two epochs | 18 s | 10 s | 38 s |

The time grows with the number of Galileo satellites and of epochs. In a page or a
server, run long solves in a `Worker` (`node:worker_threads` in Node.js), which
loads the module itself, or set `nequickGArithmetic: "fast"`. A static solve is
long even then.

For RTCM observations, `sppInputsFromRtcmMsm(nav, messages, mapEpoch, options)`
checks the MSM masks and field widths before calling `mapEpoch(system, epochTime)`
for each reference station, system and raw epoch group. Return
`{ epoch, tRxJ2000S }` with the receive label in UTC and the receive time in
seconds since J2000, or `null` to skip the group. The label can name a valid
positive leap second, with seconds in [60, 61) at the end of a UTC day that
inserts one. A well-formed label that UTC does not contain, such as second 60
of an ordinary minute, throws `PositioningError` with `detail.kind`
`"OBSERVATION"` and `detail.cause.kind` `"INVALID_INPUT"`. A malformed field
(a negative or non-finite second, hour 24, minute 60, a date the calendar
lacks) or a non-finite `tRxJ2000S` throws `RangeError`.
The same SPP options apply, with the codes of `SignalPolicy.rtcmDefault()` by default.

```js
// resolveReceiveTime is yours: return { epoch, tRxJ2000S } or null to skip.
const rows = sppInputsFromRtcmMsm(
  nav,
  messages,
  (system, epochTime) => resolveReceiveTime(system, epochTime),
  { galileoIonosphere: "nequickG" },
);
const solutions = rows.map((row) => nav.solveBroadcast(row));
```

`pppFilterUpdate(state, covariance, design, innovation, noise)` updates the
first two `Float64Array` views in place. Their byte ranges must be disjoint
within the same allocation, including views of a cloned `SharedArrayBuffer`.
Synchronize access to shared output storage for the duration of the call.
For n states and m innovations,
the three matrices are column-major n × n, n × m and m × m respectively.
A `PppFilterError` leaves both buffers unchanged.

Keep one `RtklibRelpos` per baseline. For example, start a static filter with
`new RtklibRelpos({ mode: "static", baseEcefM })`.
Pass `update({ observations, roverFix })` the rover observations followed by
the base observations, each ordered by `rtklibSatelliteNumber(system, prn)`.
Use RINEX system letters, GPST `RtklibEpoch.parts()` times and one
azimuth/elevation pair per rover observation. Check `status` against
`RelposStatus` after each update. The float and fixed states have separate
column-major covariances. `rtklibSatelliteSystem` maps satellite numbers
from one through `rtklibMaxsat()` back to system and PRN.

```js
const relpos = new RtklibRelpos({
  mode: "static",
  baseEcefM,
});

for (const { observations, roverFix } of epochs) {
  relpos.update({ observations, roverFix });
  if (relpos.status === RelposStatus.Fixed) {
    console.log(relpos.positionEcefM, relpos.ratio);
  }
}
relpos.free();
```

ARAIM exposes algorithm selection and per-mode status reporting through
`AraimAlgorithm`, `araimAlgorithmDefault`, `FaultModeStatus`,
`araimWithAlgorithm`, and `araimDetailed`. The default `Conservative`
algorithm runs the two-pass EU-US Working Group C Reference ADD v3.1 MHSS
procedure up to `maxFaultOrder`. `MaastAutomatic` runs the same two-pass
procedure with the maximum fault order derived from the event probabilities
and `pThresholdUnmonitored`. `AddFirstPass` runs the single-pass ADD v3.1 /
v3.0 protection-level equations.

ARAIM results are exact for the given doubles and rounded once. With
`Conservative` and `MaastAutomatic`, `vplM` is the smallest double at which the
integrity equation holds and `hplM` is rounded up; all other numbers are rounded
to the nearest double. The order of the satellites does not matter. When the
satellites that remain without a fault mode give no position, for example
because all of them are at one elevation, the mode is not `monitorable`. If the
integrity allocation cannot be met, `available` is false and the levels are
infinite. If all satellites together give no position, the call throws `Error`
with `detail.kind = "insufficientGeometry"`.

An ARAIM call blocks the thread, and its time grows with the number of fault
modes. In Node.js on an Apple M4 core a solution takes about 0.2 ms for ten
satellites, 2 ms for thirty with 91 fault modes, 0.2 s for 5,900 fault modes and
5 s for 149,000. Levels that lie exactly at the jump of a fault mode and
symmetric skies take up to some tens of milliseconds more, and line-of-sight
components or nominal biases that are not zero but below `1e-120` up to about a
second. A list of fault modes that no memory can be reserved for throws `Error`
with `detail.kind = "numericalFailure"`.

ARAIM input limits: effective integrity and accuracy range sigmas must lie in
`[1e-30, 1e30]` m (`sigmaUraM <= 1e30` m), with largest-to-smallest integrity
and accuracy sigma ratios across the geometry each at most `1e15`, nominal
biases `bNomM` in `[0, 1e30]` m, and fault probabilities (`pSat`, `pConst`)
equal to `0` or in `[1e-100, 1)` (values outside throw `Error` with
`detail.kind = "invalidIsm"`). The accuracy sigma of a satellite must not be
above its integrity sigma. Integrity and continuity allocations
(`phmiTotal`, `phmiVert`, `phmiHor`, `pfaVert`, `pfaHor`,
`pThresholdUnmonitored`, `pEmt`) must be `0` where allowed (disabled axis —
not both `phmiVert` and `phmiHor` zero; zero `pThresholdUnmonitored` or
`pEmt`; or zero `pfaVert`/`pfaHor` when no fault modes are monitored) or in
`[1e-100, 1)`, with `phmiTotal > 0` (values outside throw `Error` with
`detail.kind = "invalidAllocation"`). `araimFaultModes` requires
`pThresholdUnmonitored` to be `0` or in `[1e-100, 1)`. `reliabilityAraim`
enforces only positive finite `elevationRad`, a matching ISM entry per row, and
effective integrity and accuracy range sigmas in `[1e-30, 1e30]` m with
accuracy at most integrity (plus finite positive combined variances when
effective sigmas are omitted), throwing `Error` with
`detail.kind = "invalidIsm"`, `"invalidAllocation"`, or
`"insufficientGeometry"`; it does not enforce `bNomM`, `pSat`/`pConst`, or the
`1e15` sigma-ratio limit.

`chi2Inv` and `chi2Isf` use the Cephes inverses with a compensated fallback
for non-finite arithmetic. Explicit implementations are available via
`chi2InvAccurate`, `chi2IsfAccurate`, `chi2InvCephes`, and `chi2IsfCephes`.
`chi2Inv(0, k)` and `chi2Isf(1, k)` return `0` for positive degrees of freedom.

## Eclipse and GNSS attitude

Earth and Moon eclipse functions return shadow fraction or illumination
status, including Orekit-convention lighting ratios
(`orekitEarthLightingRatioM`, `orekitMoonLightingRatioM`,
`orekitEarthMoonLightingRatioM`, `orekitEarthMoonShadowFractionM`) and
`SolarRadiationPressure.withPressureAndSpacecraft` /
`accelerationWithOrekitEclipseM`. Gradient functions return the derivative with
respect to the satellite position. `nominalYaw` uses Orekit 13.1.10's
vector-pair rotation for nominal yaw, and `dybAxes` evaluates instantaneous
solar axes. `GnssBlock` identifies satellite designs, and
`GnssAttitudeLaw.forBlock` and `GnssAttitudeLaw.galileoIovYawRate` construct
yaw laws.

Use `gnssAttitude(law, trajectory, tS)`, `gnssAttitudeBatch(law, trajectory,
epochsS)`, `gnssAttitudeWithTurnTiming(law, trajectory, tS, timing)`,
`gnssAttitudeBatchWithTurnTiming(law, trajectory, epochsS, timing)` (with
`TurnTiming.Geometric` or `TurnTiming.OrekitSingleEpoch`), a stateful geometric
`GnssAttitudeProvider` (`attitude`, `evaluation`, `attitudeBatch`,
`evaluationBatch`, `clearCache`, `law`), or a stateful
`OrekitGnssAttitudeProvider` (`attitude`, `attitudeBatch`)
handle to evaluate yaw along an `OrbitAttitudeTrajectory`. `gnssAttitude`
uses geometric turn timing. Both `gnssAttitude`
and `trajectory.sample(tS)` take TDB seconds past J2000. The sample contains
GCRF satellite position, velocity and Sun position in metres and metres per
second. Analytic and numerical inputs must already be in GCRF. Earth-fixed
positions must align with the provider's ITRF.

Construct the trajectory with `fromSp3`, `fromBroadcast`, `fromOrbitSource`,
`fromEcksteinHechler`, `fromBrouwerLyddane` or `fromDenseOutput`.
`fromOrbitSource` accepts `PredictedSp3`, `BroadcastOrbit` and
`OrbitTrajectory`, or their shared `asOrbitSource()` handles.
For Earth-fixed sources, omitting the orientation argument selects the
default TDB provider. The trajectory retains its orbit data and a share of
any supplied `Iers2010EarthOrientationProvider`. The original handles can
be reused or freed after construction.

Use `withDeEphemeris` to supply JPL DE Sun positions and
`withVelocityHalfStepS` to set the velocity difference interval to twice
the specified half step on the Earth-fixed source's time axis. Choose a
half step that reaches an adjacent epoch for a node-only source.
`sample` returns `undefined` if a sample is unavailable. A yaw law may also
need samples at nearby epochs and can throw `GnssAttitudeError`.

For continuous numerical output, pass `{ denseOutput: true }` to
`propagateTo(tEnd, options)` or `propagateToWithContext(tEnd, context, options)`
on a `StatePropagator` configured with
`integratorOptions: { method: IntegrationMethod.DormandPrince54 }`.
Pass the result's `dense` handle to
`OrbitAttitudeTrajectory.fromDenseOutput`. The handle's `coverageTdbSeconds()`
returns the chronological `[start, end]` bounds as a `Float64Array` or
`undefined` for empty output. Free the result and its returned handles when
finished with them. Dormand–Prince 8(5,3), which is the automatic choice, has no
continuous solution: `dense` is `undefined`, and `points` holds the state at the
end of every accepted step. State `IntegrationMethod.DormandPrince54` for a
continuous solution.

Classes that have core value equality expose `equals(other)`. Return values
owned by a class use `free()` or `Symbol.dispose`: the caller frees every handle
it created or got. A call copies a handle that it takes as an option. Typed failures carry
the engine message and structured `kind` and `detail` properties.

## Capabilities

The package provides these APIs:

- **Orbit propagation:** SGP4 from TLE and OMM, numerical propagation with a
  composable force model (spherical-harmonic geopotential to selectable degree
  and order, Sun/Moon third-body, solar radiation pressure, relativistic
  correction, space-weather-driven atmospheric drag) and orbital decay
  estimation with a post-decay validity latch, Kepler two-body propagation,
  batch constellation propagation, pass prediction (including full-precision
  `ExactSatellitePass` search via `findExactPasses`, `findExactPassesBatch`,
  `Tle.findExactPasses`, `Sgp4Satellite.findExactPasses`, and
  `Constellation.exactPasses`), look angles (including full-precision
  `ClockInstant` queries via `lookAngleAtInstant`, `lookAngleBatchAtInstants`,
  `lookAngleArcAtInstants`, and `lookAngleArcsAtInstants`), coverage, and
  batch least-squares orbit fitting against precise ephemerides (including
  terrestrial-frame SP3 through the Earth-orientation chain) with a
  per-satellite residual ledger.
- **GNSS positioning:** SPP, public `solveStatic` multi-epoch static
  positioning with covariance, leave-one-out redundancy diagnostics, and
  robust weighting, RINEX observation to SPP helpers
  (`sppInputsFromRinexObs`, `sppInputsFromRtcmMsm`, and `solveSppFromRinexObs`
  over `BroadcastEphemeris`, `Sp3`, or delegating `RinexSppSource`), RTK
  (float/fixed, sequential/static arcs with receiver antenna PCO/PCV
  calibrations, structured static and sequential wide-lane fixed arcs), PPP
  (float/fixed, including SPP-seeded auto-init over any exposed ephemeris
  source with optional `PppRangeCorrections`), static PPP temporal-correlation
  covariance with calibrated day-length bounds, optional elevation cutoff,
  optional tropospheric-gradient estimation, DGNSS, moving-baseline RTK, DOP,
  velocity, RAIM over existing SPP solutions, broadcast-ephemeris FDE (with
  SBAS ionosphere grid and full solution-validation limits), and a
  Huber-reweighted SPP driver that runs fault detection and exclusion
  (RAIM/FDE) with iterative reweighting.
- **Integrity and error bounds:** direct post-solve RAIM fault detection,
  multi-constellation ARAIM protection levels,
  SBAS protection levels (DO-229), per-observation reliability (minimal
  detectable bias, internal/external), observability classification
  (`GeometryQuality`, `GeometryQualityThresholds`, `classifyGeometryQuality`),
  normal-tail and 2×2 ellipse utilities (`errorEllipse2x2`,
  `errorEllipse2x2Unit`, `metricSigma`, `metricCross`, `erfcInv`, `normalQ`,
  `normalQInv`), numerical tolerances (`tolerances` constants), and
  covariance-derived error metrics (CEP, R95, SEP, error ellipse) that report
  wide or flagged bounds for weak geometry rather than fabricated confidence.
- **GNSS corrections and biases:** SBAS message decoding with SBAS-corrected
  ephemerides (`SbasCorrectedEphemeris`) and solves, Galileo HAS MT1 decoding,
  encoding, context management, and SSR ingestion (`decodeHasMt1`,
  `encodeHasMt1`, `HasMt1Context`, `ingestHasMt1WithReport`), RTCM SSR orbit
  and clock correction streams, RTCM 3 broadcast ephemeris decode for GPS
  (1019), GLONASS (1020), Galileo (1045/1046), BeiDou (1042), and QZSS (1044),
  each real-data validated, Bias-SINEX code and phase biases (DCB/OSB).
- **Timing, estimation, and geodesy:** Allan-family clock stability with
  power-law noise identification (IEEE 1139), scalar Kalman and alpha-beta
  trackers, CFAR detection thresholds, source localization (ToA/TDOA) of one
  event (`locateSource`) or of many with one sensor array (`locateSourceBatch`),
  station velocity (MIDAS) with trajectory fitting and step detection,
  repeating-geometry (sidereal) filtering, geodesic direct and inverse
  problems (Karney) on WGS84 or custom ellipsoids (`GeodesicEllipsoid`)
  including auxiliary arc, reduced length and both scales in
  `geodesicDirectDetailed` and `geodesicInverseDetailed`, geodesic polygons
  with holes, polylines, and `GeodesicPolygon` test-point queries
  (`geodesicPolygonAreaPerimeter`, `geodesicPolygonWithHolesAreaPerimeter`,
  `geodesicPolylineLength`), bounded linear least squares, NNLS, dense
  quadratic programming, and nonlinear trust-region subproblem/step-scaling
  options (`lsqLinearBvls`, `nnls`, `nnlsWithOptions`, `solveDenseQp`,
  `TrustRegionSubproblem`, `FiniteDiffScaling`), an epoch-aware terrestrial
  frame catalog (ITRF/ETRF Helmert sets and ITRF2014-PMM / ITRF2020-PMM plate
  motion via `plateVelocity`, `plateDisplacement`, `propagatePositionOnPlate`,
  and `transformBetweenEpochs`), and geoid grids (`.gtx`, NOAA `.bin`, ISG 2.0,
  EGM2008, EGM96, custom samples, `GeoidInterpolation`, no-data queries, and
  frame-checked conversions on `GeoidGrid`).
- **Ephemeris and time:** broadcast ephemeris and SP3 (load/interpolate/merge),
  RTKLIB 11-epoch orbit interpolation, up to 900 s past the records of a
  satellite with `withExtrapolate(true)`,
  linear clocks for parsed products and reconstructed samples, and configurable
  SP3 gap handling. `preciseEphemerisSamplesFromCubicClockSamples` and its
  `WithAccuracy` form build sample sources with SciPy `CubicSpline` clocks.
  By default, an intact orbit stencil can span irregular epoch intervals.
  Set a non-default `gapThresholdFactor` to restrict interpolation to
  contiguous arcs. Use window-scoped continuity checks
  (`checkContinuity`, `continuityVerdict`, `verifyContinuity`), whose verdict
  holds the whole `report` and whose `orbitResidualTolerance` states the
  tolerance of the residual check, source-agnostic
  precise ephemeris sampling (one sampling interface over SP3, broadcast, or
  caller-supplied samples), split-epoch satellite velocity queries
  (`velocitySelectedAtExactQuery`, `ssrVelocitySelectedAtExactQuery`,
  `sbasVelocitySelectedAtExactQuery`, `recordVelocityAtExactQueries`), query
  time-scale inspection (`queryTimeScale`, `ssrQueryTimeScale`,
  `sbasQueryTimeScale`, `rinexSppReceiveTimeScale`), optional-clock ephemeris
  reads (`positionOptionalClockSelectedAtJ2000S` and polymorphic
  `EphemerisSource` handles), broadcast ephemeris fitting and quantization
  (`fitBroadcastEphemeris`, `broadcastRecordFitAccuracy`,
  `quantizeBroadcastRecord`), prediction quality and continuity assessment
  (`assessPrediction`, `predictionContinuity`, `PredictionSpan`,
  `ReceiverGrid`), satellite maneuver and clock-jump detection
  (`sp3OrbitEvents`, `sp3ClockEvents`, `clockSeriesJumps`, `broadcastEvents`,
  `postEventBroadcastSeed`, `SatelliteEventReport`, `SatelliteTimeline`,
  `SatelliteEvent`, `PostEventSeed`), IGS SINEX satellite metadata (`parseSatMetadata`,
  `SatelliteMetadata`, `fromSatMetadataAt`, `mergeSatMetadataAt`,
  `datedRecords`), JPL SPK (DAF/.bsp) kernels (evaluating SPK segment types 1,
  2, 3, 5, 8, 9, 12, 13, 14, 15, 17, 18 subtypes 0–1, 19 subtypes 0–2, and 21
  in both DAF byte orders), scale-aware time (`Instant` with GMST/GAST and
  resolved TT/UT1/TDB, `TimeScales.fromTtSplit`, ISO 8601 / RFC 3339 codecs
  `parseIso8601` / `formatIso8601` / `Iso8601DateTime`, GPS coordinate
  seconds/days `GpsCoordSeconds` / `GpsCoordDays`, two-part MJD
  `ModifiedJulianDateSplit`, and CCSDS 301.0-B-4 CDS/CUC codecs
  `CcsdsCdsTime` / `CcsdsCucTime` / `decodeCcsdsCds` / `encodeCcsdsCds` /
  `decodeCcsdsCuc` / `encodeCcsdsCuc`; a `ClockInstant` converts to and from
  calendar time, day of the year, GNSS week, seconds since J2000 and unix time),
  Earth orientation
  parameters and leap-second file parsers (`parseFinals2000a`,
  `parseFinalsIau1980`, `parseEop20C04`, `parseEop14C04`,
  `parseLeapSecondsList`, `parseIersLeapSecondDat`, `parseTaiUtcDat`,
  `IgsErpFile`, `TimeTables`, `TimeScales`, `gcrsToItrsWithTables`,
  `itrsToGcrsWithTables`, `temeToGcrsWithTables`,
  `PolarMotionSeriesEarthOrientationProvider`, and `EarthOrientationProduct`
  catalog entries), and SEM/YUMA GNSS almanacs (`GnssAlmanac`,
  `AlmanacRecord`). `tryFindLeapSeconds` returns TAI minus UTC in seconds from
  1960 onward. `utcToTaiJd(part1, part2)` and `taiToUtcJd(part1, part2)`
  preserve the order of the two Julian date parts. UTC uses a quasi-Julian date.
- **Geometry and events:** reference frames (TEME, GCRS, ITRS, geodetic, ECEF,
  geocentric NEU basis, `ItrfPositionM`, `ItrfVelocityMS`, `temeToGcrsMatrix`,
  `gcrsToTeme`, `itrsToTopocentric`, and `temeToGcrsPositionCovariance`; the
  conversions between the GCRS and the ITRS take the polar motion of the
  caller), frame-tagged planetary and lunar
  body-fixed frames (`BodyFixedFrame`, `BodyFixedPositionKm`,
  `BodyFixedStateKm`, `BodyOrientation`, IAU WGCCRE 2015 `iauOrientation` /
  `iauOrientationAngles`, NAIF binary PCK Types 2/3/20 `BinaryPck` /
  `BinaryPckKernels` / `parseDafPck`, lunar PA/ME DE421 & DE440 frames
  `moonPaToMePosition` / `moonMeOrientationFromPck`, `BodyEllipsoid`,
  planetocentric/planetographic coordinates, `subObserverPointOnBody`,
  `surfaceIlluminationAngles`, and `BodySurfaceObserver` /
  `observeFromBodySurface`),
  relative motion in RIC/RTN/LVLH frames with Clohessy-Wiltshire propagation,
  look angles, eclipse and shadow geometry, eclipse and GNSS yaw-turn season
  planning (`eclipseSeasons`, `gnssTurnSeasons`, `gnssTurnLimits`,
  `constellationSeasonsSerial`, `seasonGeometry`), the crossings, extrema and
  state changes of a function of the caller (`EventFinder`, `bisectCrossing`),
  angular separation, position
  angle, phase angle, beta angle, conjunction screening (pairwise and
  catalog-wide via `screenTcaCatalog` and `defaultCatalogGridMemoryBytes`) with
  GCRS collision probability (`tcaCollisionProbability`), also with covariances
  propagated to the closest approach
  (`tcaCollisionProbabilityWithPropagatedCovariance`), initial orbit
  determination, Lambert transfer solutions, and orbital element / anomaly /
  equinoctial conversions (each result the double nearest to the exact value of
  the published equations), selective zonal-term
  Eckstein-Hechler propagation (`EcksteinHechlerTerms`).
- **Observational astronomy:** apparent places (astrometric and apparent
  RA/Dec plus topocentric azimuth/elevation with optional refraction) for the
  Sun, Moon, and any SPK body, also from the centre of the Earth
  (`apparentGeocentric`); Sun and Moon rise/set and meridian-transit finding;
  sub-solar and sub-observer points, day-night terminator, parallactic angle,
  satellite visual magnitude.
- **Almanac:** seasons, moon phases, lunar and solar eclipses (including
  split-Julian-date TT/TDB forms `seasonsJd`, `seasonsSpkJd`, `moonPhasesJd`,
  `moonPhasesSpkJd`, `moonPhaseDeg`, `moonPhaseDegJd`, `moonPhaseDegSpkJd`,
  `lunarSolarEclipsesJd`, and `lunarSolarEclipsesSpkJd`), planetary
  conjunctions and oppositions, Sun/Moon/planet meridian transits.
- **Neutral atmosphere:** NRLMSISE-00 neutral-atmosphere density and
  temperature (`atmosphereDensity`, `atmosphereSpaceWeatherDefaults`, Picone
  et al. 2002 / Hedin 1987; requires integer `year`, integer `doy` in
  `1..=366`, `latDeg` in `[-90, 90]`, `altKm` in `[0, 1000]`, and non-negative
  finite `f107`, `f107a`, and `ap`). The optional last argument `apArray` is
  the 3-hour magnetic history, seven non-negative finite Ap values as
  `SpaceWeatherTable.apArrayAt` and `apHistoryAt` return them: daily; current
  3 hours; 3, 6 and 9 hours before; mean from 12 to 33 hours before; mean from
  36 to 57 hours before. With it the density follows the history instead of
  the daily `ap`. A value that is not finite throws an `Error` with
  `detail.kind = "nonFiniteInput"`; any other violation, a fractional `year`
  or `doy` and a history without exactly seven values included, throws one
  with `"outOfDomain"`; `detail.field` names the input. Every finite result of
  the model is returned, a negative density included.
- **Ionosphere, troposphere and Earth models:**
  Klobuchar and NeQuick-G ionosphere (Galileo OS SIS ICD Issue 1.2), IONEX
  slant delay (with optional receiver `heightM` across single-query
  `Ionex.slantDelay` / `ionexSlantDelay` / `IonexSelection.slantDelay`,
  RTKLIB-epoch `ionexSlantDelayAtRtklibEpoch` / `ionexSlantDelayWithPolicyAtRtklibEpoch`,
  and batch `slantDelaysBatchResults` / `ionexSlantDelayResults`),
  troposphere models (`tropoZenithDelay` supporting Saastamoinen and
  altitude-scaled ZWD, `tropoMappingFactors` / `tropoMappingFactorsAtRtklibEpoch`
  supporting Niell and VMF1, `tropoSlantDelay` / `tropoSlantDelayAtRtklibEpoch`,
  `zwdZenithWetDelay`, and `tropoZwdDelayXyz`), batch and media-corrected
  observable prediction (`predictBatch`, `predictWithMedia`,
  `predictBatchWithMedia`, `PredictBatch`, `MediaPredictedObservables`,
  `PredictMediaBatch`), geoid
  undulation (`GeoidGrid`, `egm96Grid`), PROJ EGM96
  GTX interpolation with explicit fused/separate arithmetic and typed
  coordinate errors, solid Earth and pole tides, ocean tide loading, DTED
  terrain elevation lookup with batch queries, memory-mappable terrain stores
  (including `MmapTerrain.fromDtedTileList` and `MmapTerrain.fromDtedTree`),
  and terrain horizon masks (`horizonMask`, `HorizonMask`, `HorizonStation`,
  `HorizonEarthModel`).
  Terrain lookups interpolate bilinearly on GDAL posting coordinates, so a
  null neighbouring an interior posting can fail the lookup. Select
  `"nearestPosting"` to read the nearest sample.
- **RF link budget:** free-space path loss, EIRP, C/N0, antenna gain, Doppler
  shift and range rate.
- **GNSS/INS fusion:** strapdown mechanization with an error-state EKF (UKF
  option), loose and tight coupling, IGG-III loose updates, an RTS smoother,
  a serializable filter state, and field mode (zero-velocity and
  zero-angular-rate updates, non-holonomic constraints, per-fix-status
  weighting, IMU-to-body mounting matrix), all off by default.
- **Reference-station static solve:** rover and reference observations in, one
  station coordinate with covariance and typed per-mode errors out.
- **Scenario simulation:** deterministic synthetic observables plus a
  ground-truth error ledger from a versioned scenario; identical bytes for the
  same scenario and seed. The orbits come from the scenario, or from any
  ephemeris source that the caller holds.
- **Signal analysis:** closed-form BPSK/BOC spectra, spectral separation
  coefficients, DLL jitter, and multipath error envelopes against published
  constants, plus GPS C/A correlation helpers.
- **Format parsing and serialization:** TLE/OMM, CCSDS (OEM/OPM/CDM/TDM),
  RINEX observation/navigation/clock (including `BroadcastSelectionPolicy`,
  `BeidouSppSignal`, `ModernBroadcastRecord`, `ModernNavMessage`,
  `NavMessagePreference`, `BeidouSatelliteType`,
  `RinexNavFile.modernEphemerides`, `parseRinexSbasRecords`,
  `solveSppWithPlacementPseudoranges`,
  `DopplerEarthRotation`, `solveSppWithDopplerVelocityWithOptions`,
  `SbasIonoGrid`, `SbasIonoVarianceModel`, `lambdaIlsSearchWithOptions`, and
  `RelposOptions.hydrostaticTroposphere`), CRINEX (Hatanaka), SP3, IONEX,
  ANTEX, Bias-SINEX, RTCM, NMEA 0183 (`parseNmeaMessages`, `nmeaWriteGns`,
  `nmeaWriteHdt`, `nmeaWriteThs`, `nmeaWriteRot`, `nmeaWriteVtg`,
  `nmeaWriteGst`, `nmeaWriteProprietary`), SEM/YUMA GNSS almanacs, IGS ERP,
  and IERS EOP/leap-second tables.

The TDM surface preserves unknown unit labels with `TdmUnit`, supports
core-validated range-unit editing, and exposes core value equality through
`equals` on TDM class instances. See [docs/tdm.md](docs/tdm.md).

The binding adds no modeling of its own: every result is exactly what the engine
computes. Failures surface as the JS exception you would expect (`Error` for
engine rejections such as parse failures, non-converging solves, and SGP4 error
codes; `TypeError` for malformed input; `RangeError` for out-of-domain numbers).
Full signatures live in the bundled TypeScript declarations (`sidereon.d.ts`),
including the plain-object request types for ARAIM, RTK/PPP, fusion,
signal-analysis, and terrain protocols.

### Calendar and six-by-six covariance helpers

`secondOfDay(hour, minute, second)` returns the civil seconds since midnight.
`dayOfYear(year, month, day, hour, minute, second)` returns the fractional
civil day-of-year. These two civil helpers forward their raw fields directly to
the core civil implementations without `ProductDate` validation. In contrast,
`dataDayOfYear(year, month, day)` constructs a validated `ProductDate` and
returns its integer day-of-year; invalid product dates throw `RangeError` there.

The six-by-six covariance helpers take and return flat row-major
`Float64Array`s of length 36, with state order `[rX, rY, rZ, vX, vY, vZ]`:
`covariance6KmToM`, `covariance6MToKm`, and `interpolateCovariance6(a, b, u)`.
`eciToRtnCovariance6(covariance, positionKm, velocityKmS)` and
`rtnToEciCovariance6(covariance, positionKm, velocityKmS)` use length-3 flat
position and velocity arrays in km and km/s. Covariance validation,
PSD-preserving interpolation, and RTN frame construction are supplied by
`sidereon-core`; malformed shapes throw `TypeError`, invalid numeric inputs
throw `RangeError`, and undefined RTN frames throw an engine `Error`.

A few conventions to know: positions and state arrays cross as
`Float64Array` (multi-epoch arrays are flat row-major, `3 * epochCount`); SGP4
epoch grids are `BigInt64Array` of unix microseconds; SP3 query epochs are plain
numbers in seconds since J2000. Terrain-store and precise-interpolant 64-bit
checksums cross as JavaScript `bigint` values. Their attested Node path-open
methods require a `bigint` in the unsigned 64-bit range; `digestProvenance`
reports `"attested"` until `verify()` succeeds, then reports `"verified"`.

PPP also exposes `solvePppFloatEpoch`, the explicit-strategy
`solvePppAutoInitFloatWithStrategy` / `solvePppAutoInitFixedWithStrategy`
drivers, and `PppFloatSolution.equals` / `PppFixedSolution.equals`. Doppler
range-rate workflows use `predictRangeRateMS`,
`stationaryReceiverVelocityState`, and `solveVelocityLeastSquares`; their
inputs and results are plain structurally comparable TypeScript data.
`buildPppLookup`, `buildPppLookupWithValidity`, `buildPppLookupWithCodeBias`,
and `buildPppLookupWithValidityAndCodeBias` create owned correction tables for
`PppRangeCorrections` (including clock-datum code biases via `options.codeBias`
or explicit `BiasSet` and `CodeBiasOptions` arguments, and `codeBiasEnabled` on
`PppCorrectionLookup.fromCorrections`); `solvePppFloatWithCorrections` and
`solvePppFixedWithCorrections` apply those tables together with optional
receiver-antenna calibration, external satellite clocks, and satellite-clock
relativity.

`lookup.withSsrBiases(ssrEphemeris, epochs)` adds the code and phase biases of an
SSR store. Each observation has to state its `signals`. `report` of the result says
what was applied to each one, `lookup()` is the table for `PppRangeCorrections`, and
`continuity()` holds the arcs of the phase biases for the next epochs. Free all
three. A solve leaves out an observation without its bias and lists it in
`ssrBiasExclusions`.

Dual-frequency ionosphere workflows use `PppTecConfig` with
`pppEstimateTec`, `pppLevelSlantTecArc`, the code/phase slant-TEC helpers,
`pppThinShellMappingFunction`, and `pppIonosphericPiercePoint`. Result handles
provide core value equality and `toJSON()` returns their complete typed value.
`VMF_SITE_MAX_SAMPLES()` and `VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS()` report the
core VMF site-series limits.

Snapshot precise-positioning integrity uses `PppRaimConfig` with
`pppRaimGlobalTest`, `pppRaimGlobalTestWithGeometry`,
`pppRaimPerSatelliteStatistics`, and `pppRaimProtectionLevels`.
`pppFdeFloatEpoch` and `solvePppFloatEpochWithRaim` run the core SP3-backed
float solve and exclusion loop. These names retain the `ppp` prefix to remain
distinct from the package's range-domain `raim` and `raimFdeDesign` APIs.

Precise-positioning cycle-slip processing uses `PppCycleSlipConfig`,
`PppRunningMeanVariance`, and `PppSatelliteCycleSlipState` with
`pppUpdateMelbourneWubbena`, `pppUpdateGeometryFree`, and
`pppDetectCycleSlips`. The `ppp` prefix distinguishes this detector from the
released observable-domain `detectCycleSlips`. `preparePppWidelaneFixedEpochs`
delegates wide-lane fixing, ionosphere-free preparation, and slip policy to the
core; `splitPppFloatCycleSlipEpochs` returns the corresponding float ambiguity
arc identifiers. Exact gap epochs remain `ExactEpoch` values throughout.

Sequential precise positioning uses `PppKinematicConfig`, motion and
process-noise value classes, and a mutable `PppKinematicState`.
`predictKinematicState` and `correctKinematicState` drive that owned state
through the core filter; `solveKinematicPpp` returns per-epoch solutions.

### Integrity, RTK and fusion options

PPP snapshot RAIM protection levels are Brown fault-mode levels and require positive redundancy. `pppRaimProtectionLevelsWithWeights` accepts inverse-standard-deviation weights; `pppRaimFaultFreeAccuracyBounds` exposes the separate fault-free K × sigma × DOP bounds. `chi2Isf` accepts an upper-tail probability directly. Coverage grids provide checked `tryVisibleMask` and `tryAccessCounts`; the legacy methods are deprecated.

`araimSatelliteIsmModelAddV30` constructs the ADD v3.0 local-error model for supported constellations and reports `unsupportedConstellation` in the error detail when Appendix A does not cover a system. Joint innovation gating is available through `jointInnovationGateProbability` in `loose.updateOptions` and `tight.updateOptions` for EKF filters, and in `ukf` for UKF filters; correction reports include `jointInnovationGate`. The probability must be finite and strictly between zero and one, and a joint gate cannot be combined with a per-row `innovationGate`. Options for a different filter kind are refused.

`solveWideLaneFixedRtkArc` accepts dual-frequency arc epochs directly and supports one reference per constellation. `solveRtkArc` attaches an `RtkArcErrorDetail` to thrown errors; an update failure carries its specific `RtkUpdateErrorDetail`, including `missingAmbiguityColumn` and the ambiguity ID. RTK epoch results report `referenceSatelliteIds`, `elevationMaskedSatelliteIds`, `elevationMaskConverged`, and `releasedHolds`; hold reasons are `unheldReference` and `incompatibleWavelengths`.

The steps of an RTK solve can be called on their own: `prepareRtkCycleSlips` and `smoothRtkCode` give epochs that the arc solves take, `applyRtkElevationMask`, `rtkReferenceSatellites` and `rtkDoubleDifferences` show what a solve would use, and `startRtkFilter` with `updateRtkEpoch` runs the sequential filter one epoch at a time:

```js
let state = startRtkFilter({ G: "G30" }, { baselinePriorSigmaM: 100, ambiguityPriorSigmaM: 1000 });
for (const epoch of epochs) {
  const update = updateRtkEpoch(state, epoch, { baseM, model, wavelengthsM, offsetsM });
  state = update.state;
}
```

`updateTight`, `updateTightRecorded` and `updateTightTimeSync` of a `GnssInsFilter` take any ephemeris source; one that throws leaves the filter as it was. `linearizeErrorState`, `predictErrorStateCovariance`, `correctFusionStateEkf` and `correctFusionStateUkf` are the steps of the filter for a model or a measurement of yours.

PPP FDE status `untested` means a solve succeeded without positive redundancy. PPP RAIM error details distinguish `UNSUPPORTED_NONCENTRALITY` (the bias root exceeds the supported noncentrality), `UNSUPPORTED_DOF` (with `dof` and `max`), and `NUMERICAL_PROTECTION_LEVEL` (failure of the numerical probability calculation). SPP reports invalid measurements as `nonFinitePseudorange` or `nonPositivePseudorange`; GDOP validation failures use `DEGENERATE_GEOMETRY_GDOP`. A PPP posterior variance factor is an estimate only when `posteriorVarianceFactorEstimated` is true.

FDE applies `maxGdop` and solution validation limits to every candidate solution. Every receiver solve that takes an SPP request (`solveSpp`, `solveBroadcast`, `solveSppSbas`, `solveSppBatch`, `solveStatic`, `dgnssSolve`, the Doppler, placement, exact-epoch and fallback solves, and `fde`) accepts `maxPdop`, `maxGdop`, `minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM`, nested `validation` (`SolutionValidationOptionsInput`) and `coarseSearchSeeds`. Without them a solve refuses a receiver radius outside 6,344,752 m to 8,378,137 m, a residual RMS above 10 km and a rank-deficient geometry; pass wide limits to accept such a fix. In `solveSppBatch` each epoch keeps the limits, `coarseSearchSeeds` and `withGeodetic` it states, and an option stated for the whole batch replaces that of the epochs. `solveStatic` has one set of limits for all epochs. `sppPolicy` of the PPP auto-init options holds those of the code solutions that start the PPP solve. `solveRtklib` returns what RTKLIB returns and has none. `Sp3.checkContinuity`, `Sp3.continuityVerdict`, and `mergeSp3` (`verifyContinuity`) also accept an explicit maximum speed bound (`{ explicitMaxSpeedMS }` / `explicitMaxSpeedMS`).

## Live demo

The interactive demo at [sidereon.dev](https://sidereon.dev) runs on this exact
package: every computation happens client-side in your browser via this wasm
build.

## Links

- **Engine and core repo:** https://github.com/neilberkman/sidereon
- **Live demo:** https://sidereon.dev
- **Sibling interfaces:** sidereon-python (PyPI), sidereon-c, sidereon-go, sidereon-ex (Hex).
  One validated engine, the same numbers in every language.

## License

MIT
