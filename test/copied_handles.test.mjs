// The handles that a call takes in an array stay with the caller.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as s from "../pkg-node/sidereon.js";

const fixture = (name) => readFileSync(new URL(`fixtures/${name}`, import.meta.url));
const sp3 = () => s.loadSp3(fixture("sp3/g02_ecef_two_epoch.sp3"));
const ionex = () => s.loadIonex(fixture("synthetic_2map_7x7.20i"));
// Read here: a freed map in the list is refused by selectIonex, not by this getter.
const IONEX_EPOCH = ionex().mapEpochsJ2000S[0];
const LINE_1 = "1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993";
const LINE_2 = "2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106";

const CALLS = {
  mergeSp3: [sp3, (list) => s.mergeSp3(list, {}).sp3.epochCount],
  selectIonex: [ionex, (list) => s.selectIonex(list, IONEX_EPOCH).metadata.kind],
  encodeRinexNav: [
    () => s.parseRinexNavRecords(fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"))[0],
    (list) => s.encodeRinexNav(list),
  ],
  CompositeForceModel: [
    () => new s.EmpiricalRtnAcceleration().asForceModel(),
    (list) => new s.CompositeForceModel(list) instanceof s.CompositeForceModel,
  ],
  ScoreEpochs: [
    () => s.ClockInstant.fromSplitJulianDate(s.TimeScale.Utc, 2459025, 0),
    (list) => s.ScoreEpochs.instants(list) instanceof s.ScoreEpochs,
  ],
  coverageLookAngles: [
    () => new s.GroundStation(52, 13, 0),
    (list) =>
      Array.from(
        s.coverageLookAngles([new s.Tle(LINE_1, LINE_2)], list, 1530648000000000n).lookAngle(0, 0),
      ),
  ],
};

for (const [name, [handle, call]] of Object.entries(CALLS)) {
  test(`${name} copies the handles of its array`, () => {
    const list = [handle()];
    const first = call(list);
    assert.deepEqual(call(list), first);
    list[0].free();
    assert.throws(() => call(list), /wrong type|freed|live|moved value/);
  });
}
