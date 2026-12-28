// The adapters for time, frames, geodesy and the geometry of orbits.
import * as s from "../../pkg-node/sidereon.js";
import {
  SCALES,
  calendar,
  groundStation,
  instant,
  j2000,
  only,
  rename,
  vector,
} from "./support.mjs";

// ---- time ---------------------------------------------------------------------

function scaleOffset(input) {
  only(input, "from", "to", "utc_julian_date");
  const scales = [SCALES[input.from], SCALES[input.to]];
  const date = input.utc_julian_date;
  const offset =
    date === undefined ? s.timescaleOffsetS(...scales) : s.timescaleOffsetAtS(...scales, date);
  return { offset_s: offset };
}

function timeScales(input) {
  only(input, "time");
  const scales = s.TimeScales.fromUtc(...calendar(input.time, "UTC"));
  return {
    jd_whole: scales.jdWhole,
    ut1_fraction: scales.ut1Fraction,
    tt_fraction: scales.ttFraction,
    tdb_fraction: scales.tdbFraction,
    ut1_in_table: scales.ut1Degraded === undefined,
  };
}

function j2000Seconds(input) {
  only(input, "time");
  if (!(input.time.scale in SCALES)) throw new Error(`no time scale ${input.time.scale}`);
  return { j2000_s: j2000(input.time) };
}

function parseIso(input, options) {
  only(input, "text", "scale");
  const read = s.Iso8601DateTime.parse(
    input.text,
    SCALES[input.scale],
    rename(options, { require_utc_designator: "requireUtcDesignator" }),
  );
  return {
    civil: [read.year, read.month, read.day, read.hour, read.minute],
    second: read.second + Number(read.attosecond) / 1e18,
  };
}

function formatIso(input) {
  only(input, "time", "fractional_digits");
  return { text: s.formatIso8601(instant(input.time), input.fractional_digits) };
}

// ---- frames and geodesy ---------------------------------------------------------

function temeToGcrs(input) {
  only(input, "position_km", "velocity_km_s", "time", "skyfield_arithmetic");
  const states = s.TimeScales.fromUtc(...calendar(input.time, "UTC")).temeToGcrs(
    vector(input.position_km),
    vector(input.velocity_km_s),
    input.skyfield_arithmetic,
  );
  return { position_km: states.positionKm, velocity_km_s: states.velocityKmS };
}

function gcrsToItrs(input) {
  only(input, "position_km", "time", "skyfield_arithmetic");
  const scales = s.TimeScales.fromUtc(...calendar(input.time, "UTC"));
  return { position_km: scales.gcrsToItrs(vector(input.position_km), input.skyfield_arithmetic) };
}

function itrsToGcrs(input) {
  only(input, "position_km", "time");
  const scales = s.TimeScales.fromUtc(...calendar(input.time, "UTC"));
  return { position_km: scales.itrsToGcrs(vector(input.position_km)) };
}

function siderealTime(input) {
  only(input, "time");
  const scales = s.TimeScales.fromUtc(...calendar(input.time, "UTC"));
  return { mean_rad: scales.gmstRadians(), apparent_rad: scales.gastRadians() };
}

function toItrf(input) {
  only(input, "latitude_rad", "longitude_rad", "height_m");
  const place = new s.Wgs84Geodetic(input.latitude_rad, input.longitude_rad, input.height_m);
  return { position_m: s.geodeticToItrf(place).asArray() };
}

function fromItrf(input) {
  only(input, "position_m");
  const place = s.itrfToGeodetic(new s.ItrfPositionM(...input.position_m));
  return { latitude_rad: place.latRad, longitude_rad: place.lonRad, height_m: place.heightM };
}

function geodesicInverse(input) {
  only(input, "latitude_1_deg", "longitude_1_deg", "latitude_2_deg", "longitude_2_deg");
  const line = s.geodesicInverse(
    input.latitude_1_deg,
    input.longitude_1_deg,
    input.latitude_2_deg,
    input.longitude_2_deg,
  );
  return {
    distance_m: line.distanceM,
    azimuth_1_deg: line.initialAzimuthDeg,
    azimuth_2_deg: line.finalAzimuthDeg,
  };
}

function geodesicDirect(input) {
  only(input, "latitude_1_deg", "longitude_1_deg", "azimuth_1_deg", "distance_m");
  const end = s.geodesicDirect(
    input.latitude_1_deg,
    input.longitude_1_deg,
    input.azimuth_1_deg,
    input.distance_m,
  );
  return {
    latitude_2_deg: end.lat2Deg,
    longitude_2_deg: end.lon2Deg,
    azimuth_2_deg: end.finalAzimuthDeg,
  };
}

function undulation(input) {
  only(input, "latitude_rad", "longitude_rad");
  return { undulation_m: s.egm96Undulation(input.latitude_rad, input.longitude_rad) };
}

// ---- geometry of satellites and orbits --------------------------------------------

function dilution(input) {
  only(input, "lines_of_sight", "weights", "latitude_deg", "longitude_deg");
  const radians = (degrees) => degrees * (Math.PI / 180);
  const dop = s.gnssDop(
    vector(input.lines_of_sight.flat()),
    vector(input.weights),
    new s.Wgs84Geodetic(radians(input.latitude_deg), radians(input.longitude_deg), 0),
  );
  const { gdop, pdop, hdop, vdop, tdop } = dop;
  return { gdop, pdop, hdop, vdop, tdop };
}

function ionosphereFree(input) {
  only(input, "observation_1_m", "observation_2_m", "frequency_1_hz", "frequency_2_hz");
  const { observation_1_m: first, observation_2_m: second } = input;
  return {
    combined_m: s.ionosphereFree(first, second, input.frequency_1_hz, input.frequency_2_hz),
  };
}

/** The engine and the package have no default here; this is the constant of the Earth. */
const MU_EARTH_KM3_S2 = 398600.4418;

function gravity(options) {
  only(options, "mu_km3_s2");
  return options.mu_km3_s2 ?? MU_EARTH_KM3_S2;
}

function elementsOfState(input, options) {
  only(input, "position_km", "velocity_km_s");
  const found = s.rv2coe(vector(input.position_km), vector(input.velocity_km_s), gravity(options));
  return {
    semi_latus_rectum_km: found.p,
    semi_major_axis_km: found.a,
    eccentricity: found.ecc,
    inclination_rad: found.incl,
    right_ascension_rad: found.raan,
    argument_of_perigee_rad: found.argp,
    true_anomaly_rad: found.nu,
  };
}

function stateOfElements(input, options) {
  const elements = rename(input, {
    semi_latus_rectum_km: "p",
    eccentricity: "ecc",
    inclination_rad: "incl",
    right_ascension_rad: "raan",
    argument_of_perigee_rad: "argp",
    true_anomaly_rad: "nu",
  });
  const state = s.coe2rv(elements, gravity(options));
  return { position_km: state.positionKm, velocity_km_s: state.velocityKmS };
}

function relativeState(input) {
  only(input, "chief", "deputy");
  const inertial = (state) => ({
    epochS: 0,
    ...rename(state, { position_km: "positionKm", velocity_km_s: "velocityKmS" }),
  });
  const found = s.relativeState(inertial(input.chief), inertial(input.deputy));
  return { position_km: found.positionKm, velocity_km_s: found.velocityKmS };
}

function collisionProbability(input, options) {
  only(input, "object_1", "object_2", "hard_body_radius_km");
  only(options, "method");
  const object = (state) => {
    only(state, "position_km", "velocity_km_s", "covariance_km2");
    return new s.ConjunctionState(
      vector(state.position_km),
      vector(state.velocity_km_s),
      vector(state.covariance_km2.flat()),
    );
  };
  const found = s.collisionProbability(
    object(input.object_1),
    object(input.object_2),
    input.hard_body_radius_km,
    options.method,
  );
  return {
    probability: found.pc,
    miss_distance_km: found.missKm,
    relative_speed_km_s: found.relativeSpeedKmS,
  };
}

function eclipseStatus(input) {
  only(input, "satellite_position_km", "sun_position_km");
  const positions = [vector(input.satellite_position_km), vector(input.sun_position_km)];
  return {
    status: s.eclipseStatus(...positions)[0],
    shadow_fraction: s.shadowFraction(...positions)[0],
  };
}

function dopplerShift(input) {
  only(input, "position_km", "velocity_km_s", "station", "time", "frequency_hz");
  groundStation(input.station);
  const shift = s.dopplerShift(
    vector(input.position_km),
    vector(input.velocity_km_s),
    input.station.latitude_deg,
    input.station.longitude_deg,
    input.station.altitude_m / 1000,
    ...calendar(input.time, "UTC"),
    input.frequency_hz,
  );
  return { range_rate_km_s: shift.rangeRateKmS, doppler_hz: shift.dopplerHz };
}

function toGnssWeek(input) {
  only(input, "time");
  const { week, towS } = instant(input.time).toGnssWeekTow();
  return { week, time_of_week_s: towS };
}

function fromGnssWeek(input) {
  only(input, "scale", "week", "time_of_week_s");
  const week = new s.GnssWeekTow(SCALES[input.scale], input.week, input.time_of_week_s);
  const { year, month, day, hour, minute, second } =
    s.ClockInstant.fromGnssWeekTow(week).toCalendar();
  return { civil: [year, month, day, hour, minute], second };
}

export const geometry = {
  "time.to_gnss_week": toGnssWeek,
  "time.from_gnss_week": fromGnssWeek,
  "time.scale_offset": scaleOffset,
  "time.scales": timeScales,
  "time.j2000_seconds": j2000Seconds,
  "time.parse_iso8601": parseIso,
  "time.format_iso8601": formatIso,
  "frames.teme_to_gcrs": temeToGcrs,
  "frames.gcrs_to_itrs": gcrsToItrs,
  "frames.itrs_to_gcrs": itrsToGcrs,
  "frames.sidereal_time": siderealTime,
  "geodetic.to_itrf": toItrf,
  "geodetic.from_itrf": fromItrf,
  "geodesic.inverse": geodesicInverse,
  "geodesic.direct": geodesicDirect,
  "geoid.undulation": undulation,
  "dop.from_line_of_sight": dilution,
  "combinations.ionosphere_free": ionosphereFree,
  "elements.from_state": elementsOfState,
  "elements.to_state": stateOfElements,
  "relative.state": relativeState,
  "conjunction.collision_probability": collisionProbability,
  "events.eclipse_status": eclipseStatus,
  "doppler.range_rate": dopplerShift,
};
