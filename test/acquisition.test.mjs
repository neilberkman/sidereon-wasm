// Decisions for product fetches: the address rules follow the case table shared
// with the engine, and product sets with open and stated format versions follow
// the engine's rule. No request is sent.

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  CommonIssuePlan,
  GnssExactProductSet,
  catalogSourceAction,
  centerAbsenceIsFailure,
  maxProductRedirects,
  productCacheLayoutRoot,
  productIdentity,
  productRequestTarget,
  resolveProductRedirect,
  summarizeCatalogSources,
} from "../pkg-node/sidereon.js";
import { fixtureJson } from "./helpers.mjs";

const table = fixtureJson("acquisition/product_redirect_cases.json");

function decision(call) {
  try {
    const { url, host, credentials, upgradedFromHttp } = call();
    assert.ok(url.startsWith("https://"), url);
    return { url, host, credentials, upgraded_from_http: upgradedFromHttp };
  } catch (error) {
    assert.equal(error.name, "ProductRequestRefusalError", error.message);
    assert.equal(error.kind, error.detail.kind);
    return { refusal: error.detail.kind.toLowerCase() };
  }
}

test("addresses follow the case table", () => {
  assert.equal(maxProductRedirects(), table.max_redirects);
  assert.ok(table.first_requests.length > 20 && table.redirects.length > 100);
  for (const { name, source, url, expect } of table.first_requests) {
    assert.deepEqual(
      decision(() => productRequestTarget(source, url)),
      expect,
      name,
    );
  }
  for (const { name, source, current, location, redirects_followed, expect } of table.redirects) {
    // An empty location stands for a missing header.
    for (const value of location === "" ? ["", null, undefined] : [location]) {
      assert.deepEqual(
        decision(() => resolveProductRedirect(source, current, value, redirects_followed)),
        expect,
        name,
      );
    }
  }
});

test("redirect flows end as the case table says", () => {
  for (const { name, source, url, locations, expect } of table.flows) {
    const requested = [productRequestTarget(source, url)];
    let refusal = null;
    for (const [followed, location] of locations.entries()) {
      assert.equal(refusal, null, "only the last location is refused");
      const result = decision(() =>
        resolveProductRedirect(source, requested.at(-1).url, location, followed),
      );
      if (result.refusal) refusal = result.refusal;
      else requested.push(result);
    }
    assert.deepEqual(
      requested.map((target) => target.url),
      expect.urls,
      name,
    );
    assert.deepEqual(
      requested.map((target) => target.credentials),
      expect.credentials,
      name,
    );
    assert.equal(refusal, expect.refusal ?? null, name);
  }
});

test("a refusal holds no part of the address and invalid arguments are refused", () => {
  const secret = "https://user:secret@cddis.nasa.gov/a?code=private";
  assert.throws(
    () => productRequestTarget("nasa_cddis", secret),
    (error) => !/secret|private|cddis/.test(`${error} ${JSON.stringify(error.detail)}`),
  );
  const current = "https://cddis.nasa.gov/a";
  assert.throws(() => productRequestTarget("cddis", current), TypeError);
  for (const followed of [-1, 0.5, NaN]) {
    assert.throws(() => resolveProductRedirect("nasa_cddis", current, "/b", followed), RangeError);
  }
  assert.deepEqual(
    decision(() => resolveProductRedirect("nasa_cddis", current, "/b", 1000)),
    { refusal: "too_many_redirects" },
  );
});

test("the source list continues after everything but a rejection", () => {
  const outcomes = ["notPublished", "offlineMiss", "retired", "notCarried", "unavailable"];
  for (const outcome of outcomes) assert.equal(catalogSourceAction(outcome), "continue");
  assert.equal(catalogSourceAction("rejected"), "stop");
  assert.throws(() => catalogSourceAction("missing"), TypeError);

  for (const [list, summary] of [
    [[], null],
    [["notPublished", "offlineMiss"], { kind: "absent" }],
    [["notCarried", "notPublished"], { kind: "absent" }],
    [["notCarried", "notCarried"], { kind: "failed", attempt: 0 }],
    [["notPublished", "retired"], { kind: "failed", attempt: 1 }],
    [["retired", "unavailable"], { kind: "failed", attempt: 1 }],
    [["unavailable", "notPublished", "rejected"], { kind: "failed", attempt: 2 }],
  ]) {
    assert.deepEqual(summarizeCatalogSources(list), summary, list.join());
  }
});

test("center absence reasons separate failures from missing products", () => {
  for (const [reason, failed] of [
    ["no_candidate", false],
    ["catalog_unavailable", false],
    ["offline_cache_miss", false],
    ["product_not_published", false],
    ["checksum_mismatch", true],
    ["http_status", true],
    ["unclassified", true],
  ]) {
    assert.equal(centerAbsenceIsFailure(reason), failed, reason);
  }
  assert.throws(() => centerAbsenceIsFailure("late"), TypeError);
});

// Runs a plan against the issues each center has, as "day/issue".
function select(centers, requirement, has, target = new Date("2026-10-30T13:00:00Z")) {
  const plan = new CommonIssuePlan(centers, target, requirement);
  const asked = [];
  for (;;) {
    const step = plan.step();
    if (step.kind !== "probe") return { step, asked };
    asked.push(`${step.center} ${step.day}/${step.issue}`);
    const held = has[step.center];
    plan.record(
      step,
      held === "failed"
        ? "failed"
        : held.includes(`${step.day}/${step.issue}`)
          ? "available"
          : "absent",
    );
  }
}

test("a common issue plan finds the newest issue the centers share", () => {
  const all = ["30/1200", "30/0600"];
  const late = { igs_ult: all, esa_ult: ["30/0600"] };
  const { step, asked } = select(["igs_ult", "esa_ult"], "all", late);
  assert.deepEqual(step, {
    kind: "selected",
    year: 2026,
    month: 10,
    day: 30,
    issue: "0600",
    available: ["igs_ult", "esa_ult"],
  });
  assert.deepEqual(asked, [
    "igs_ult 30/1200",
    "esa_ult 30/1200",
    "igs_ult 30/0600",
    "esa_ult 30/0600",
  ]);

  const one = select(["igs_ult", "esa_ult"], 1, late).step;
  assert.deepEqual([one.issue, one.available], ["1200", ["igs_ult"]]);
  const failed = select(["igs_ult", "esa_ult"], "all", { ...late, esa_ult: "failed" }).step;
  assert.deepEqual([failed.issue, failed.available], ["1200", ["igs_ult"]]);
  const none = select(["igs_ult", "esa_ult"], "all", { igs_ult: [], esa_ult: [] }).step;
  assert.deepEqual(none, { kind: "exhausted" });

  // `wum_nrt` takes part with its hourly issues: 1300 is its alone.
  const hourly = { wum_nrt: ["30/1300", "30/1200"], igs_ult: all };
  const near = select(["wum_nrt", "igs_ult"], "all", hourly).step;
  assert.deepEqual([near.issue, near.available], ["1200", ["wum_nrt", "igs_ult"]]);
  assert.equal(select(["wum_nrt"], "all", hourly).step.issue, "1300");

  // A target within the last second before an issue does not reach it.
  const before = new Date("2026-10-30T11:59:59.999Z");
  assert.equal(select(["igs_ult"], "all", { igs_ult: all }, before).step.issue, "0600");
});

test("a common issue plan refuses invalid requests and unexpected outcomes", () => {
  const target = new Date("2026-10-30T13:00:00Z");
  const kind = (expected) => (error) =>
    error.name === "CommonIssueError" && error.detail.kind === expected;
  assert.throws(() => new CommonIssuePlan(["igs"], target, "all"), kind("NO_ISSUE_CENTERS"));
  for (const count of [0, 2]) {
    assert.throws(
      () => new CommonIssuePlan(["igs_ult"], target, count),
      kind("INVALID_REQUIREMENT"),
    );
  }
  assert.throws(() => new CommonIssuePlan(["igs_ult"], target, "any"), TypeError);
  assert.throws(() => new CommonIssuePlan(["igs_ult"], new Date(NaN), "all"), TypeError);
  assert.throws(() => new CommonIssuePlan(["unknown"], target, "all"), TypeError);

  const plan = new CommonIssuePlan(["igs_ult", "esa_ult"], target, "all");
  const step = plan.step();
  assert.throws(
    () => plan.record({ ...step, center: "esa_ult" }, "available"),
    kind("UNEXPECTED_OUTCOME"),
  );
  assert.throws(() => plan.record(step, "late"), TypeError);
  assert.deepEqual(plan.step(), step);
});

const FAMILIES = [
  {
    name: "IONEX",
    open: productIdentity("cod_prd1", "ionex", 2026, 10, 30),
    versions: ["IONEX-1.0", "IONEX-1.1"],
    alternatives: ["IONEX-1.1", "IONEX-1.0"],
  },
  {
    name: "SP3",
    open: productIdentity("esa_ult", "sp3", 2026, 10, 30, undefined, "1800"),
    versions: ["SP3-c", "SP3-d"],
    alternatives: ["SP3-d", "SP3-c", "SP3-b", "SP3-a"],
  },
];

function permutations(list) {
  if (list.length < 2) return [list];
  return list.flatMap((item, i) =>
    permutations([...list.slice(0, i), ...list.slice(i + 1)]).map((rest) => [item, ...rest]),
  );
}

test("product sets treat an identity without a format version as open", () => {
  for (const { name, open: o, versions } of FAMILIES) {
    const [c, d] = versions.map((version) => o.withFormatVersion(version));
    for (const [number, expected, available, message] of [
      [1, [o], [c], null],
      [4, [c], [d], /missing: .*unexpected: /],
      [5, [c], [o], /missing: .*unexpected: /],
      [7, [o], [c, d], /matches more than one available product/],
      [11, [o, c], [c], /missing: .*any format version/],
      [13, [o, c], [c, d], null],
    ]) {
      for (const wanted of permutations(expected)) {
        for (const found of permutations(available)) {
          const set = new GnssExactProductSet();
          for (const identity of wanted) set.addExpected(identity);
          for (const identity of found) set.addAvailable(identity);
          if (message === null) set.validate();
          else assert.throws(() => set.validate(), message, `${name} case ${number}`);
        }
      }
    }
  }
});

test("format versions relate identities, cache keys and paths", () => {
  assert.equal(productCacheLayoutRoot(), "products/v1");
  for (const { open, versions, alternatives } of FAMILIES) {
    const stated = open.withFormatVersion(versions[0]);
    const other = open.withFormatVersion(versions[1]);
    assert.equal(open.formatVersion, undefined);
    assert.equal(stated.formatVersion, versions[0]);
    assert.equal(stated.officialFilename, open.officialFilename);
    assert.equal(stated.withoutFormatVersion().cacheKey, open.cacheKey);
    assert.notEqual(stated.cacheKey, open.cacheKey);
    assert.throws(() => open.withFormatVersion(""), Error);

    assert.equal(open.isSatisfiedBy(stated), true);
    assert.equal(open.isSatisfiedBy(open), true);
    assert.equal(stated.isSatisfiedBy(open), false);
    assert.equal(stated.isSatisfiedBy(other), false);
    assert.equal(open.isServedByCached("direct", "direct", stated), true);
    assert.equal(open.isServedByCached("direct", "nasa_cddis", stated), false);
    assert.throws(() => open.isServedByCached("direct", "mirror", stated), TypeError);

    assert.deepEqual(
      open.cacheLookupAlternatives().map((identity) => identity.formatVersion),
      alternatives,
    );
    assert.deepEqual(
      stated.cacheLookupAlternatives().map((identity) => identity.cacheKey),
      [open.cacheKey],
    );
    assert.equal(
      stated.cacheProductRelpath("nasa_cddis"),
      `products/v1/nasa_cddis/${open.family}/${stated.cacheKey}/${open.officialFilename}`,
    );
  }
  assert.deepEqual(productIdentity("cod", "clk", 2026, 7, 12).cacheLookupAlternatives(), []);
});
