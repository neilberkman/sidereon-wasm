// What the adapters of the shared cases have in common: names, times, stations
// and the refusals that the package has no error for.
import * as s from "../../pkg-node/sidereon.js";

/** What an adapter refuses itself, because the package has no error for it. */
export class Refusal extends Error {
  constructor(kind, field, message) {
    super(message);
    this.outcome = { kind, field, message };
  }
}

/** `object` with the names of `names`; a member that is not listed is an error. */
export function rename(object, names) {
  return Object.fromEntries(
    Object.entries(object).map(([key, value]) => {
      if (!(key in names)) throw new Error(`the adapter does not know the member ${key}`);
      const name = names[key];
      return typeof name === "function" ? name(value) : [name, value];
    }),
  );
}

/** Checks that a call has no other member than those that its adapter reads. */
export function only(object, ...names) {
  for (const key of Object.keys(object)) {
    if (!names.includes(key)) throw new Error(`the adapter does not know the member ${key}`);
  }
}

/** States that the function of the package has no parameter for these members. */
export const noParameter = (object, ...names) => names.map((name) => object[name]);

export const word = (name, words) => (value) => {
  if (!(value in words)) throw new Error(`the adapter does not know the value ${value}`);
  return [name, words[value]];
};

export const vector = (values) => (values === undefined ? undefined : Float64Array.from(values));
export const rowsOf = (values, width) =>
  Array.from({ length: values.length / width }, (_, row) =>
    Array.from(values.slice(row * width, (row + 1) * width)),
  );

// ---- times --------------------------------------------------------------------

export const SCALES = {
  UTC: s.TimeScale.Utc,
  TAI: s.TimeScale.Tai,
  TT: s.TimeScale.Tt,
  TCG: s.TimeScale.Tcg,
  TDB: s.TimeScale.Tdb,
  TCB: s.TimeScale.Tcb,
  GPST: s.TimeScale.Gpst,
  GST: s.TimeScale.Gst,
  BDT: s.TimeScale.Bdt,
  GLONASST: s.TimeScale.Glonasst,
  QZSST: s.TimeScale.Qzsst,
};

/** The system of the letter of its satellites. */
export const SYSTEMS = {
  G: s.GnssSystem.Gps,
  R: s.GnssSystem.Glonass,
  E: s.GnssSystem.Galileo,
  C: s.GnssSystem.BeiDou,
  J: s.GnssSystem.Qzss,
  I: s.GnssSystem.Navic,
  S: s.GnssSystem.Sbas,
};

/** Seconds since J2000 on the scale of the time. */
export const j2000 = ({ civil, second }) => s.civilToJ2000Seconds(...civil, second);

/** Seconds since J2000 for a call that takes the scale `scale`. */
export const secondsIn = (time, scale) => {
  const [year, month, day, hour, minute, second] = calendar(time, scale);
  return j2000({ civil: [year, month, day, hour, minute], second });
};

export const gpsTime = (time) => secondsIn(time, "GPST");

export function utcMicroseconds(time) {
  only(time, "scale", "unix_us");
  if (time.scale !== "UTC") throw new Error(`the call takes UTC, not ${time.scale}`);
  return BigInt(time.unix_us);
}

/** The calendar time on the scale `scale`, as the arguments of a call. */
export function calendar(time, scale) {
  only(time, "scale", "civil", "second");
  if (time.scale !== scale) throw new Error(`the call takes ${scale}, not ${time.scale}`);
  return [...time.civil, time.second];
}

/** The instant of a calendar time on its own scale. */
export function instant(time) {
  only(time, "scale", "civil", "second");
  return s.ClockInstant.fromCivil(SCALES[time.scale], new s.ClockEpoch(...time.civil, time.second));
}

export function groundStation(station) {
  only(station, "latitude_deg", "longitude_deg", "altitude_m");
  return new s.GroundStation(station.latitude_deg, station.longitude_deg, station.altitude_m);
}
