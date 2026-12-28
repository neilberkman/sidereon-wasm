// Instants from and to calendar times, days of the year, weeks and whole counts.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as s from "../pkg-node/sidereon.js";

const { Utc, Gpst, Bdt } = s.TimeScale;
const { ClockInstant } = s;
// 2020-06-25 09:00:00 as unix seconds, and 2000-01-01 12:00:00.
const UNIX = 1_593_075_600n;
const NOON_J2000 = 946_728_000n;
const at = (scale, second = 0) =>
  ClockInstant.fromCalendar({ scale, year: 2020, month: 6, day: 25, hour: 9, second });
const range = { name: "RangeError" };

test("an instant has calendar fields in its own scale", () => {
  const calendar = at(Gpst, 0.5).toCalendar();
  assert.deepEqual(calendar, {
    ...{ scale: Gpst, year: 2020, month: 6, day: 25, hour: 9, minute: 0, second: 0.5 },
  });
  assert.ok(ClockInstant.fromCalendar(calendar).equals(at(Gpst, 0.5)));
  assert.ok(
    at(Gpst, 0.5).equals(ClockInstant.fromCivil(Gpst, new s.ClockEpoch(2020, 6, 25, 9, 0, 0.5))),
  );
  const leap = { scale: Utc, year: 2016, month: 12, day: 31, hour: 23, minute: 59, second: 60 };
  assert.deepEqual(ClockInstant.fromCalendar(leap).toCalendar(), leap);
  for (const refused of [{ month: 13 }, { day: 31 }, { hour: 24 }, { second: 60 }, { year: 0.5 }])
    assert.throws(() => ClockInstant.fromCalendar({ ...calendar, ...refused }), range);
  assert.throws(() => ClockInstant.fromCalendar({ ...calendar, hours: 9 }), TypeError);
  assert.throws(() => ClockInstant.fromCalendar({ scale: Utc, year: 2020, month: 6 }), TypeError);
});

test("a calendar time gives time scales by the tables of the caller", () => {
  const tables = s.TimeTables.embedded();
  const calendar = { scale: Utc, year: 2020, month: 6, day: 25, hour: 9 };
  const { value, ut1Degraded } = s.TimeScales.fromCalendarWithTables(calendar, tables);
  const instant = s.Instant.fromUnixMicros(UNIX * 1_000_000n);
  assert.equal(ut1Degraded, null);
  assert.equal(value.ttJd, instant.ttJd);
  assert.equal(value.ut1Jd, instant.ut1Jd);

  const far = { scale: Utc, year: 2100, month: 1, day: 1 };
  assert.throws(() => s.TimeScales.fromCalendarWithTables(far, tables));
  const permissive = s.TimeScales.fromCalendarWithTables(far, tables, "permissive");
  assert.equal(permissive.ut1Degraded, "afterCoverage");
});

test("a day of the year", () => {
  const noon = { scale: Utc, year: 2020, month: 12, day: 31, hour: 12 };
  assert.deepEqual(ClockInstant.fromCalendar(noon).toDayOfYear(), { year: 2020, dayOfYear: 366.5 });
  const again = ClockInstant.fromDayOfYear(Utc, 2020, 366.5).toCalendar();
  assert.deepEqual(again, { ...noon, minute: 0, second: 0 });
  // A day after the end of the year is one of the next year.
  const { year, month, day } = ClockInstant.fromDayOfYear(Utc, 2020, 367).toCalendar();
  assert.deepEqual([year, month, day], [2021, 1, 1]);
  assert.throws(() => ClockInstant.fromDayOfYear(Utc, 2020, NaN), range);
});

test("a week and its seconds", () => {
  const week = at(Gpst).toGnssWeekTow();
  assert.deepEqual([week.system, week.week, week.towS], [Gpst, 2111, 378000]);
  assert.deepEqual(ClockInstant.fromGnssWeekTow(week).toCalendar(), at(Gpst).toCalendar());
  assert.equal(at(Bdt).toGnssWeekTow().week, 755);
  assert.throws(() => at(Utc).toGnssWeekTow(), range);
});

test("Julian dates and seconds since J2000", () => {
  const date = at(Utc).toJulianDate();
  assert.deepEqual([date.whole, date.fraction], [2459025.5, 0.375]);
  const seconds = UNIX - NOON_J2000;
  assert.equal(at(Gpst, 0.5).toJ2000Seconds(), Number(seconds) + 0.5);
  const whole = ClockInstant.fromWholeJ2000Seconds(Gpst, seconds);
  assert.equal(whole.toWholeJ2000Seconds(), seconds);
  assert.deepEqual(
    ClockInstant.fromJ2000Seconds(Gpst, Number(seconds)).toCalendar(),
    whole.toCalendar(),
  );
  assert.throws(() => at(Gpst, 0.5).toWholeJ2000Seconds(), range);
  assert.equal(at(Gpst, 0.5).toWholeJ2000Seconds({ rounding: "floor" }), seconds);
  assert.throws(() => ClockInstant.fromJ2000Seconds(Gpst, NaN), range);
});

test("unix counts in the own scale and in UTC", () => {
  // GPS time is 18 s ahead of UTC in 2020.
  for (const [prefix, second] of [
    ["", 0],
    ["Utc", 18],
  ]) {
    const instant = at(Gpst, second);
    for (const [unit, factor] of [
      ["Seconds", 1n],
      ["Microseconds", 1_000_000n],
      ["Nanoseconds", 1_000_000_000n],
    ]) {
      const count = UNIX * factor;
      assert.equal(instant[`to${prefix}Unix${unit}`](), count, `${prefix} ${unit}`);
      const made = ClockInstant[`from${prefix}Unix${unit}`](Gpst, count);
      assert.deepEqual(made.toCalendar(), instant.toCalendar(), `${prefix} ${unit}`);
    }
  }
  assert.throws(() => ClockInstant.fromUnixNanoseconds(Utc, 1n << 130n), range);
  assert.throws(() => ClockInstant.fromUnixSeconds(Utc, 1n << 70n), range);
});

test("a rounded count states its rule", () => {
  const instant = at(Utc, 0.75);
  for (const name of ["toUnixSeconds", "toUtcUnixSeconds"]) {
    assert.throws(() => instant[name](), range);
    assert.equal(instant[name]({ rounding: "floor" }), UNIX);
    assert.equal(instant[name]({ rounding: "nearest" }), UNIX + 1n);
    assert.throws(() => instant[name]({ leapSecond: "following_second" }), /state rounding/);
    assert.throws(() => instant[name]({ rounding: "up" }), TypeError);
    assert.throws(() => instant[name]({ rounding: "floor", other: 1 }), TypeError);
  }
  const leap = { scale: Utc, year: 2016, month: 12, day: 31, hour: 23, minute: 59, second: 60 };
  const inside = ClockInstant.fromCalendar(leap);
  assert.throws(() => inside.toUtcUnixSeconds(), range);
  assert.throws(() => inside.toUtcUnixSeconds({ rounding: "floor" }), range);
  const following = { rounding: "floor", leapSecond: "following_second" };
  assert.equal(inside.toUtcUnixSeconds(following), 1_483_228_800n);
});

test("a label states a time", () => {
  assert.equal(s.labelStatesTime(1000, 1000, Gpst), true);
  assert.equal(s.labelStatesTime(1000, 1001, Gpst), false);
  assert.equal(s.labelStatesTime(NaN, 1000), false);
  // The label 09:00:18 in GPS time is 09:00:00 in UTC.
  const utc = Number(UNIX - NOON_J2000);
  assert.equal(s.labelStatesTime(utc + 18, utc, Utc), true);
});

test("coordinate time", () => {
  // The scales agree at 1977-01-01 00:00:32.184, and TCB - TDB has 6.55e-5 s there.
  const origin = 2_443_144.5003725;
  const tt = origin + 10_000;
  const near = (left, right, tolerance) =>
    assert.ok(Math.abs(left - right) <= tolerance, `${left} ${right}`);
  near(s.ttToTcgJd(origin), origin, 1e-9);
  near((s.ttToTcgJd(tt) - tt) * 86400, 6.969290134e-10 * 1e4 * 86400, 1e-4);
  near(s.tcgToTtJd(s.ttToTcgJd(tt)), tt, 1e-9);
  near((s.tdbToTcbJd(tt) - tt) * 86400, 1.550519768e-8 * 1e4 * 86400, 1e-3);
  near(s.tcbToTdbJd(s.tdbToTcbJd(tt)), tt, 1e-9);
  for (const convert of [s.ttToTcgJd, s.tcgToTtJd, s.tdbToTcbJd, s.tcbToTdbJd])
    assert.throws(() => convert(NaN), range);

  const instant = s.Instant.fromUnixMicros(UNIX * 1_000_000n);
  const scales = instant.timeScales();
  for (const [scale, own, date] of [
    [s.TimeScale.Tt, scales.ttInstant(), "ttJd"],
    [s.TimeScale.Tdb, scales.tdbInstant(), "tdbJd"],
    [s.TimeScale.Tcg, scales.tcgInstant(), "tcgJd"],
    [s.TimeScale.Tcb, scales.tcbInstant(), "tcbJd"],
  ]) {
    assert.equal(own.scale, scale);
    const { whole, fraction } = own.toJulianDate();
    near(whole + fraction, scales[date], 1e-9);
    assert.equal(instant[date], scales[date]);
    const split = scales[`${date}Split`];
    near(split.whole + split.fraction, scales[date], 1e-9);
  }
  near(scales.tcgJd, s.ttToTcgJd(scales.ttJd), 1e-9);
  near(scales.tcbJd, s.tdbToTcbJd(scales.tdbJd), 1e-9);
});

test("time scales of nanoseconds and of an instant outside the UT1 table", () => {
  const us = UNIX * 1_000_000n;
  const { value } = s.TimeScales.fromUtcUnixNanoseconds(us * 1000n);
  assert.equal(value.ut1Jd, s.Instant.fromUnixMicros(us).ut1Jd);
  assert.ok(value.clone().equals(value));

  const farNs = 4_102_444_800_000_000_000n;
  assert.throws(() => s.TimeScales.fromUtcUnixNanoseconds(farNs));
  const accepted = s.TimeScales.fromUtcUnixNanoseconds(farNs, "permissive");
  assert.equal(accepted.ut1Degraded, "afterCoverage");
  const far = s.Instant.fromUnixMicros(farNs / 1000n).timeScales();
  assert.throws(() => far.gcrsToItrsMatrix());
  assert.throws(() => far.withUt1Validity());
  const usable = far.withUt1Validity("permissive");
  assert.equal(usable.ut1Degraded, "afterCoverage");
  assert.equal(usable.value.gcrsToItrsMatrix().length, 9);
});

test("the interval of a UT1 table", () => {
  const info = s.ut1CoverageInfo();
  assert.equal(info.coversJdTt(info.firstJdTt), true);
  assert.equal(info.coversJdTt(info.lastJdTt + 1), false);
  assert.equal(info.coversJdTt(NaN), false);
  assert.equal(info.check(2_459_025.5), null);
  assert.throws(() => info.check(info.lastJdTt + 1), { name: "CoverageError" });
  assert.equal(info.check(info.lastJdTt + 1, "permissive"), "afterCoverage");
  assert.equal(info.check(info.firstJdTt - 1, "permissive"), "beforeCoverage");

  const tables = s.TimeTables.embedded();
  assert.equal(tables.checkUt1Coverage(2_459_025.5), null);
  assert.throws(() => tables.checkUt1Coverage(info.lastJdTt + 1), { name: "CoverageError" });
  assert.equal(tables.checkUt1Coverage(info.lastJdTt + 1, "permissive"), "afterCoverage");
});
