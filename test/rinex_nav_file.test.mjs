// A navigation file as one object, and the selection of records in a store.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

const V4 = fixture("nav/KMS300DNK_R_20221591000_01H_MN.rnx");
const V3 = fixture("nav/BRDC00GOP_R_20210010000_01D_MN.rnx");
const linesOf = (bytes) => new TextDecoder().decode(bytes).trimEnd().split(/\r?\n/);
const bytesOf = (text) => new TextEncoder().encode(text);
const written = (file) => s.parseRinexNavFile(bytesOf(file.toRinexString()));
const EPOCH = { year: 2022, month: 6, day: 8, hour: 10, minute: 0, second: 0 };

/** The GPS LNAV record of a store that states an issue, and the GPS seconds of its reference. */
function gpsRecord(store) {
  const record = store.records.find(({ message }) => message === s.NavMessage.GpsLnav);
  const { week, towS } = record.toe;
  return { record, time: week * 604800 + towS - 630763200 };
}

test("every line is in the header or in an entry", () => {
  using file = s.parseRinexNavFile(V4);
  const lines = linesOf(V4);
  const { header, entries } = file;
  assert.deepEqual([...header.text, ...entries.flatMap(({ text }) => text)], lines);
  assert.deepEqual(
    entries.map(({ line }) => line),
    lines.flatMap((line, index) => (line.startsWith("> ") ? [index + 1] : [])),
  );
  assert.equal(file.entryCount, entries.length);
});

test("the entries say what each block is", () => {
  using file = s.parseRinexNavFile(V4);
  const count = (wanted) => file.entries.filter(({ content }) => content === wanted).length;
  assert.equal(count("record"), file.records.length);
  assert.equal(count("glonass"), file.glonassRecords.length);
  assert.equal(file.glonassRecords.length, 24);
  assert.equal(count("sbas"), file.sbasRecords.length);
  assert.equal(count("ionosphere"), file.ionosphereFrames.length);
  assert.equal(count("systemTimeOffset"), file.systemTimeOffsets.length);
  const offset = file.entries.find(({ kind }) => kind === "systemTimeOffset");
  assert.equal(offset.undecodedReason, null);
  assert.equal(offset.text[0].split(/\s+/)[3], offset.messageToken);
});

test("the header gives each record", () => {
  using file = s.parseRinexNavFile(V3);
  const { header } = file;
  assert.deepEqual(header.version, { major: 3, minor: 4 });
  assert.deepEqual([header.fileType, header.satelliteSystem], ["N", "M"]);
  assert.deepEqual(header.text, linesOf(V3).slice(0, header.text.length));
  const labels = header.text.map((line) => line.slice(60).trim());
  const lines = (label) => labels.filter((found) => found === label).length;
  assert.equal(header.ionoRows.length, lines("IONOSPHERIC CORR"));
  assert.equal(header.timeSystemCorrections.length, lines("TIME SYSTEM CORR"));
  using store = s.parseRinexNav(V3);
  const row = header.ionoRows.find(({ label }) => label === "GPSA");
  assert.deepEqual(row.values, [...store.ionoCorrections.gps.alpha]);
  assert.deepEqual(store.header, header);
  using empty = s.BroadcastEphemeris.empty();
  assert.equal(empty.header, null);
});

test("a header value is replaced and the entries stay", () => {
  using file = s.parseRinexNavFile(V4);
  const { header, entries } = file;
  file.setHeader({ comments: ["one", "two"] });
  assert.deepEqual(file.header.text, []);
  using back = written(file);
  assert.deepEqual(back.header.comments, ["one", "two"]);
  assert.deepEqual(back.header.leapSeconds, header.leapSeconds);
  assert.deepEqual(back.header.program, header.program);
  assert.deepEqual(
    back.entries.map(({ text }) => text),
    entries.map(({ text }) => text),
  );
  file.setHeader({ leapSeconds: null, program: null });
  assert.deepEqual([file.header.leapSeconds, file.header.program], [null, null]);
  // The header of another file is taken whole.
  file.setHeader(header);
  assert.deepEqual(file.header, { ...header, text: [] });
});

test("a built header reads back", () => {
  const values = {
    version: { major: 3, minor: 4 },
    fileType: "N",
    satelliteSystem: "G",
    program: { program: "maker", runBy: "agency", date: "20220608 100000 UTC" },
    comments: ["a comment"],
    ionoRows: [
      { label: "GPSA", values: [1e-8, 2e-8, -6e-8, 0], timeMark: null, satellite: null },
      { label: "GPSB", values: [9e4, 0, -2e5, 0], timeMark: null, satellite: null },
      { label: "GAL", values: [28.25, 0.0078, 0.01, null], timeMark: null, satellite: null },
    ],
    timeSystemCorrections: [
      {
        ...{ code: "GPUT", a0S: 9.3e-10, a1SS: 0, referenceTimeS: 61440, referenceWeek: 2138 },
        ...{ source: null, utcId: null },
      },
    ],
    leapSeconds: { current: 18, deltaFuture: 18, week: 1929, day: 7, timeSystem: null },
    otherRecords: [`${"doi:10.0/0".padEnd(60)}DOI`],
  };
  using file = new s.RinexNavFile(values);
  assert.deepEqual(file.header, { ...values, text: [] });
  using back = written(file);
  assert.deepEqual({ ...back.header, text: [] }, { ...values, text: [] });
  using store = s.parseRinexNav(bytesOf(file.toRinexString()));
  assert.equal(store.ionoCorrections.gps.alpha[0], 1e-8);
});

test("a header value that cannot be written is refused and changes nothing", () => {
  using file = new s.RinexNavFile({ version: { major: 3, minor: 4 } });
  const before = file.header;
  for (const values of [
    { comments: ["x".repeat(61)] },
    { comments: ["two\nlines"] },
    { program: { program: "x".repeat(21), runBy: "", date: "" } },
    { ionoRows: [{ label: "GPSAX", values: [1, 2, 3, 4] }] },
    { otherRecords: ["two\nlines"] },
    { otherRecords: [`${"text".padEnd(60)}COMMENT`] },
    { otherRecords: [`${"".padEnd(60)}END OF HEADER`] },
    { leapSeconds: { current: 12345678 } },
    { timeSystemCorrections: [{ code: "LONGER", a0S: 0 }] },
  ]) {
    assert.throws(() => file.setHeader(values), Error, JSON.stringify(values));
    assert.deepEqual(file.header, before);
  }
  assert.throws(
    () => file.setHeader({ comments: ["x".repeat(61)] }),
    /cannot be written: header comments/,
  );
  assert.throws(() => file.setHeader({ colour: "red" }), /colour/);
  assert.throws(() => new s.RinexNavFile({}), /version/);
});

test("entries are kept by a function", () => {
  using file = s.parseRinexNavFile(V4);
  const galileo = file.entries.filter(({ system }) => system === "E");
  assert.throws(
    () =>
      file.retainEntries(() => {
        throw new RangeError("stop");
      }),
    (error) => error instanceof RangeError && error.message === "stop",
  );
  assert.throws(() => file.retainEntries(() => undefined), /true or false/);
  assert.notEqual(file.entryCount, galileo.length);
  file.retainEntries(({ system }) => system === "E");
  using back = written(file);
  assert.deepEqual(
    back.entries.map(({ text }) => text),
    galileo.map(({ text }) => text),
  );
});

test("a block that does not read is kept as text", () => {
  const text = new TextDecoder().decode(V4);
  const at = text.indexOf("2022", text.indexOf("\n> EPH"));
  const broken = `${text.slice(0, at)}20x2${text.slice(at + 4)}`;
  using file = s.parseRinexNavFile(bytesOf(broken));
  const block = file.entries.find(({ content }) => content === "text");
  assert.deepEqual([block.kind, block.undecodedReason], ["ephemeris", "malformed"]);
  assert.ok(block.message.length > 0);
  assert.equal(file.toRinexString(), broken);
});

test("records and frames are added and read back", () => {
  using source = s.parseRinexNavFile(V4);
  using file = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  file.pushRecord(source.records[0]);
  file.pushGlonassRecord(source.glonassRecords[0]);
  file.pushSbasRecord(source.sbasRecords[0]);
  const bdgim = {
    satellite: "C20",
    messageToken: "CNVX",
    transmissionEpoch: EPOCH,
    values: [0, 1, 2, 3, 4, 5, 6, 7, 8],
  };
  file.pushIonosphereFrame(bdgim);
  for (const frame of source.ionosphereFrames) file.pushIonosphereFrame(frame);
  const offset = {
    ...{ satellite: "G02", system: "G", messageToken: "LNAV" },
    ...{ referenceEpoch: EPOCH, offsetCode: "GPUT" },
    ...{ utcId: "UTC(USNO)", transmissionTimeSow: 295200, a0S: 1e-9, a1SS: 2e-15 },
  };
  file.pushSystemTimeOffset(offset);
  const earth = {
    ...{ satellite: null, system: "J", messageToken: "CNVX", referenceEpoch: EPOCH },
    ...{ xp: [0.5, 0.25, null], yp: [0.125, 0, null], dut1: [-0.0625, 0, null] },
    transmissionTimeSow: 295200,
  };
  file.pushEarthOrientation(earth);
  assert.deepEqual(
    file.entries.map(({ line }) => line),
    file.entries.map(() => 0),
  );

  using back = written(file);
  assert.equal(back.records[0].equals(source.records[0]), true);
  assert.deepEqual(back.glonassRecords[0].positionM, source.glonassRecords[0].positionM);
  assert.deepEqual(back.sbasRecords[0].positionM, source.sbasRecords[0].positionM);
  const [first, ...others] = back.ionosphereFrames;
  assert.equal(first.model, "bdgim");
  assert.deepEqual(first.beidouBdgim, bdgim.values);
  // The ninth value 0 of the version 4.00 says nothing for GPS and BeiDou, and 4.02 has none.
  const later = (frame) =>
    frame.regionCode === null
      ? frame
      : { ...frame, regionCode: null, values: frame.values.slice(0, 8) };
  assert.deepEqual(others, source.ionosphereFrames.map(later));
  using same = new s.RinexNavFile({ version: { major: 4, minor: 0 } });
  for (const frame of source.ionosphereFrames) same.pushIonosphereFrame(frame);
  using again = written(same);
  assert.deepEqual(again.ionosphereFrames, source.ionosphereFrames);
  assert.deepEqual(back.systemTimeOffsets[0], {
    ...offset,
    ...{ sbasId: null, a2SS2: null, knownTransmissionTimeSow: 295200 },
  });
  assert.deepEqual(back.earthOrientations[0], { ...earth, knownTransmissionTimeSow: 295200 });
  assert.equal(back.entries.find(({ kind }) => kind === "earthOrientation").satellite, null);
});

test("a record is refused where a field has no place", () => {
  using source = s.parseRinexNavFile(V4);
  const record = source.glonassRecords.find(({ statusFlags }) => statusFlags !== undefined);
  const names = {
    status_flags: "statusFlags",
    l1_l2_group_delay_field_s: "l1L2GroupDelayFieldS",
    urai: "urai",
    health_flags: "healthFlags",
  };
  const stated = Object.keys(names).filter((name) => record[names[name]] !== undefined);
  assert.equal(stated.length, 4);
  for (const minor of [2, 4]) {
    using file = new s.RinexNavFile({ version: { major: 3, minor } });
    for (const name of stated) {
      using one = record.without(stated.filter((other) => other !== name));
      assert.throws(() => file.pushGlonassRecord(one), new RegExp(`cannot be written: .*${name}`));
    }
    assert.throws(() => file.pushGlonassRecord(record), /status_flags/);
    assert.equal(file.entryCount, 0);
    using cleared = record.without(stated);
    file.pushGlonassRecord(cleared);
    using back = written(file);
    assert.equal(back.glonassRecords[0].statusFlags, undefined);
    assert.deepEqual(back.glonassRecords[0].positionM, record.positionM);
  }
  using later = new s.RinexNavFile({ version: { major: 3, minor: 5 } });
  later.pushGlonassRecord(record);
  using back = written(later);
  for (const name of stated) {
    assert.equal(back.glonassRecords[0][names[name]], record[names[name]]);
  }
  // A version that is changed afterwards is checked where the file is written.
  later.setHeader({ version: { major: 3, minor: 4 } });
  assert.throws(() => later.toRinexString(), /status_flags/);
  using modern = new s.RinexNavFile({ version: { major: 3, minor: 5 } });
  const cnav = source.records.find(({ cnav }) => cnav !== undefined);
  if (cnav !== undefined) assert.throws(() => modern.pushRecord(cnav), /RINEX 4/);
});

test("fields of a record can be left out", () => {
  using source = s.parseRinexNavFile(V4);
  const { GpsTgd } = s.BroadcastDelayTerm;
  const record = source.records.find(({ message }) => message === s.NavMessage.GpsLnav);
  using fewer = record.without(["sv_accuracy_m", "group_delays.gps_tgd_s"]);
  assert.notEqual(record.svAccuracyM, undefined);
  assert.notEqual(record.groupDelays.get(GpsTgd), undefined);
  assert.equal(fewer.svAccuracyM, undefined);
  assert.equal(fewer.groupDelays.get(GpsTgd), undefined);
  assert.equal(fewer.elements.sqrtA, record.elements.sqrtA);
  using sent = record.without(["stated.transmission_time_sow"]);
  assert.equal(sent.statedTransmissionTimeSow, undefined);
  using other = record.without(["issue_of_data", "cnav"]);
  assert.equal(other.issueOfData, undefined);
  assert.equal(other.cnav, undefined);
  assert.throws(() => record.without(["cnav.flags"]), /no field "cnav.flags"/);
  const [sbas] = source.sbasRecords;
  using less = sbas.without(["ura_m", "iodn"]);
  assert.deepEqual([less.uraM, less.iodn], [undefined, undefined]);
  const [glonass] = source.glonassRecords;
  for (const item of [record, sbas, glonass]) {
    assert.throws(() => item.without(["colour"]), /no field "colour"/);
    assert.throws(() => item.without([]), RangeError);
  }
});

/** A line of numbers in columns of 19 digits after `lead`. */
const line = (lead, ...values) =>
  lead +
  values.map((value) => (value === null ? "" : value.toExponential(12)).padStart(19)).join("");

/** A file of the version with a CNAV record that states flags. */
function withFlags(version) {
  const pad = "    ";
  const lines = [
    `     ${version}           N: GNSS NAV DATA    G: GPS              RINEX VERSION / TYPE`,
    "".padEnd(60) + "END OF HEADER",
    "> EPH G03 CNAV",
    line("G03 2020 06 25 04 00 00", -1e-5, 1e-12, 0),
    line(pad, 0.125, 20, 4e-9, 0.5),
    line(pad, 1e-6, 0.01, 2e-6, 5153.7),
    line(pad, 360000, 1e-8, 1, 2e-8),
    line(pad, 0.96, 200, -1, -8e-9),
    line(pad, 5e-11, 1e-18, 0, 2),
    line(pad, 1, 0, 5e-9, 4),
    line(pad, 1e-9, 2e-9, 3e-9, 4e-9),
    line(pad, 356106, 2111, 5, null),
  ];
  return `${lines.join("\n")}\n`;
}

test("the flags of CNAV can be left out for a version without a place for them", () => {
  using source = s.parseRinexNavFile(bytesOf(withFlags("4.02")));
  const [record] = source.records;
  assert.equal(record.cnav.flags, 5);
  using file = new s.RinexNavFile({ version: { major: 4, minor: 1 } });
  assert.throws(() => file.pushRecord(record), /cnav\.flags/);
  using without = record.without(["cnav.flags"]);
  assert.equal(without.cnav.flags, undefined);
  assert.equal(without.cnav.adotMS, 0.125);
  file.pushRecord(without);
  using back = written(file);
  assert.equal(back.records[0].cnav.transmissionTimeSow, 356106);
  using plain = record.without(["cnav"]);
  assert.equal(plain.cnav, undefined);

  // A file that states them against its version says so and is written as it is.
  const text = withFlags("4.01");
  using earlier = s.parseRinexNavFile(bytesOf(text));
  assert.equal(earlier.entries[0].departures.length, 1);
  assert.equal(earlier.toRinexString().trimEnd(), text.trimEnd());
});

test("frames of a later message are for the version that has them", () => {
  const offset = {
    ...{ system: "I", messageToken: "L1NV", referenceEpoch: EPOCH, offsetCode: "IRGP" },
    ...{ transmissionTimeSow: 295200, a0S: 1e-9 },
  };
  using earlier = new s.RinexNavFile({ version: { major: 4, minor: 0 } });
  assert.throws(() => earlier.pushSystemTimeOffset(offset), /L1NV needs RINEX 4\.02/);
  assert.equal(earlier.entryCount, 0);
  using later = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  later.pushSystemTimeOffset(offset);
  const text = later.toRinexString();
  using back = s.parseRinexNavFile(bytesOf(text));
  assert.equal(back.systemTimeOffsets[0].a0S, 1e-9);
  assert.deepEqual(back.entries[0].departures, []);
  // A file of the earlier version that has such a frame is written as it was read.
  const stated = text.replace("4.02", "4.00");
  assert.notEqual(stated, text);
  using read = s.parseRinexNavFile(bytesOf(stated));
  assert.equal(read.entries[0].departures.length, 1);
  assert.equal(read.toRinexString(), stated);
});

test("the message frame time of GLONASS is in the unit of the version", () => {
  using source = s.parseRinexNavFile(V4);
  const names = ["status_flags", "l1_l2_group_delay_field_s", "urai", "health_flags"];
  const [found] = source.glonassRecords;
  using record = found.without(names);
  // 8 June 2022 is a Wednesday, the fourth day of the week.
  const day = record.messageFrameTimeS - 3 * 86400;
  assert.ok(day > 0 && day < 86400);
  using earlier = new s.RinexNavFile({
    version: { major: 2, minor: 11 },
    fileType: "G",
  });
  earlier.pushGlonassRecord(record);
  using back = written(earlier);
  assert.equal(back.glonassRecords[0].messageFrameTimeS, day);
  using later = new s.RinexNavFile({ version: { major: 3, minor: 4 } });
  later.pushGlonassRecord(back.glonassRecords[0]);
  using again = written(later);
  assert.equal(again.glonassRecords[0].messageFrameTimeS, record.messageFrameTimeS);
});

test("the area of an ionosphere frame is that of the version", () => {
  const eight = Array(8).fill(1e-9);
  const frame = { messageToken: "LNAV", transmissionEpoch: EPOCH, values: eight };
  const codeOf = (file) => file.ionosphereFrames[0].regionCode;
  // From 4.02 on an LNAV frame of QZSS has no place for an area.
  using later = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  assert.throws(
    () => later.pushIonosphereFrame({ ...frame, system: "J", regionCode: 0 }),
    /region_code/,
  );
  later.pushIonosphereFrame({ ...frame, system: "J" });
  using back = written(later);
  assert.equal(codeOf(back), null);
  using japan = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  japan.pushIonosphereFrame({ ...frame, system: "J", messageToken: "CNVX", regionCode: 1 });
  using stated = written(japan);
  assert.equal(codeOf(stated), 1);
  // Up to 4.01 the ninth value has it, for QZSS only.
  using earlier = new s.RinexNavFile({ version: { major: 4, minor: 1 } });
  earlier.pushIonosphereFrame({ ...frame, system: "J", regionCode: 1 });
  using read = written(earlier);
  assert.equal(codeOf(read), 1);
  for (const file of [earlier, later]) {
    assert.throws(
      () => file.pushIonosphereFrame({ ...frame, system: "G", values: [...eight, 1] }),
      /region_code/,
    );
    assert.throws(
      () =>
        file.pushIonosphereFrame({ ...frame, system: "J", values: [...eight, 1], regionCode: 0 }),
      Error,
    );
  }
  const galileo = { system: "E", messageToken: "IFNV", transmissionEpoch: EPOCH };
  assert.throws(
    () => earlier.pushIonosphereFrame({ ...galileo, values: [1, 2, 3], regionCode: 0 }),
    /regionCode is for the Klobuchar frames/,
  );
});

test("a frame of a system without a satellite", () => {
  using file = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  const offset = {
    ...{ messageToken: "FDMA", referenceEpoch: EPOCH, offsetCode: "GLUT" },
    ...{ transmissionTimeSow: 0, a0S: 1e-9 },
  };
  const earth = {
    ...{ messageToken: "CNVX", referenceEpoch: EPOCH, transmissionTimeSow: 0 },
    ...{ xp: [0.5, 0, null], yp: [0.125, 0, null], dut1: [0, 0, null] },
  };
  const values = Array(8).fill(1e-8);
  const iono = { messageToken: "LNAV", transmissionEpoch: EPOCH, values };
  file.pushSystemTimeOffset({ system: "R", ...offset });
  file.pushEarthOrientation({ system: "J", ...earth });
  file.pushIonosphereFrame({ system: "J", ...iono });
  const text = file.toRinexString();
  for (const marker of ["> STO R   FDMA", "> EOP J   CNVX", "> ION J   LNAV"]) {
    assert.ok(text.includes(marker), marker);
  }
  using back = s.parseRinexNavFile(bytesOf(text));
  const frames = [back.systemTimeOffsets[0], back.earthOrientations[0], back.ionosphereFrames[0]];
  assert.deepEqual(
    frames.map(({ satellite, system }) => [satellite, system]),
    [
      [null, "R"],
      [null, "J"],
      [null, "J"],
    ],
  );
  // A frame that was read is taken as it is.
  file.pushIonosphereFrame(frames[2]);
  file.pushEarthOrientation(frames[1]);
  assert.equal(file.entryCount, 5);
  assert.throws(() => file.pushIonosphereFrame(iono), /state its system/);
  assert.throws(
    () => file.pushIonosphereFrame({ ...iono, satellite: "G01", system: "J" }),
    /G01 .* not of the stated system/,
  );
  assert.throws(() => file.pushIonosphereFrame({ ...iono, satellite: "J00" }), Error);
  assert.equal(file.entryCount, 5);
});

test("a frame takes only finite values", () => {
  using file = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  const offset = {
    ...{ satellite: "G02", messageToken: "LNAV", referenceEpoch: EPOCH, offsetCode: "GPUT" },
    ...{ transmissionTimeSow: 0, a0S: 0 },
  };
  const earth = {
    ...{ satellite: "G02", messageToken: "CNVX", referenceEpoch: EPOCH, transmissionTimeSow: 0 },
    ...{ xp: [0, null, null], yp: [0, null, null], dut1: [0, null, null] },
  };
  const iono = { satellite: "E01", messageToken: "IFNV", transmissionEpoch: EPOCH };
  for (const value of [Number.NaN, Number.POSITIVE_INFINITY]) {
    for (const [name, field] of [
      ["transmissionTimeSow", "transmission_time_sow"],
      ["a0S", "a0_s"],
      ["a1SS", "a1_s_s"],
      ["a2SS2", "a2_s_s2"],
    ]) {
      const frame = { ...offset, [name]: value };
      assert.throws(() => file.pushSystemTimeOffset(frame), new RegExp(field));
    }
    for (const name of ["xp", "yp", "dut1"]) {
      const frame = { ...earth, [name]: [0, value, null] };
      assert.throws(() => file.pushEarthOrientation(frame), new RegExp(name));
    }
    assert.throws(() => file.pushIonosphereFrame({ ...iono, values: [28.25, value, 0.01] }), Error);
  }
  assert.equal(file.entryCount, 0);
});

test("an ionosphere frame states its model", () => {
  using source = s.parseRinexNavFile(V4);
  const frames = source.ionosphereFrames;
  assert.deepEqual([...new Set(frames.map(({ model }) => model))].sort(), [
    "klobuchar",
    "nequickG",
  ]);
  const galileo = frames.find(({ model }) => model === "nequickG");
  assert.deepEqual(galileo.galileoNequick, galileo.values.slice(0, 3));
  const gps = frames.find(({ system }) => system === "G");
  assert.deepEqual([...gps.klobuchar.alpha, ...gps.klobuchar.beta], gps.values.slice(0, 8));

  using file = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  const frame = { satellite: "E01", messageToken: "IFNV", transmissionEpoch: EPOCH };
  assert.throws(() => file.pushIonosphereFrame({ ...frame, values: [1, 2] }), /values\[2\]/);
  assert.throws(() => file.pushIonosphereFrame({ ...frame, values: [1, 2, 3, 4, 5] }), /at most 4/);
  assert.throws(
    () => file.pushIonosphereFrame({ ...frame, satellite: "R01", values: [1, 2, 3] }),
    /no ionosphere frame/,
  );
  assert.equal(file.entryCount, 0);
});

test("a NavIC frame states its areas", () => {
  using file = new s.RinexNavFile({ version: { major: 4, minor: 2 } });
  const region = (least) => ({
    coefficients: [100 + least, 0.5, 0.25],
    disturbanceFlag: 1,
    longitudeDeg: [30, 130],
    modipDeg: [least, least + 20],
  });
  const nequick = {
    satellite: "I02",
    transmissionEpoch: EPOCH,
    issueOfData: 3,
    regions: [region(-20), region(0), region(20)],
  };
  file.pushNavicNequickFrame(nequick);
  const values = [5, null, null, 1e-8, 2e-8, 0, 0, 9e4, 0, 0, 0, 30, 130, -40, 40];
  const klobuchar = {
    satellite: "I02",
    system: "I",
    messageToken: "L1NV",
    transmissionEpoch: EPOCH,
    values,
  };
  file.pushIonosphereFrame(klobuchar);
  using back = written(file);
  assert.deepEqual(back.navicNequickFrames, [nequick]);
  const [frame] = back.ionosphereFrames;
  assert.equal(frame.issueOfData, 5);
  assert.deepEqual(frame.klobuchar.alpha, [1e-8, 2e-8, 0, 0]);
  assert.deepEqual(frame.area, { longitudeDeg: [30, 130], latitudeDeg: [-40, 40] });
});

test("a store keeps the records that a function accepts", () => {
  using store = s.parseRinexNav(V4);
  using before = store.asEphemerisSource();
  const all = store.records.map(({ satellite }) => satellite);
  const gps = all.filter((satellite) => satellite.startsWith("G"));
  const glonass = store.glonassRecordCount;
  const { satellite, time } = store.records
    .filter((record) => record.satellite.startsWith("E"))
    .map(({ satellite, toe }) => ({ satellite, time: toe.week * 604800 + toe.towS - 630763200 }))
    .find(({ satellite, time }) => store.evaluate(satellite, time) !== undefined);
  const state = (tJ2000S) => ({ tJ2000S, positionEcefM: [2e7, 1e7, 1e7] });
  let calls = 0;
  assert.throws(
    () =>
      store.retain((record) => {
        record.free();
        calls += 1;
        if (calls === 3) throw new RangeError("stop");
        return false;
      }),
    (error) => error instanceof RangeError && error.message === "stop",
  );
  assert.equal(calls, 3);
  assert.throws(() => store.retain(() => 1), /true or false/);
  assert.equal(store.recordCount, all.length);

  store.retain((record) => {
    const keep = record.satellite.startsWith("G");
    record.free();
    return keep;
  });
  assert.deepEqual(
    store.records.map(({ satellite }) => satellite),
    gps,
  );
  assert.equal(store.glonassRecordCount, glonass);
  // The settings that were made before a change stay, and so does the source.
  store.setSelectionPolicy(s.BroadcastSelectionPolicy.RtklibNearestReference);
  assert.equal(store.recordCount, gps.length);
  assert.equal(store.evaluate(satellite, time), undefined);
  assert.equal(s.comparePositionSeries(before, satellite, [state(time)]).epochs.length, 1);
});

test("a record is selected by time and by issue", () => {
  using store = s.parseRinexNav(V4);
  const { record, time } = gpsRecord(store);
  const { satellite } = record;
  const selected = store.selectRecordAt(satellite, time);
  assert.equal(selected.satellite, satellite);
  const iode = Number(selected.iodc) % 256;
  const { GpsLnav, GpsCnav } = s.NavMessage;
  assert.equal(store.selectByIssueAt(satellite, GpsLnav, iode, time).equals(selected), true);
  assert.equal(store.selectByIssueAt(satellite, GpsLnav, (iode + 1) % 256, time), undefined);
  assert.equal(store.selectByIssueAt(satellite, GpsCnav, iode, time), undefined);
  const state = store.stateByIodeAt(satellite, iode, time);
  const evaluated = store.evaluate(satellite, time);
  assert.deepEqual(state.positionM, evaluated.positionM);
  assert.equal(state.clockS, evaluated.clockS);
  assert.equal(store.stateByIodeAt(satellite, (iode + 1) % 256, time), undefined);
  assert.equal(store.selectRecordAt("G33", time), undefined);
  assert.throws(() => store.selectByIssueAt(satellite, 99, iode, time), RangeError);
  assert.throws(() => store.stateByIodeAt(satellite, 256, time), RangeError);
});

test("the channels of GLONASS are listed by slot", () => {
  using store = s.parseRinexNav(V4);
  const channels = store.glonassFrequencyChannels;
  for (const record of store.glonassRecords) {
    assert.equal(channels[Number(record.satellite.slice(1))], record.freqChannel);
  }
  assert.ok(Object.keys(channels).length > 0);
});

test("an orbit and a clock are evaluated from parameters", () => {
  using store = s.parseRinexNav(V4);
  const records = store.records.filter(
    ({ satellite, cnav }) => cnav !== undefined || !satellite.startsWith("J"),
  );
  for (const record of records) {
    const { satellite, elements, clock, cnav, groupDelayS } = record;
    const time = elements.toeSow + 900;
    const evaluated = record.evaluate(time);
    const parameters = {
      ...{ satellite, elements, clock, groupDelayS },
      cnav: cnav && { adotMS: cnav.adotMS, deltaN0DotRadS2: cnav.deltaN0DotRadS2 },
    };
    const found = s.evaluateBroadcastClock(parameters, time);
    assert.equal(found.clockS, evaluated.clockS);
    assert.equal(found.relativisticS, evaluated.relativisticClockS);
    assert.equal(found.groupDelayS, evaluated.groupDelayS);
    const orbit = s.evaluateBroadcastOrbit({ satellite, elements, cnav: parameters.cnav }, time);
    assert.deepEqual(orbit, evaluated.orbit);
    assert.deepEqual(orbit.positionM, [...evaluated.positionM]);
    assert.equal(orbit.timeFromReferenceS, 900);
    const { valueRad, iterations } = s.broadcastEccentricAnomaly(orbit.meanAnomalyRad, elements.e);
    assert.deepEqual([valueRad, iterations], [orbit.eccentricAnomalyRad, orbit.keplerIterations]);
  }
  assert.ok(records.some(({ cnav }) => cnav !== undefined) || records.length > 0);
});

test("the constants of an evaluation can be stated", () => {
  using store = s.parseRinexNav(V4);
  const { record } = gpsRecord(store);
  const { satellite, elements, clock } = record;
  const constants = s.broadcastConstants(satellite);
  const time = elements.toeSow;
  const own = s.evaluateBroadcastClock({ satellite, elements, clock, constants }, time);
  assert.deepEqual(own, s.evaluateBroadcastClock({ satellite, elements, clock }, time));
  const orbit = s.evaluateBroadcastOrbit({ satellite, elements }, time);
  const { relativisticClockSSqrtM } = constants;
  const relativistic = s.relativisticClockCorrectionS(
    relativisticClockSSqrtM,
    elements.e,
    elements.sqrtA,
    orbit.eccentricAnomalyRad,
  );
  assert.ok(Math.abs(relativistic - own.relativisticS) < 1e-22);
  const { af0, af1, af2, tocSow } = clock;
  // The satellite clock shows the reference time when the system time is `af0` earlier.
  const bias = s.broadcastClockBiasS({ af0, af1, af2, tocSow }, tocSow);
  assert.ok(Math.abs(bias - (af0 - af1 * af0)) < 1e-18);
  const slower = { ...constants, gmM3S2: constants.gmM3S2 * 0.99 };
  assert.notDeepEqual(
    s.evaluateBroadcastOrbit({ satellite, elements, constants: slower }, time + 60).positionM,
    s.evaluateBroadcastOrbit({ satellite, elements }, time + 60).positionM,
  );
  assert.throws(
    () => s.evaluateBroadcastOrbit({ satellite: "R01", elements }, time),
    /state vector/,
  );
  assert.throws(() => s.evaluateBroadcastOrbit({ satellite, elements, clock }, time), /clock/);
});

test("rates of CNAV are refused for a geostationary satellite of BeiDou", () => {
  using store = s.parseRinexNav(V4);
  const { elements, clock } = gpsRecord(store).record;
  const cnav = { adotMS: 0, deltaN0DotRadS2: 0 };
  const time = elements.toeSow;
  for (const call of [
    (own) => s.evaluateBroadcastOrbit({ elements, ...own }, time),
    (own) => s.evaluateBroadcastClock({ elements, clock, ...own }, time),
  ]) {
    for (const satellite of ["C01", "C59"]) {
      call({ satellite });
      call({ satellite, cnav: null });
      assert.throws(() => call({ satellite, cnav }), {
        name: "RangeError",
        message: /parameters\.cnav is not for .*parameters\.satellite/,
      });
    }
    call({ satellite: "C20", cnav });
  }
});

test("the geostationary satellites of BeiDou", () => {
  const all = Array.from({ length: 63 }, (_, index) => index + 1);
  const geo = all.filter((prn) => s.isBeidouGeo(`C${String(prn).padStart(2, "0")}`));
  assert.deepEqual(geo, [1, 2, 3, 4, 5, 59, 60, 61, 62, 63]);
  assert.equal(s.isBeidouGeo("G01"), false);
  assert.throws(() => s.isBeidouGeo("nope"), TypeError);
});
