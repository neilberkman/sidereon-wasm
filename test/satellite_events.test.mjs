import { test } from "node:test";
import assert from "node:assert/strict";

import {
  ClockSample,
  FitTarget,
  GnssSystem,
  NavMessage,
  SatelliteEventKind,
  TimeScale,
  UntestedReason,
  broadcastEvents,
  clockSeriesJumps,
  loadRinexNav,
  loadSp3,
  postEventBroadcastSeed,
  sp3ClockEvents,
  sp3OrbitEvents,
  timeScaleAbbrev,
} from "@neilberkman/sidereon";
import { f64Bits, fixture, fixtureJson } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json");
const seedOracle = fixtureJson("rtklib_ephpos_post_event_seed.json");
const encoder = new TextEncoder();
const decoder = new TextDecoder();

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function oracleBits(hexStr) {
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  view.setBigUint64(0, BigInt("0x" + hexStr), false);
  return view.getFloat64(0, false);
}

const KIND_MAP = {
  Maneuver: SatelliteEventKind.Maneuver,
  ClockJump: SatelliteEventKind.ClockJump,
  Outage: SatelliteEventKind.Outage,
};

const REASON_MAP = {
  TooFewSamples: UntestedReason.TooFewSamples,
  GapTooLong: UntestedReason.GapTooLong,
  FitFailed: UntestedReason.FitFailed,
  ClockGap: UntestedReason.ClockGap,
  BroadcastExtrapolation: UntestedReason.BroadcastExtrapolation,
  IsolatedDataSet: UntestedReason.IsolatedDataSet,
  RunEnd: UntestedReason.RunEnd,
  ToleranceAboveMaximum: UntestedReason.ToleranceAboveMaximum,
  NoOrbitLimits: UntestedReason.NoOrbitLimits,
};

function assertEvidenceMatches(actual, expected, label) {
  assert.equal(actual.kind, expected.kind, `${label}.kind`);
  switch (expected.kind) {
    case "sp3ManeuverFlag":
    case "sp3ClockEventFlag":
      assert.equal(actual.records, expected.records, `${label}.records`);
      break;
    case "productDisagreement":
      eqBits(actual.separationM, expected.separationM, `${label}.separationM`);
      eqBits(actual.boundM, expected.boundM, `${label}.boundM`);
      break;
    case "holdOutResidual":
      eqBits(actual.residualM, expected.residualM, `${label}.residualM`);
      eqBits(actual.toleranceM, expected.toleranceM, `${label}.toleranceM`);
      break;
    case "arcFitResidual":
      eqBits(actual.rms3dM, expected.rms3dM, `${label}.rms3dM`);
      eqBits(actual.boundM, expected.boundM, `${label}.boundM`);
      assert.equal(actual.samples, expected.samples, `${label}.samples`);
      break;
    case "broadcastHealth":
      assert.equal(actual.health, expected.health, `${label}.health`);
      assert.equal(actual.records, expected.records, `${label}.records`);
      break;
    case "broadcastUpload":
      eqBits(actual.toeOffsetS, expected.toeOffsetS, `${label}.toeOffsetS`);
      break;
    case "broadcastOrbitStep":
      eqBits(actual.separationM, expected.separationM, `${label}.separationM`);
      eqBits(actual.boundM, expected.boundM, `${label}.boundM`);
      eqBits(actual.semiMajorAxisStepM, expected.semiMajorAxisStepM, `${label}.semiMajorAxisStepM`);
      eqBits(actual.alongTrackDeltaVMS, expected.alongTrackDeltaVMS, `${label}.alongTrackDeltaVMS`);
      break;
    case "broadcastClockStep":
      eqBits(actual.stepS, expected.stepS, `${label}.stepS`);
      eqBits(actual.boundS, expected.boundS, `${label}.boundS`);
      break;
    case "clockSeriesStep":
      eqBits(actual.stepS, expected.stepS, `${label}.stepS`);
      eqBits(actual.noiseS, expected.noiseS, `${label}.noiseS`);
      eqBits(actual.thresholdSigmas, expected.thresholdSigmas, `${label}.thresholdSigmas`);
      break;
    default:
      assert.fail(`unexpected evidence kind ${expected.kind}`);
  }
}

function assertSizeMatches(actual, expected, label) {
  if (expected === null) {
    assert.equal(actual, null, `${label} null`);
    return;
  }
  assert.notEqual(actual, null, `${label} non-null`);
  assert.equal(actual.kind, expected.kind, `${label}.kind`);
  eqBits(actual.value, expected.value, `${label}.value`);
}

function assertEventMatches(actual, expected, label) {
  assert.equal(actual.satellite, expected.satellite, `${label}.satellite`);
  assert.equal(actual.kind, KIND_MAP[expected.kind], `${label}.kind`);
  eqBits(actual.startJ2000S, expected.startJ2000S, `${label}.startJ2000S`);
  if (expected.endJ2000S === null) {
    assert.equal(actual.endJ2000S, undefined, `${label}.endJ2000S open`);
  } else {
    assert.equal(typeof actual.endJ2000S, "number", `${label}.endJ2000S ended`);
    eqBits(actual.endJ2000S, expected.endJ2000S, `${label}.endJ2000S`);
  }
  const ev = actual.evidence;
  assert.equal(ev.length, expected.evidence.length, `${label}.evidence.length`);
  for (let i = 0; i < ev.length; i++) {
    assertEvidenceMatches(ev[i], expected.evidence[i], `${label}.evidence[${i}]`);
  }
  assertSizeMatches(actual.size, expected.size, `${label}.size`);
}

function assertArcsMatch(actual, expected, label) {
  assert.equal(actual.length, expected.length, `${label}.length`);
  for (let i = 0; i < actual.length; i++) {
    assert.equal(actual[i].satellite, expected[i].satellite, `${label}[${i}].satellite`);
    eqBits(actual[i].startJ2000S, expected[i].startJ2000S, `${label}[${i}].startJ2000S`);
    eqBits(actual[i].endJ2000S, expected[i].endJ2000S, `${label}[${i}].endJ2000S`);
    eqBits(actual[i].durationS, expected[i].durationS, `${label}[${i}].durationS`);
  }
}

function assertTimelineMatches(actual, expected, label) {
  assert.equal(actual.satellite, expected.satellite, `${label}.satellite`);
  eqBits(actual.firstJ2000S, expected.firstJ2000S, `${label}.firstJ2000S`);
  eqBits(actual.lastJ2000S, expected.lastJ2000S, `${label}.lastJ2000S`);
  const events = actual.events;
  try {
    assert.equal(events.length, expected.events.length, `${label}.events.length`);
    for (let i = 0; i < events.length; i++) {
      assertEventMatches(events[i], expected.events[i], `${label}.events[${i}]`);
      const clean = actual.cleanHistoryAfterS(i);
      const expClean = expected.cleanHistoryAfterS[i];
      if (expClean === null) {
        assert.equal(clean, undefined, `${label}.cleanHistoryAfterS(${i})`);
      } else {
        eqBits(clean, expClean, `${label}.cleanHistoryAfterS(${i})`);
      }
    }
    assert.equal(
      actual.cleanHistoryAfterS(events.length),
      undefined,
      `${label}.cleanHistoryAfterS(oob)`,
    );
  } finally {
    for (const ev of events) ev.free();
  }

  const untested = actual.untested;
  assert.equal(untested.length, expected.untested.length, `${label}.untested.length`);
  for (let i = 0; i < untested.length; i++) {
    eqBits(untested[i].startJ2000S, expected.untested[i].startJ2000S, `${label}.untested[${i}].s`);
    eqBits(untested[i].endJ2000S, expected.untested[i].endJ2000S, `${label}.untested[${i}].e`);
    assert.equal(
      untested[i].reason,
      REASON_MAP[expected.untested[i].reason],
      `${label}.untested[${i}].reason`,
    );
  }

  assertArcsMatch(actual.eventFreeArcs(FitTarget.Orbit), expected.arcsOrbit, `${label}.orbit`);
  assertArcsMatch(actual.eventFreeArcs(FitTarget.Clock), expected.arcsClock, `${label}.clock`);
  assertArcsMatch(
    actual.eventFreeArcs(FitTarget.OrbitAndClock),
    expected.arcsOrbitAndClock,
    `${label}.orbitAndClock`,
  );
}

function assertReportMatches(actual, expected, label) {
  assert.equal(timeScaleAbbrev(actual.timeScale), expected.timeScale, `${label}.timeScale`);
  assert.deepEqual(actual.satellites, expected.satellites, `${label}.satellites`);
  for (const sat of expected.satellites) {
    using tl = actual.timeline(sat);
    assert.notEqual(tl, undefined, `${label}.timeline(${sat})`);
    assertTimelineMatches(tl, expected.timelines[sat], `${label}.${sat}`);
  }
  const allEvents = actual.events();
  try {
    assert.equal(allEvents.length, expected.events.length, `${label}.events.length`);
    for (let i = 0; i < allEvents.length; i++) {
      assertEventMatches(allEvents[i], expected.events[i], `${label}.events[${i}]`);
    }
  } finally {
    for (const ev of allEvents) ev.free();
  }
  assertArcsMatch(actual.eventFreeArcs(FitTarget.Orbit), expected.arcsOrbit, `${label}.arcsOrbit`);
  assertArcsMatch(actual.eventFreeArcs(FitTarget.Clock), expected.arcsClock, `${label}.arcsClock`);
  assertArcsMatch(
    actual.eventFreeArcs(FitTarget.OrbitAndClock),
    expected.arcsOrbitAndClock,
    `${label}.arcsOrbitAndClock`,
  );
}

function assertSeedMatches(actual, expected, probeAfterS, probeBeforeS, label) {
  assert.equal(actual.satellite, expected.satellite, `${label}.satellite`);
  eqBits(actual.epochJ2000S, expected.epochJ2000S, `${label}.epochJ2000S`);
  assert.ok(actual.positionEcefM instanceof Float64Array, `${label}.positionEcefM Float64Array`);
  assert.ok(actual.velocityEcefMS instanceof Float64Array, `${label}.velocityEcefMS Float64Array`);
  assert.equal(actual.positionEcefM.length, 3);
  assert.equal(actual.velocityEcefMS.length, 3);
  for (let i = 0; i < 3; i++) {
    eqBits(actual.positionEcefM[i], expected.positionEcefM[i], `${label}.pos[${i}]`);
    eqBits(actual.velocityEcefMS[i], expected.velocityEcefMS[i], `${label}.vel[${i}]`);
  }
  eqBits(actual.clockS, expected.clockS, `${label}.clockS`);
  eqBits(actual.clockDriftSS, expected.clockDriftSS, `${label}.clockDriftSS`);
  eqBits(actual.toeJ2000S, expected.toeJ2000S, `${label}.toeJ2000S`);
  eqBits(actual.transmittedJ2000S, expected.transmittedJ2000S, `${label}.transmittedJ2000S`);
  eqBits(actual.postEventJ2000S, expected.postEventJ2000S, `${label}.postEventJ2000S`);
  if (expected.issue === null) {
    assert.equal(actual.issueOfData, null, `${label}.issueOfData`);
  } else {
    assert.deepEqual(
      actual.issueOfData,
      { message: NavMessage.GpsLnav, issue: expected.issue },
      `${label}.issueOfData`,
    );
  }
  if (expected.svAccuracyM === null) {
    assert.equal(actual.svAccuracyM, undefined, `${label}.svAccuracyM`);
  } else {
    eqBits(actual.svAccuracyM, expected.svAccuracyM, `${label}.svAccuracyM`);
  }
  eqBits(actual.broadcastHistoryS, expected.broadcastHistoryS, `${label}.broadcastHistoryS`);
  eqBits(
    actual.historySAt(probeAfterS),
    expected.historyAtProbeAfterS,
    `${label}.historySAt(after)`,
  );
  eqBits(
    actual.historySAt(probeBeforeS),
    expected.historyAtProbeBeforeS,
    `${label}.historySAt(before)`,
  );
}

test("sp3OrbitEvents, sp3ClockEvents, broadcastEvents, and combine match engine bit-for-bit on G03 2024-01-05", () => {
  const ref = goldens.satelliteEvents;
  using day4 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));
  using nav005 = loadRinexNav(fixture("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"));

  using orbitReport = sp3OrbitEvents([day4, day5, day6]);
  assertReportMatches(orbitReport, ref.sp3Orbit, "sp3Orbit");
  assert.equal(orbitReport.timeScale, TimeScale.Gpst);
  assert.equal(orbitReport.timeline("G99"), undefined);

  // Calling with 3 arguments (explicit trailing undefined) still clones handles non-consumingly.
  using orbitReport3Arg = sp3OrbitEvents([day4, day5, day6], undefined, undefined);
  assert.equal(orbitReport3Arg.equals(orbitReport), true);

  // Sp3 handles remain live and reusable for sp3ClockEvents.
  using clockReport = sp3ClockEvents([day4, day5, day6]);
  assertReportMatches(clockReport, ref.sp3Clock, "sp3Clock");

  using clockReport3Arg = sp3ClockEvents([day4, day5, day6], undefined, undefined);
  assert.equal(clockReport3Arg.equals(clockReport), true);

  // Verify timelines() and eventsOf() + string label inputs.
  const timelines = orbitReport.timelines();
  try {
    assert.equal(timelines.length, 3);
    assert.equal(timelines[0].satellite, "G03");
    const maneuvers = timelines[0].eventsOf(SatelliteEventKind.Maneuver);
    const maneuversByLabel = timelines[0].eventsOf("maneuver");
    const jumps = timelines[0].eventsOf("clockJump");
    try {
      assert.equal(maneuvers.length, 1);
      assert.equal(maneuversByLabel.length, 1);
      assert.equal(maneuvers[0].equals(maneuversByLabel[0]), true);
      assert.equal(jumps.length, 0);
    } finally {
      for (const e of maneuvers) e.free();
      for (const e of maneuversByLabel) e.free();
      for (const e of jumps) e.free();
    }
    assert.deepEqual(
      timelines[0].eventFreeArcs("orbit"),
      timelines[0].eventFreeArcs(FitTarget.Orbit),
    );
    assert.deepEqual(
      timelines[0].eventFreeArcs("orbitAndClock"),
      timelines[0].eventFreeArcs(FitTarget.OrbitAndClock),
    );
  } finally {
    for (const tl of timelines) tl.free();
  }

  // Broadcast events (default and maxExtrapolationS = 0).
  using brdcDefault = broadcastEvents(nav005);
  assertReportMatches(brdcDefault, ref.broadcastDefault, "broadcastDefault");

  using brdcNoExtrap = broadcastEvents(nav005, {
    maxExtrapolationS: 0.0,
    satellites: { kind: "system", system: GnssSystem.Gps },
  });
  assertReportMatches(brdcNoExtrap, ref.broadcastNoExtrap, "broadcastNoExtrap");

  // Combine reports without consuming inputs.
  using combinedOrbitBrdc = orbitReport.combine(brdcDefault);
  assertReportMatches(combinedOrbitBrdc, ref.combinedOrbitBroadcast, "combinedOrbitBroadcast");

  using combinedOrbitClock = orbitReport.combine(clockReport);
  assertReportMatches(combinedOrbitClock, ref.combinedOrbitClock, "combinedOrbitClock");
  assert.equal(orbitReport.satellites.length, 3);
  assert.equal(brdcDefault.satellites.length, 3);

  // Options: disabling gapFit skips the arc-fit event across the G03 gap.
  using noGapFit = sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    gapFit: null,
  });
  using g03NoGap = noGapFit.timeline("G03");
  assert.equal(g03NoGap.events.length, 0);

  // Ultra-rapid SP3 pair with explicit satellite selection and gapFit disabled.
  using ult1800 = loadSp3(fixture("sp3/IGS0OPSULT_20261311800_02D_15M_ORB_2245_0415.SP3"));
  using ult0000 = loadSp3(fixture("sp3/IGS0OPSULT_20261320000_02D_15M_ORB_2145_0415.SP3"));
  using ultOrbit = sp3OrbitEvents([ult1800, ult0000], {
    satellites: { kind: "satellites", satellites: ["G01", "G02"] },
    gapFit: null,
  });
  assertReportMatches(ultOrbit, ref.ultOrbitSelected, "ultOrbitSelected");
});

test("clockSeriesJumps accepts ClockSample handles, plain objects, and Float64Array series bit-for-bit", () => {
  const ref = goldens.satelliteEvents.clockSeriesSynthetic;
  const handles = [];
  const plain = [];
  const epochs = new Float64Array(40);
  const clocks = new Float64Array(40);

  for (let i = 0; i < 40; i++) {
    const elapsedS = 30.0 * i;
    const stepS = i > 20 ? 5.0e-9 : 0.0;
    const epoch = 7.5e8 + elapsedS;
    const clock = 1.0e-4 + 1.0e-11 * elapsedS + stepS;
    handles.push(new ClockSample(epoch, clock));
    plain.push({ epochJ2000S: epoch, clockS: clock });
    epochs[i] = epoch;
    clocks[i] = clock;
  }

  try {
    using tlHandles = clockSeriesJumps("G03", handles);
    using tlPlain = clockSeriesJumps("G03", plain);
    using tlPacked = clockSeriesJumps("G03", { epochsJ2000S: epochs, clocksS: clocks });

    assertTimelineMatches(tlHandles, ref, "clockSeries.handles");
    assert.equal(tlPlain.equals(tlHandles), true);
    assert.equal(tlPacked.equals(tlHandles), true);

    // ClockSample handles are not consumed.
    assert.equal(handles[0].epochJ2000S, 7.5e8);
    assert.equal(handles[0].clockS, 1.0e-4);
    using copy0 = new ClockSample(7.5e8, 1.0e-4);
    assert.equal(handles[0].equals(copy0), true);
  } finally {
    for (const h of handles) h.free();
  }
});

function jan2024(day, hour, minute, second = 0) {
  return (Date.UTC(2024, 0, day, hour, minute, 0) - Date.UTC(2000, 0, 1, 12, 0, 0)) / 1000 + second;
}

test("postEventBroadcastSeed matches RTKLIB ephpos oracle and engine bit-for-bit", () => {
  const ref = goldens.satelliteEvents;
  using day4 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));
  using nav005 = loadRinexNav(fixture("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"));

  using brdcReport = broadcastEvents(nav005);
  using g03BrdcTl = brdcReport.timeline("G03");
  const brdcEvents = g03BrdcTl.events;
  using orbitReport = sp3OrbitEvents([day4, day5, day6]);
  using g03OrbitTl = orbitReport.timeline("G03");
  const orbitEvents = g03OrbitTl.events;

  const probeAfterS = jan2024(5, 18, 30, 18.0);
  const probeBeforeS = jan2024(5, 12, 0, 0.0);

  try {
    const maneuver = brdcEvents[0];
    const sp3Gap = orbitEvents[0];

    assert.equal(seedOracle.cases.length, 4);
    for (let i = 0; i < seedOracle.cases.length; i++) {
      const c = seedOracle.cases[i];
      const epochS = c[0] + oracleBits(c[1]);
      const requested = i > 0 ? epochS : undefined;
      using seed = postEventBroadcastSeed(nav005, maneuver, requested);
      using omitted = postEventBroadcastSeed(nav005, maneuver, requested, {
        orbitStepBoundM: null,
        clockStepBoundS: null,
        maxExtrapolationS: null,
      });
      assert.ok(omitted.equals(seed));
      assertSeedMatches(
        seed,
        ref.postEventSeedsOracle[i],
        probeAfterS,
        probeBeforeS,
        `oracle[${i}]`,
      );

      // Direct comparison against RTKLIB ephpos oracle bits.
      const actual = [
        seed.positionEcefM[0],
        seed.positionEcefM[1],
        seed.positionEcefM[2],
        seed.velocityEcefMS[0],
        seed.velocityEcefMS[1],
        seed.velocityEcefMS[2],
        seed.clockS,
        seed.clockDriftSS,
      ].map((v) => f64Bits(v));
      const expected = c.slice(3, 11).map((h) => BigInt("0x" + h));
      assert.deepEqual(actual, expected, `rtklib oracle bits case ${i}`);
    }

    // Seed from the wider SP3 gap event uses the earlier broadcast post-event epoch and matches.
    using fromSp3 = postEventBroadcastSeed(nav005, sp3Gap);
    using fromBrdc = postEventBroadcastSeed(nav005, maneuver);
    assertSeedMatches(
      fromSp3,
      ref.postEventSeedFromSp3Event,
      probeAfterS,
      probeBeforeS,
      "fromSp3Event",
    );
    assert.equal(fromSp3.equals(fromBrdc), true);
  } finally {
    for (const e of brdcEvents) e.free();
    for (const e of orbitEvents) e.free();
  }
});

test("open-ended events stay distinguishable from ended events and every SatelliteEventError reports typed details", () => {
  using day4 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  const navBytes = fixture("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx");
  const navText = decoder.decode(navBytes);
  using nav005 = loadRinexNav(navBytes);

  // Truncate G03 records after 11:00 so G03's outage has no end in the truncated product.
  const lines = navText.split(/\r?\n/);
  const headerEnd = lines.findIndex((line) => line.includes("END OF HEADER"));
  const truncatedLines = lines.slice(0, headerEnd + 1);
  for (let i = headerEnd + 1; i < lines.length;) {
    const line = lines[i];
    if (!line || line.trim() === "") {
      i++;
      continue;
    }
    const block = lines.slice(i, i + 8);
    i += 8;
    const isPostOutageG03 =
      block[0].startsWith("G03 2024 01 06") ||
      (block[0].startsWith("G03 2024 01 05") && Number(block[0].slice(15, 17)) >= 13);
    if (!isPostOutageG03) {
      truncatedLines.push(...block);
    }
  }
  using truncatedNav = loadRinexNav(encoder.encode(truncatedLines.join("\n") + "\n"));
  using truncReport = broadcastEvents(truncatedNav);
  using truncG03 = truncReport.timeline("G03");
  const truncEvents = truncG03.events;
  try {
    assert.equal(truncEvents.length, 1);
    assert.equal(truncEvents[0].kind, SatelliteEventKind.Outage);
    assert.equal(truncEvents[0].endJ2000S, undefined);
    assert.equal(truncEvents[0].size, null);
    assert.equal(truncG03.cleanHistoryAfterS(0), undefined);
    assert.equal(truncG03.eventFreeArcs(FitTarget.Orbit).length, 1);

    // Against truncatedNav, G03 has an overlapping open-ended broadcast outage -> NO_POST_EVENT_EPHEMERIS.
    assert.throws(
      () => postEventBroadcastSeed(truncatedNav, truncEvents[0]),
      (err) =>
        err.name === "SatelliteEventError" &&
        err.detail.kind === "NO_POST_EVENT_EPHEMERIS" &&
        err.detail.satellite === "G03",
    );
  } finally {
    for (const e of truncEvents) e.free();
  }

  // Construct a nav where G04 ends in an unhealthy outage, then query seed against clean nav005 -> EVENT_NOT_ENDED.
  const g04OutageLines = lines.slice(0, headerEnd + 1);
  let markedG04 = false;
  for (let i = headerEnd + 1; i < lines.length;) {
    const line = lines[i];
    if (!line || line.trim() === "") {
      i++;
      continue;
    }
    const block = lines.slice(i, i + 8);
    i += 8;
    if (block[0].startsWith("G04 2024 01 06 00")) {
      // Broadcast orbit 6 (line index 6 in 8-line block): columns 23..42 carry SV health.
      block[6] = block[6].slice(0, 23) + " 6.300000000000E+01" + block[6].slice(42);
      markedG04 = true;
    }
    g04OutageLines.push(...block);
  }
  assert.equal(markedG04, true);
  using g04OutageNav = loadRinexNav(encoder.encode(g04OutageLines.join("\n") + "\n"));
  using g04OutageReport = broadcastEvents(g04OutageNav, { satellites: ["G04"] });
  using g04OutageTl = g04OutageReport.timeline("G04");
  const g04OutageEvents = g04OutageTl.events;
  try {
    assert.equal(g04OutageEvents.length, 1);
    assert.equal(g04OutageEvents[0].endJ2000S, undefined);
    assert.throws(
      () => postEventBroadcastSeed(nav005, g04OutageEvents[0]),
      (err) =>
        err.name === "SatelliteEventError" &&
        err.detail.kind === "EVENT_NOT_ENDED" &&
        err.detail.satellite === "G04",
    );
  } finally {
    for (const e of g04OutageEvents) e.free();
  }

  // NO_PRODUCTS
  assert.throws(
    () => sp3OrbitEvents([]),
    (err) => err.name === "SatelliteEventError" && err.detail.kind === "NO_PRODUCTS",
  );
  assert.throws(
    () => sp3ClockEvents([]),
    (err) => err.name === "SatelliteEventError" && err.detail.kind === "NO_PRODUCTS",
  );

  // EMPTY_SERIES
  assert.throws(
    () => clockSeriesJumps("G03", []),
    (err) => err.name === "SatelliteEventError" && err.detail.kind === "EMPTY_SERIES",
  );

  // MIXED_TIME_SCALES (UTC-labelled SP3 vs GPST SP3)
  const day4Text = decoder.decode(
    fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"),
  );
  const utcDay4Text = day4Text.replace("GPS", "UTC");
  using utcDay4 = loadSp3(encoder.encode(utcDay4Text));
  assert.throws(
    () => sp3OrbitEvents([day4, utcDay4]),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "MIXED_TIME_SCALES" &&
      err.detail.first === "GPST" &&
      err.detail.other === "UTC",
  );
  using gpstRep = sp3OrbitEvents([day4], { gapFit: null });
  using utcRep = sp3OrbitEvents([utcDay4], { gapFit: null });
  assert.throws(
    () => gpstRep.combine(utcRep),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "MIXED_TIME_SCALES" &&
      err.detail.first === "GPST" &&
      err.detail.other === "UTC",
  );

  // INVALID_OPTION
  assert.throws(
    () => sp3OrbitEvents([day4], { productDisagreementBoundM: 0 }),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "INVALID_OPTION" &&
      err.detail.field === "product_disagreement_bound_m",
  );
  assert.throws(
    () => sp3OrbitEvents([day4], { gapFit: { minSideSamples: 1 } }),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "INVALID_OPTION" &&
      err.detail.field === "gap_fit.min_side_samples",
  );
  assert.throws(
    () => broadcastEvents(nav005, { orbitStepBoundM: -5 }),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "INVALID_OPTION" &&
      err.detail.field === "orbit_step_bound_m",
  );

  // CONTINUITY (negative and NaN hold-out tolerance)
  assert.throws(
    () => sp3OrbitEvents([day4], { holdOutToleranceM: -1.0 }),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "CONTINUITY" &&
      err.detail.reason === "negative",
  );
  assert.throws(
    () => sp3OrbitEvents([day4], { holdOutToleranceM: Number.NaN }),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "CONTINUITY" &&
      err.detail.reason === "notFinite" &&
      Number.isNaN(err.detail.value),
  );

  // INVALID_SAMPLE (non-finite and duplicate epoch)
  assert.throws(
    () => clockSeriesJumps("G03", [{ epochJ2000S: Number.NaN, clockS: 0 }]),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "INVALID_SAMPLE" &&
      err.detail.index === 0,
  );
  assert.throws(
    () =>
      clockSeriesJumps("G03", [
        { epochJ2000S: 100.0, clockS: 0.0 },
        { epochJ2000S: 100.0, clockS: 1.0 },
      ]),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "INVALID_SAMPLE" &&
      err.detail.index === 1,
  );

  // SEED_EPOCH_OUTSIDE_EPHEMERIS (beyond GPS 7201 s age limit and NaN epoch)
  using brdcRep = broadcastEvents(nav005);
  using g03Tl = brdcRep.timeline("G03");
  const g03Events = g03Tl.events;
  try {
    const toeS = jan2024(5, 13, 59, 44.0);
    assert.throws(
      () => postEventBroadcastSeed(nav005, g03Events[0], toeS + 7202.0),
      (err) =>
        err.name === "SatelliteEventError" &&
        err.detail.kind === "SEED_EPOCH_OUTSIDE_EPHEMERIS" &&
        err.detail.distanceS === 7202.0 &&
        err.detail.limitS === 7201.0,
    );
    assert.throws(
      () => postEventBroadcastSeed(nav005, g03Events[0], Number.NaN),
      (err) =>
        err.name === "SatelliteEventError" &&
        err.detail.kind === "SEED_EPOCH_OUTSIDE_EPHEMERIS" &&
        Number.isNaN(err.detail.epochJ2000S),
    );
  } finally {
    for (const e of g03Events) e.free();
  }

  // UNSUPPORTED_SYSTEM (GLONASS event from clockSeriesJumps)
  const gloSamples = [];
  for (let i = 0; i < 30; i++) {
    gloSamples.push({ epochJ2000S: 757_680_000.0 + 30.0 * i, clockS: i > 15 ? 1e-6 : 0.0 });
  }
  using gloTl = clockSeriesJumps("R01", gloSamples);
  const gloEvents = gloTl.events;
  try {
    assert.equal(gloEvents.length, 1);
    assert.throws(
      () => postEventBroadcastSeed(nav005, gloEvents[0]),
      (err) =>
        err.name === "SatelliteEventError" &&
        err.detail.kind === "UNSUPPORTED_SYSTEM" &&
        err.detail.system === "GLONASS",
    );
  } finally {
    for (const e of gloEvents) e.free();
  }

  // NUMERIC_OVERFLOW on extreme finite clock step
  const overflowSamples = [];
  for (let i = 0; i < 20; i++) {
    overflowSamples.push({
      epochJ2000S: i * 1.0,
      clockS: i < 10 ? -1e308 : 1e308,
    });
  }
  assert.throws(
    () => clockSeriesJumps("G03", overflowSamples),
    (err) =>
      err.name === "SatelliteEventError" &&
      err.detail.kind === "NUMERIC_OVERFLOW" &&
      err.detail.satellite === "G03",
  );

  // Unknown option property rejected with TypeError.
  assert.throws(() => sp3OrbitEvents([day4], { unknownField: 1 }), TypeError);
  assert.throws(() => broadcastEvents(nav005, { unknownField: 1 }), TypeError);
});

test("option overrides and SP3 flag detectors cover every option field and untested reason", () => {
  const day4Text = decoder.decode(
    fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"),
  );
  using day4 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));
  using nav005 = loadRinexNav(fixture("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"));

  // GapFitOptions: short maxGapS reports GapTooLong; high boundM accepts G03 across the gap.
  using shortMaxGap = sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    productDisagreementBoundM: null,
    holdOutToleranceM: null,
    gapFit: {
      sideS: 21_600.0,
      minSideSamples: 9,
      maxGapS: 3_600.0,
      boundM: 500.0,
      fit: { estimator: "auto" },
      validity: "permissive",
    },
  });
  using g03ShortGap = shortMaxGap.timeline("G03");
  assert.equal(g03ShortGap.events.length, 0);
  assert.ok(g03ShortGap.untested.some((u) => u.reason === UntestedReason.GapTooLong));

  // The hold-out check alone, with each of its tolerances.
  const holdOut = (options) => {
    using report = sp3OrbitEvents([day4, day5, day6], {
      satellites: ["G03"],
      productDisagreementBoundM: null,
      gapFit: null,
      ...options,
    });
    using timeline = report.timeline("G03");
    const events = timeline.events;
    const evidence = events.flatMap((event) => event.evidence);
    for (const event of events) event.free();
    return { evidence, reasons: timeline.untested.map((u) => u.reason) };
  };
  // The maneuver lies in a gap, so this check alone needs a tolerance of zero.
  assert.deepEqual(holdOut({}), holdOut({ orbitResidualTolerance: { baseM: 0.2 } }));
  assert.deepEqual(holdOut({}).evidence, []);
  assert.deepEqual(holdOut({ holdOutToleranceM: 1 }).evidence, []);
  assert.equal(holdOut({ holdOutToleranceM: 0 }).evidence[0].toleranceM, 0);
  const follows = holdOut({ orbitResidualTolerance: { baseM: 0, boundFactor: 0 } });
  assert.equal(follows.evidence[0].toleranceM, 0);
  assert.deepEqual(holdOut({ holdOutToleranceM: null }).evidence, []);
  assert.deepEqual(holdOut({ orbitResidualTolerance: null }).evidence, []);
  const withoutLimits = holdOut({ orbitResidualTolerance: { builtInLimits: false } });
  assert.deepEqual(withoutLimits.evidence, []);
  assert.ok(withoutLimits.reasons.includes(UntestedReason.NoOrbitLimits));
  assert.throws(
    () => holdOut({ holdOutToleranceM: 1, orbitResidualTolerance: {} }),
    /holdOutToleranceM and orbitResidualTolerance cannot both have a value/,
  );

  using highBound = sp3OrbitEvents([day4, day5, day6], {
    satellites: ["G03"],
    holdOutToleranceM: null,
    gapFit: { boundM: 10_000.0, validity: "permissive" },
  });
  using g03HighBound = highBound.timeline("G03");
  assert.equal(g03HighBound.events.length, 0);

  // SP3 maneuver flag 'M' (col 79, 0-based index 78) and clock-event flag 'E' (col 75, index 74).
  let seenG04 = 0;
  const flaggedText = day4Text
    .split(/\r?\n/)
    .map((line) => {
      if (line.startsWith("PG04")) {
        seenG04++;
        if (seenG04 === 20) {
          const padded = line.padEnd(80, " ");
          return padded.slice(0, 74) + "E" + padded.slice(75, 78) + "M" + padded.slice(79);
        }
      }
      return line;
    })
    .join("\n");
  using flaggedDay4 = loadSp3(encoder.encode(flaggedText));
  using flaggedOrbit = sp3OrbitEvents([flaggedDay4], {
    satellites: ["G04"],
    holdOutToleranceM: null,
    gapFit: null,
  });
  using flaggedOrbitTl = flaggedOrbit.timeline("G04");
  const flaggedOrbitEvents = flaggedOrbitTl.events;
  try {
    assert.equal(flaggedOrbitEvents.length, 1);
    assert.equal(flaggedOrbitEvents[0].kind, SatelliteEventKind.Maneuver);
    assert.deepEqual(flaggedOrbitEvents[0].evidence, [{ kind: "sp3ManeuverFlag", records: 1 }]);
    assert.equal(flaggedOrbitEvents[0].size, null);
  } finally {
    for (const e of flaggedOrbitEvents) e.free();
  }

  using flaggedClock = sp3ClockEvents([flaggedDay4], {
    satellites: ["G04"],
    minStepS: 1.0,
  });
  using flaggedClockTl = flaggedClock.timeline("G04");
  const flaggedClockEvents = flaggedClockTl.events;
  try {
    assert.equal(flaggedClockEvents.length, 1);
    assert.equal(flaggedClockEvents[0].kind, SatelliteEventKind.ClockJump);
    assert.deepEqual(flaggedClockEvents[0].evidence, [{ kind: "sp3ClockEventFlag", records: 1 }]);
  } finally {
    for (const e of flaggedClockEvents) e.free();
  }

  // ClockJumpOptions: minStepS suppresses small step, gapFactor marks ClockGap, short series marks TooFewSamples.
  const samples = [];
  for (let i = 0; i < 30; i++) {
    const gap = i >= 15 ? 300.0 : 0.0;
    samples.push({ epochJ2000S: 7.5e8 + 30.0 * i + gap, clockS: i > 20 ? 5e-9 : 0.0 });
  }
  using suppressed = clockSeriesJumps("G03", samples, {
    thresholdSigmas: 5.0,
    minStepS: 1e-6,
    minDifferences: 10,
    gapFactor: 1.5,
  });
  assert.equal(suppressed.events.length, 0);
  assert.ok(suppressed.untested.some((u) => u.reason === UntestedReason.ClockGap));

  using tooShort = clockSeriesJumps("G03", samples.slice(0, 5), { minDifferences: 10 });
  assert.equal(tooShort.events.length, 0);
  assert.ok(tooShort.untested.some((u) => u.reason === UntestedReason.TooFewSamples));

  // BroadcastEventOptions: raising orbitStepBoundM above G03's 985 m step leaves an Outage.
  using highOrbitBound = broadcastEvents(nav005, {
    satellites: ["G03"],
    orbitStepBoundM: 2_000.0,
    clockStepBoundS: 1e-6,
    maxExtrapolationS: 3_600.0,
  });
  using g03Outage = highOrbitBound.timeline("G03");
  const g03OutageEvents = g03Outage.events;
  try {
    assert.equal(g03OutageEvents.length, 1);
    assert.equal(g03OutageEvents[0].kind, SatelliteEventKind.Outage);
    assert.equal(g03OutageEvents[0].size, null);
  } finally {
    for (const e of g03OutageEvents) e.free();
  }
});

test("null event options use the same limits as omitted fields", () => {
  const clocks = { thresholdSigmas: null, minStepS: null, minDifferences: null, gapFactor: null };
  const samples = Array.from({ length: 30 }, (_, i) => ({
    epochJ2000S: i * 30,
    clockS: i > 20 ? 5e-9 : 0,
  }));
  using series = clockSeriesJumps("G01", samples, clocks);
  using defaultSeries = clockSeriesJumps("G01", samples);
  assert.ok(series.equals(defaultSeries));
  using day4 = loadSp3(fixture("sp3/IGS0OPSFIN_20240040000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day5 = loadSp3(fixture("sp3/IGS0OPSFIN_20240050000_01D_15M_ORB_G03_G04_G05.SP3"));
  using day6 = loadSp3(fixture("sp3/IGS0OPSFIN_20240060000_01D_15M_ORB_G03_G04_G05.SP3"));
  const products = [day4, day5, day6];
  using clock = sp3ClockEvents(products, clocks);
  using defaultClock = sp3ClockEvents(products);
  assert.ok(clock.equals(defaultClock));
  using orbit = sp3OrbitEvents(products);
  using nullFields = sp3OrbitEvents(products, {
    gapFit: { sideS: null, minSideSamples: null, maxGapS: null, boundM: null, validity: null },
  });
  assert.ok(nullFields.equals(orbit));
  // null itself leaves the fit out, so the events across the gap are missing.
  using noGapFit = sp3OrbitEvents(products, { gapFit: null });
  assert.ok(!noGapFit.equals(orbit));
  for (const value of [false, true]) {
    assert.throws(() => sp3OrbitEvents(products, { gapFit: value }), TypeError);
    assert.throws(() => sp3OrbitEvents(products, { productDisagreementBoundM: value }), TypeError);
  }
  using nav = loadRinexNav(fixture("nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx"));
  using broadcast = broadcastEvents(nav, {
    orbitStepBoundM: null,
    clockStepBoundS: null,
    maxExtrapolationS: null,
  });
  using defaultBroadcast = broadcastEvents(nav);
  assert.ok(broadcast.equals(defaultBroadcast));
});
