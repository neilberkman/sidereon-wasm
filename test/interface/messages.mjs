// The adapters for messages and text formats.
import * as s from "../../pkg-node/sidereon.js";
import { only, rename } from "./support.mjs";

function message(input, file) {
  only(input, "message");
  return new TextDecoder().decode(file(input.message));
}

function readNmea(input, _options, file) {
  only(input, "log");
  const read = s.parseNmea(file(input.log));
  const fixes = read.sentences.flatMap(({ body }) => (body.kind === "gga" ? [body.body] : []));
  return {
    sentence_count: read.sentenceCount,
    skipped_count: read.diagnostics.skipCount,
    gga_latitude_deg: fixes.map((fix) => fix.latitude?.degrees ?? null),
    gga_longitude_deg: fixes.map((fix) => fix.longitude?.degrees ?? null),
    gga_altitude_m: fixes.map((fix) => fix.altitudeMslM ?? null),
    gga_quality: fixes.map((fix) => fix.quality ?? null),
    gga_satellites_used: fixes.map((fix) => fix.satellitesUsed ?? null),
  };
}

function writeGga(input) {
  const request = rename(input, {
    talker: "talker",
    second_of_day: "timeSecondsOfDay",
    latitude_deg: "latDeg",
    longitude_deg: "lonDeg",
    satellites_used: "satellitesUsed",
    hdop: "hdop",
    altitude_m: "altitudeMslM",
    geoid_separation_m: "geoidSeparationM",
  });
  const sentence = s.nmeaWriteGga({ ...request, quality: 1, coordinateDecimals: 4 });
  return { sentence: sentence.replace(/\r\n$/, "") };
}

function decodeStation(input) {
  only(input, "frame_hex");
  const bytes = Uint8Array.from(input.frame_hex.match(/../g), (pair) => parseInt(pair, 16));
  const station = s.decodeRtcmFrame(bytes).message;
  return {
    message_number: station.messageNumber,
    station_id: station.referenceStationId,
    position_m: [station.xM, station.yM, station.zM],
    antenna_height_m: station.antennaHeightM ?? null,
  };
}

function readOem(input, _options, file) {
  const oem = s.parseOemKvn(message(input, file));
  const { metadata, states, covariances } = oem.segments[0];
  return {
    segment_count: oem.segmentCount,
    object_id: metadata.objectId,
    ref_frame: metadata.refFrame,
    time_system: metadata.timeSystem,
    epochs: states.map((state) => state.epoch),
    positions_km: states.map((state) => state.positionKm),
    velocities_km_s: states.map((state) => state.velocityKmS),
    covariance_count: covariances.length,
  };
}

function readOpm(input, _options, file) {
  const { metadata, state, spacecraft, maneuvers } = s.parseOpmKvn(message(input, file));
  return {
    object_id: metadata.objectId,
    ref_frame: metadata.refFrame,
    time_system: metadata.timeSystem,
    epoch: state.epoch,
    position_km: state.positionKm,
    velocity_km_s: state.velocityKmS,
    mass_kg: spacecraft?.massKg ?? null,
    maneuver_count: maneuvers.length,
  };
}

function readCdm(input, _options, file) {
  const cdm = s.parseCdmKvn(message(input, file));
  const { object1, object2 } = cdm;
  return {
    message_id: cdm.messageId ?? null,
    tca: cdm.tca ?? null,
    miss_distance_m: cdm.missDistanceM ?? null,
    relative_speed_m_s: cdm.relativeSpeedMS ?? null,
    collision_probability: cdm.collisionProbability ?? null,
    object_1_name: object1.objectName ?? null,
    object_2_name: object2.objectName ?? null,
    object_1_position_km: object1.positionKm,
    object_1_velocity_km_s: object1.velocityKmS,
    object_1_covariance_rtn_m2: object1.covarianceRtn,
  };
}

/** The package has a reader for each form, so the first character decides here. */
function readOmm(input, _options, file) {
  const text = message(input, file);
  const omm = /^\s*[[{]/.test(text) ? s.parseOmmJson(text) : s.parseOmmKvn(text);
  const { epoch } = omm;
  return {
    object_name: omm.objectName ?? null,
    object_id: omm.objectId ?? null,
    norad_cat_id: omm.noradCatId ?? null,
    epoch: [
      ...[epoch.year, epoch.month, epoch.day, epoch.hour, epoch.minute, epoch.second],
      epoch.microsecond,
    ],
    mean_motion_rev_per_day: omm.meanMotion ?? null,
    eccentricity: omm.eccentricity,
    inclination_deg: omm.inclinationDeg,
    right_ascension_deg: omm.raOfAscNodeDeg,
    argument_of_perigee_deg: omm.argOfPericenterDeg,
    mean_anomaly_deg: omm.meanAnomalyDeg,
    bstar: omm.bstar ?? null,
  };
}

function readTle(input) {
  only(input, "line_1", "line_2");
  const tle = new s.Tle(input.line_1, input.line_2);
  return {
    catalog_number: tle.catalogNumber,
    epoch_year: tle.epochYear,
    epoch_day_of_year: tle.epochDayOfYear,
    mean_motion_rev_per_day: tle.meanMotionRevPerDay,
    eccentricity: tle.eccentricity,
    inclination_deg: tle.inclinationDeg,
    right_ascension_deg: tle.raanDeg,
    argument_of_perigee_deg: tle.argPerigeeDeg,
    mean_anomaly_deg: tle.meanAnomalyDeg,
    bstar: tle.bstar,
    checksum_warning_count: tle.checksumWarnings.length,
  };
}

export const messages = {
  "nmea.read": readNmea,
  "nmea.write_gga": writeGga,
  "rtcm.decode_station": decodeStation,
  "oem.read": readOem,
  "opm.read": readOpm,
  "cdm.read": readCdm,
  "omm.read": readOmm,
  "tle.read": readTle,
};
