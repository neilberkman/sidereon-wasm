// Time-of-closest-approach finding / screening / Pc over
// sidereon_core::astro::tca. The two objects are the ISS and a synthetic copy in
// a different orbital plane (RAAN shifted), so their relative range oscillates
// and the finder brackets several local minima over the window. Window bounds
// cross as unix-microsecond UTC stamps (bigint).

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  findTcaCandidates,
  findTcaConjunctions,
  screenTcaCandidates,
  screenTcaConjunctions,
} from "../pkg-node/sidereon.js";

// TLE checksum: sum of digits (minus signs count 1) mod 10, in the last column.
function tleChecksum(body68) {
  let sum = 0;
  for (const ch of body68) {
    if (ch >= "0" && ch <= "9") sum += Number(ch);
    else if (ch === "-") sum += 1;
  }
  return sum % 10;
}
const fixTle = (line) => {
  const body = line.slice(0, 68);
  return body + tleChecksum(body);
};

const PRIMARY_L1 = "1 25544U 98067A   26168.18949189  .00009113  00000+0  17172-3 0  9996";
const PRIMARY_L2 = "2 25544  51.6332 300.0813 0004737 195.1146 164.9702 15.49273435571752";
// Same satellite, RAAN 300.0813 -> 200.0813 (columns 18-25), checksum fixed.
const SECONDARY_L1 = PRIMARY_L1;
const SECONDARY_L2 = fixTle(
  "2 25544  51.6332 200.0813 0004737 195.1146 164.9702 15.49273435571752",
);

const START = BigInt(Date.UTC(2026, 5, 17, 0, 0, 0)) * 1000n;
const END = BigInt(Date.UTC(2026, 5, 17, 6, 0, 0)) * 1000n;

test("findTcacandidates brackets the relative-range minima over the window", () => {
  const candidates = findTcaCandidates(
    { line1: PRIMARY_L1, line2: PRIMARY_L2 },
    { line1: SECONDARY_L1, line2: SECONDARY_L2 },
    START,
    END,
    undefined,
  );
  assert.ok(candidates.length >= 1);
  for (const c of candidates) {
    assert.equal(c.relativePositionKm.length, 3);
    assert.equal(c.relativeVelocityKmS.length, 3);
    assert.ok(Number.isFinite(c.missDistanceKm) && c.missDistanceKm >= 0);
    assert.ok(Number.isFinite(c.tcaJd));
    assert.ok(c.tcaSecondsSinceWindowStart >= 0);
    // miss distance is the norm of the relative position.
    const norm = Math.hypot(...c.relativePositionKm);
    assert.ok(Math.abs(norm - c.missDistanceKm) < 1e-6);
  }
});

test("findTcaConjunctions evaluates a finite Pc at each TCA", () => {
  const conjunctions = findTcaConjunctions(
    { line1: PRIMARY_L1, line2: PRIMARY_L2 },
    { line1: SECONDARY_L1, line2: SECONDARY_L2 },
    START,
    END,
    { hardBodyRadiusKm: 0.02, method: "foster_equal_area" },
    undefined,
  );
  assert.ok(conjunctions.length >= 1);
  for (const c of conjunctions) {
    assert.ok(Number.isFinite(c.pc) && c.pc >= 0 && c.pc <= 1);
    assert.ok(Number.isFinite(c.missKm));
    assert.ok(Number.isFinite(c.candidate.missDistanceKm));
  }
});

test("screenTcaCandidates catches hits below a large threshold and none below a tiny one", () => {
  const big = screenTcaCandidates(
    { line1: PRIMARY_L1, line2: PRIMARY_L2 },
    [{ line1: SECONDARY_L1, line2: SECONDARY_L2 }],
    START,
    END,
    1e9,
    undefined,
  );
  assert.ok(big.length >= 1);
  for (const hit of big) {
    assert.equal(hit.secondaryIndex, 0);
    assert.ok(hit.candidate.missDistanceKm <= 1e9);
  }

  const tiny = screenTcaCandidates(
    { line1: PRIMARY_L1, line2: PRIMARY_L2 },
    [{ line1: SECONDARY_L1, line2: SECONDARY_L2 }],
    START,
    END,
    1e-6,
    undefined,
  );
  assert.equal(tiny.length, 0);
});

test("screenTcaConjunctions returns Pc-tagged screening hits", () => {
  const hits = screenTcaConjunctions(
    { line1: PRIMARY_L1, line2: PRIMARY_L2 },
    [{ line1: SECONDARY_L1, line2: SECONDARY_L2 }],
    START,
    END,
    1e9,
    { hardBodyRadiusKm: 0.02 },
    undefined,
  );
  assert.ok(hits.length >= 1);
  for (const hit of hits) {
    assert.equal(hit.secondaryIndex, 0);
    assert.ok(Number.isFinite(hit.conjunction.pc));
    assert.ok(Number.isFinite(hit.conjunction.candidate.missDistanceKm));
  }
});

test("findTcaCandidates rejects a malformed TLE via the engine", () => {
  assert.throws(() =>
    findTcaCandidates(
      { line1: "garbage", line2: "garbage" },
      { line1: SECONDARY_L1, line2: SECONDARY_L2 },
      START,
      END,
      undefined,
    ),
  );
});

test("a screening names the secondary that fails", () => {
  const good = { line1: SECONDARY_L1, line2: SECONDARY_L2 };
  // The whole orbit lies inside the Earth.
  const decayed = {
    line1: PRIMARY_L1,
    line2: fixTle(`${PRIMARY_L2.slice(0, 52)}17.90000000${PRIMARY_L2.slice(63)}`),
  };
  const noTle = { line1: "no line", line2: "no line" };
  const window = [START, END, 1e9];
  const screenings = [
    (rows, primary = { line1: PRIMARY_L1, line2: PRIMARY_L2 }) =>
      screenTcaCandidates(primary, rows, ...window, undefined),
    (rows, primary = { line1: PRIMARY_L1, line2: PRIMARY_L2 }) =>
      screenTcaConjunctions(primary, rows, ...window, { hardBodyRadiusKm: 0.02 }, undefined),
  ];
  for (const screen of screenings) {
    for (const [failing, kind] of [
      [decayed, "propagate"],
      [noTle, "init"],
    ]) {
      for (let index = 0; index < 4; index += 1) {
        const rows = [good, good, good, good];
        rows[index] = failing;
        assert.throws(
          () => screen(rows),
          ({ name, message, detail }) => {
            assert.equal(name, "TcaError");
            assert.match(message, new RegExp(`^secondary ${index}: `));
            assert.equal(detail.secondaryIndex, index);
            assert.deepEqual([detail.kind, detail.object], [kind, "secondary"]);
            if (kind === "propagate") assert.deepEqual(detail.cause, { kind: "sgp4", code: 6 });
            return true;
          },
        );
      }
    }
    assert.throws(
      () => screen([good], noTle),
      ({ detail }) => detail.object === "primary" && !("secondaryIndex" in detail),
    );
  }
});
