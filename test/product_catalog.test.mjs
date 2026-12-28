// The product catalog, the candidates of a request, and terrain, space weather and stations.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";

const NOON = new Date(Date.UTC(2026, 6, 12, 13, 30));
const DAY = [2026, 7, 12];

test("the catalog of the centers", () => {
  const centers = s.analysisCenters();
  const catalog = s.productCatalog();
  assert.deepEqual(catalog.map(({ center }) => center).toSorted(), centers.toSorted());
  for (const { center, rootUrl, host, protocol, products, issues } of catalog) {
    assert.ok(rootUrl.startsWith(`${protocol}://${host}`), rootUrl);
    assert.ok(issues.every((issue) => /^\d{4}$/.test(issue)));
    for (const product of products) {
      assert.deepEqual(s.productConvention(center, product.family), product);
      assert.equal(s.defaultSample(center, product.family), product.defaultSample);
      s.requireOpenMirror(center, product.family);
    }
  }
  const byCenter = Object.fromEntries(catalog.map((entry) => [entry.center, entry]));
  assert.equal(byCenter.cod_prd2.predictionHorizonDays, 2);
  assert.equal(byCenter.cod.publisher, s.productIdentity("cod", "sp3", ...DAY).publisher);
  assert.ok(byCenter.igs_ult.issues.includes("1200"));
  const orbits = s.productTypes().find(({ family }) => family === "sp3");
  assert.deepEqual(orbits, {
    family: "sp3",
    contentCode: "ORB",
    extension: "SP3",
    kind: "sampled",
  });

  assert.throws(() => s.productConvention("cod_prd1", "sp3"));
  assert.throws(() => s.productConvention("nobody", "sp3"), TypeError);
  assert.throws(() => s.defaultSample("cod", "obs"), TypeError);
});

test("products without an open mirror", () => {
  const closed = s.noOpenMirrors();
  assert.ok(closed.length > 0);
  for (const { center, family } of closed) {
    assert.throws(() => s.requireOpenMirror(center, family));
  }
  assert.throws(() => s.requireOpenMirror("nobody", "sp3"), TypeError);
});

test("dates and GPS weeks", () => {
  assert.deepEqual(s.productGpsWeek(...DAY), { week: 2427, dayOfWeek: 0 });
  assert.deepEqual(s.productDateFromGpsWeek(2427, 0), { year: 2026, month: 7, day: 12 });
  assert.deepEqual(s.productDateFromGpsWeek(0, 0), { year: 1980, month: 1, day: 6 });
  assert.throws(() => s.productDateFromGpsWeek(2427, 7));
  assert.throws(() => s.productGpsWeek(1979, 1, 1));
  assert.throws(() => s.productGpsWeek(2026, 2, 30));
});

test("the issues of a center with several a day", () => {
  const issues = s.ultraIssueCandidates("esa_ult", NOON);
  assert.deepEqual(issues[0], { year: 2026, month: 7, day: 12, issue: "1200" });
  const label = ({ year, month, day, issue }) => (year * 10000 + month * 100 + day) * 1e4 + +issue;
  assert.deepEqual(
    issues,
    issues.toSorted((a, b) => label(b) - label(a)),
  );
  assert.throws(() => s.ultraIssueCandidates("cod", NOON));

  assert.deepEqual(s.latestUltraIssue("esa_ult", NOON), issues[0]);
  const available = [{ ...issues[2], center: "esa_ult" }, issues[1]];
  assert.deepEqual(s.latestUltraIssue("esa_ult", NOON, available), issues[1]);
  assert.throws(() => s.latestUltraIssue("esa_ult", NOON, []));
  const latest = s.latestUltraSp3("esa_ult", NOON, null, available);
  assert.deepEqual([latest.family, latest.issue], ["sp3", issues[1].issue]);
  assert.equal(
    latest.officialFilename,
    s.productIdentity(
      "esa_ult",
      "sp3",
      issues[1].year,
      issues[1].month,
      issues[1].day,
      null,
      issues[1].issue,
    ).officialFilename,
  );
});

test("the locations of an issue", () => {
  const overlap = s.ultraSp3Locations("gfz_ult", 2021, 5, 15, "0000");
  assert.equal(overlap.length, 2);
  assert.ok(overlap[0].pattern.startsWith("primary_"));
  assert.notEqual(overlap[0].sample, overlap[1].sample);
  for (const { filename, url, sample, span } of overlap) {
    assert.ok(filename.includes(`_${span}_${sample}_ORB.SP3`));
    assert.ok(url.includes(filename));
  }
  assert.throws(() => s.ultraSp3Locations("cod", 2021, 5, 15, "0000"));
});

test("the dates of ionosphere maps", () => {
  const dates = s.gimDateCandidates("cod", ...DAY, 2);
  assert.deepEqual(
    dates.map(({ day }) => day),
    [12, 11, 10],
  );
  assert.deepEqual([s.predictedDayOffset("cod_prd1"), s.predictedDayOffset("cod_prd2")], [0, 1]);
  assert.equal(s.gimDateCandidates("cod_prd2", ...DAY, 0)[0].day, 13);
  assert.throws(() => s.gimDateCandidates("igs_ult", ...DAY, 2));
});

test("the first published product of any family", () => {
  const products = [
    s.productIdentity("igs", "sp3", ...DAY),
    s.productIdentity("esa_ult", "sp3", ...DAY, null, "1200"),
    s.productIdentity("cod_rap", "ionex", ...DAY),
    s.productIdentity("igs", "nav", ...DAY),
  ];
  const listing = (names) =>
    names.map((name) => `-rw-r--r-- 1 ftp ftp 1000 Jul 13 01:00 ${name}`).join("\n");
  const names = products.map((product) => `${product.officialFilename}.gz`);
  products.forEach((_, i) => {
    assert.equal(s.resolveFirstPublished(products, listing(names.slice(i))), i);
  });
  assert.equal(s.resolveFirstPublished(products, listing(["OTHER.gz"])), undefined);
  assert.equal(products[0].family, "sp3");
  assert.throws(() => s.resolveFirstPublished([], listing(names)), TypeError);
});

test("station observations", () => {
  const { filename, url, ...rest } = s.stationObservationFile("WTZR00DEU", 2024, 2, 29);
  assert.equal(filename, "WTZR00DEU_R_20240600000_01D_30S_MO.crx");
  assert.ok(url.endsWith(`/2024/060/${filename}.gz`));
  assert.deepEqual(rest, {
    ...{ station: "WTZR00DEU", year: 2024, month: 2, day: 29 },
    ...{ sample: "30S", protocol: "https" },
  });
  assert.match(s.stationObservationFile("WTZR00DEU", ...DAY, "01S").filename, /_01S_/);
  assert.throws(() => s.stationObservationFile("WTZR", ...DAY));
});

test("space weather products", () => {
  const { rootUrl, host, protocol } = s.spaceWeatherSource();
  assert.ok(rootUrl.startsWith(`${protocol}://${host}`));
  for (const [product, name] of [
    ["sw_all", "SW-All.csv"],
    ["sw_last5", "SW-Last5Years.csv"],
  ]) {
    assert.equal(s.spaceWeatherFilename(product), name);
    assert.equal(s.spaceWeatherArchiveUrl(product), `${rootUrl}/${name}`);
    assert.equal(s.spaceWeatherCacheRelpath(product), `space-weather/${name}`);
  }
  assert.throws(() => s.spaceWeatherFilename("sw"), TypeError);
});

test("terrain tiles", () => {
  assert.deepEqual(s.terrainTileIndex(36.5, -106.5), { latIndex: 36, lonIndex: -107 });
  assert.deepEqual(s.terrainTileIndex(90, 180), { latIndex: 89, lonIndex: 179 });
  assert.equal(s.skadiTileId(36, -107), "N36W107");
  assert.deepEqual(s.parseSkadiTileId("S01E010"), { latIndex: -1, lonIndex: 10 });
  assert.equal(s.skadiBand(-1), "S01");
  const { rootUrl, compression } = s.skadiSource();
  assert.equal(compression, "gzip");
  assert.equal(s.skadiArchiveUrl(36, -107), `${rootUrl}/skadi/N36/N36W107.hgt.gz`);
  assert.equal(s.dtedBlockDir(36, -107), "n30_w100");
  assert.equal(
    s.dtedCacheRelpath(36, -107),
    `${s.dtedBlockDir(36, -107)}/${s.dtedTileFilename(36, -107)}`,
  );
  assert.throws(() => s.parseSkadiTileId("n36w107"));
  assert.throws(() => s.skadiTileId(90, 0));
  assert.throws(() => s.skadiTileId(1.5, 0));
  assert.throws(() => s.terrainTileIndex(91, 0));
});

test("an SRTM tile as DTED", () => {
  const rows = 3601;
  const hgt = new Uint8Array(rows * rows * 2);
  const view = new DataView(hgt.buffer);
  const set = (row, column, height) => view.setInt16(2 * (row * rows + column), height);
  set(rows - 1, 0, 123);
  set(0, rows - 1, -45);
  set(rows - 1, 1, -32768);
  const dted = s.hgtToDted(36, -107, hgt);
  // MIL-PRF-89020B: the headers take 3428 bytes, and a record of a meridian has 8 bytes
  // before its heights, from south to north, and 4 after them.
  const record = 12 + 2 * rows;
  assert.equal(dted.length, 3428 + rows * record);
  assert.equal(new TextDecoder().decode(dted.subarray(0, 20)), "UHL11070000W0360000N");
  const height = (column, row) => {
    const at = 3428 + column * record + 8 + 2 * row;
    return (dted[at] << 8) | dted[at + 1];
  };
  assert.equal(height(0, 0), 123);
  assert.equal(height(rows - 1, rows - 1), 0x8000 | 45);
  assert.equal(height(1, 0), 0xffff);
  assert.equal(height(5, 5), 0);
  assert.throws(() => s.hgtToDted(36, -107, hgt.subarray(2)));
  assert.throws(() => s.hgtToDted(90, 0, hgt));
});
