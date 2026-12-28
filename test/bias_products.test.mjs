// The header, the lines and the receiver biases of a bias product, and stated headers.
import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixtureText } from "./helpers.mjs";

const bytes = (text) => new TextEncoder().encode(text);
const DAY = (Date.UTC(2020, 0, 1, 6) - Date.UTC(2000, 0, 1, 12)) / 1000;
const HEAD = `%=BIA 1.00 TST 2020:001:00000 TST 2020:001:00000 2020:004:00000 A 00000005
+FILE/REFERENCE
 DESCRIPTION EDGE CASE PRODUCT
-FILE/REFERENCE
+BIAS/DESCRIPTION
 BIAS_MODE ABSOLUTE
 TIME_SYSTEM G
 SATELLITE_CLOCK_REFERENCE_OBSERVABLES G C1W C2W
 SATELLITE_CLOCK_REFERENCE_OBSERVABLES E C1C C5Q
-BIAS/DESCRIPTION
+BIAS/SOLUTION
*BIAS SVN_ PRN STATION__ OBS1 OBS2 BIAS_START____ BIAS_END______ UNIT
`;
const VALID = "2020:001:00000 2020:002:00000 ns  ";
const ROWS = [
  ` OSB       G   ALGO      C1C       ${VALID}    3.100000000000E+00 5.00000E-02`,
  ` OSB       E   ALGO      C1C       ${VALID}    4.200000000000E+00 6.00000E-02`,
  ` OSB  G063 G01 ALGO      C1C       ${VALID}    9.900000000000E+00 7.00000E-02`,
  ` DSB       G   ALGO      C1C  C1W  ${VALID}   -1.500000000000E+00 5.00000E-02`,
  ` DSB  G063 G01 ALGO      C1C  C1W  ${VALID}    2.500000000000E+00 5.00000E-02`,
];
const TEXT = `${HEAD}${ROWS.join("\n")}\n-BIAS/SOLUTION\n%=ENDBIA\n`;
const product = () => s.loadBiasSinex(bytes(TEXT));
const DCB = fixtureText("bias/made_up_p1c1_202606.dcb");
const near = (a, b) => assert.ok(Math.abs(a - b) <= 1e-15 * Math.abs(b), `${a} is not ${b}`);

test("the header has every row in the order of the file", () => {
  using set = product();
  const { sinex, description, fileReference, dcbMeta } = set.header;
  const midnight = "2020:001:00000";
  assert.deepEqual(sinex, {
    version: "1.00",
    fileAgency: "TST",
    creationTime: midnight,
    creationEpoch: { year: 2020, dayOfYear: 1, secondOfDay: 0 },
    dataAgency: "TST",
    start: midnight,
    end: "2020:004:00000",
    mode: "A",
    estimateCount: 5,
  });
  assert.deepEqual(description[0], { keyword: "BIAS_MODE", value: "ABSOLUTE", line: 6 });
  assert.equal(description.length, 4);
  assert.deepEqual(
    fileReference.map((row) => row.value),
    ["EDGE CASE PRODUCT"],
  );
  assert.equal(dcbMeta, null);
});

test("the clocks of the satellites refer to a pair of observables by system", () => {
  using set = product();
  assert.deepEqual(set.clockReference, { gps: ["C1W", "C2W"], galileo: ["C1C", "C5Q"] });
  using none = s.loadCodeDcb(bytes(DCB));
  assert.deepEqual(none.clockReference, {});
});

test("the source lines are those of the text", () => {
  using set = product();
  const lines = set.sourceLines;
  assert.equal(lines.map((line) => line.text + line.terminator).join(""), TEXT);
  assert.equal(lines.length, set.lineCounts.lines);
  assert.equal(lines[0].role, "header");
  const record = lines.find((line) => line.role === "record");
  assert.equal(record.index, 0);
  assert.equal(set.records[0].line, record.number);
  assert.equal(record.raw, null);
  assert.deepEqual(set.skippedLines, []);
});

test("a skipped line has its reason", () => {
  const text = `${HEAD}${ROWS[0]}\n OSB  damaged\n-BIAS/SOLUTION\n%=ENDBIA\n`;
  using set = s.loadBiasSinexLossy(bytes(text), "lenient");
  const [line, ...others] = set.skippedLines;
  assert.deepEqual(others, []);
  assert.equal(line.text, " OSB  damaged");
  assert.equal(line.role, "skipped");
  assert.equal(line.number, 14);
  assert.equal(typeof line.reason, "string");
});

test("a receiver bias belongs to a system or to a satellite", () => {
  using set = product();
  for (const [of, osb, dsb] of [
    ["GPS", 3.1, -1.5],
    ["G", 3.1, -1.5],
    ["G01", 9.9, 2.5],
  ]) {
    near(set.receiverCodeOsbSeconds(of, "ALGO", "C1C", DAY).value, osb * 1e-9);
    const found = set.receiverCodeDsbSeconds(of, "algo", "C1C", "C1W", DAY);
    near(found.value, dsb * 1e-9);
    const reverse = set.receiverCodeDsbSeconds(of, "ALGO", "C1W", "C1C", DAY, "gpst");
    assert.equal(reverse.value, -found.value);
  }
  near(set.receiverCodeOsbSeconds("galileo", "ALGO", "C1C", DAY).value, 4.2e-9);
  assert.equal(set.receiverCodeOsbSeconds("GPS", "BRUX", "C1C", DAY).status, "absent");
  assert.throws(() => set.receiverCodeOsbSeconds("X01", "ALGO", "C1C", DAY), {
    name: "TypeError",
    message: /neither a satellite nor a system/,
  });
});

test("a bias with a slope says which time its value refers to", () => {
  using set = product();
  assert.deepEqual(set.records[0].slopeReference, {
    at: "midpoint",
    start: { year: 2020, dayOfYear: 1, secondOfDay: 0 },
    end: { year: 2020, dayOfYear: 2, secondOfDay: 0 },
  });
});

test("a DCB product is written as Bias-SINEX with a stated header", () => {
  // Bias-SINEX has no place for the DOMES numbers of its receivers.
  const satellites = DCB.split("\n").filter((line) => !line.includes("M00"));
  const header = {
    fileAgency: "TST",
    creationEpoch: { year: 2026, dayOfYear: 182, secondOfDay: 0 },
    dataAgency: "TST",
    start: { year: 2026, dayOfYear: 152, secondOfDay: 0 },
  };
  using whole = s.loadCodeDcb(bytes(DCB));
  whole.setSinexHeader(header);
  assert.throws(() => whole.toBiasSinexText(), /a DOMES number has no place in Bias-SINEX/);
  using dcb = s.loadCodeDcb(bytes(satellites.join("\n")));
  assert.equal(dcb.header.dcbMeta.obs1, "P1");
  assert.equal(dcb.header.dcbMeta.month, 6);
  assert.throws(() => dcb.toBiasSinexText(), { name: "BiasError" });
  dcb.setSinexHeader(header);
  assert.equal(dcb.header.sinex.end, "0000:000:00000");
  assert.equal(dcb.header.sinex.estimateCount, null);
  const written = dcb.toBiasSinexText();
  assert.ok(written.startsWith("%=BIA 1.00 TST 2026:182:00000 TST 2026:152:00000"));
  using again = s.loadBiasSinex(bytes(written));
  assert.equal(again.header.sinex.estimateCount, dcb.recordCount);
});

test("a header that does not fit changes nothing", () => {
  using dcb = s.loadCodeDcb(bytes(DCB));
  const creationEpoch = { year: 2026, dayOfYear: 182, secondOfDay: 0 };
  const header = { fileAgency: "TST", creationEpoch, dataAgency: "TST" };
  const refused = { name: "BiasError" };
  assert.throws(() => dcb.setSinexHeader({ ...header, fileAgency: "TOOLONG" }), refused);
  assert.throws(
    () => dcb.setSinexHeader({ ...header, creationEpoch: { ...creationEpoch, dayOfYear: 400 } }),
    refused,
  );
  assert.equal(dcb.header.sinex, null);
  const meta = { obs1: "P1", obs2: "C1", year: 2026, month: 6 };
  assert.throws(() => dcb.setDcbMeta({ ...meta, month: 7 }), refused);
  assert.equal(dcb.header.dcbMeta.month, 6);
  dcb.setDcbMeta(meta);
  using sinex = product();
  assert.throws(() => sinex.setSinexHeader(header), refused);
  assert.throws(() => sinex.setDcbMeta(meta), refused);
});

test("a set with another header is still taken by other calls", () => {
  using dcb = s.loadCodeDcb(bytes(DCB));
  dcb.setSinexHeader({
    fileAgency: "TST",
    creationEpoch: { year: 2026, dayOfYear: 182, secondOfDay: 0 },
    dataAgency: "TST",
  });
  dcb.setDcbMeta({ obs1: "P1", obs2: "C1", year: 2026, month: 6 });
  assert.equal(dcb.header.sinex.fileAgency, "TST");
  assert.ok(dcb.toCodeDcbText().length > 0);
});

test("the ionosphere-free factors remove a delay", () => {
  const [f1, f2] = [1575.42e6, 1227.6e6];
  const [alpha, beta] = s.ionosphereFreeCoefficients(f1, f2);
  assert.ok(Math.abs(alpha + beta - 1) <= 1e-15);
  assert.ok(Math.abs(alpha / f1 ** 2 + beta / f2 ** 2) <= 1e-33);
  for (const pair of [
    [f1, f1],
    [0, f2],
    [f1, -f2],
    [NaN, f2],
    [f1, Infinity],
  ]) {
    assert.throws(() => s.ionosphereFreeCoefficients(...pair), RangeError);
  }
});
