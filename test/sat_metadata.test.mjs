import { test } from "node:test";
import assert from "node:assert/strict";

import {
  GnssSystem,
  Instant,
  MetadataEpoch,
  SatelliteMetadata,
  Svn,
  Technique,
  datedRecords,
  diff,
  fromCelestrakJson,
  fromSatMetadataAt,
  isValid,
  mergeSatMetadataAt,
  parseSatMetadata,
  techniqueCode,
  toCsv,
  validate,
} from "../pkg-node/sidereon.js";
import { f64Bits, fixtureJson, fixtureText } from "./helpers.mjs";

const goldens = fixtureJson("v460_goldens.json");

function eqBits(actual, expectedHex, label) {
  assert.equal(f64Bits(actual), BigInt(expectedHex), label);
}

function eqVecBits(actual, expectedHexes, label) {
  assert.equal(actual.length, expectedHexes.length, `${label}: length`);
  for (let i = 0; i < expectedHexes.length; i++) {
    eqBits(actual[i], expectedHexes[i], `${label}[${i}]`);
  }
}

test("Svn, MetadataEpoch, and Technique value types match engine semantics", () => {
  using svn = new Svn(GnssSystem.Gps, 74);
  using svnParsed = Svn.parse("G074");
  using svnOther = Svn.parse("G036");
  assert.equal(svn.system, GnssSystem.Gps);
  assert.equal(svn.number, 74);
  assert.equal(svn.toString(), "G074");
  assert.equal(svn.equals(svnParsed), true);
  assert.equal(svn.compare(svnParsed), 0);
  assert.equal(svnOther.compare(svn), -1);
  assert.equal(svn.compare(svnOther), 1);

  assert.throws(
    () => new Svn(GnssSystem.Sbas, 1),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "INVALID_SVN",
  );
  assert.throws(
    () => new Svn(GnssSystem.Gps, 1000),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "INVALID_SVN",
  );
  assert.throws(
    () => Svn.parse("G74"),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "INVALID_SVN",
  );

  using ep1 = new MetadataEpoch(2019, 294, 0);
  using ep2 = MetadataEpoch.parse("2019:294:00000");
  using ep3 = new MetadataEpoch(2019, 293, 86400);
  assert.equal(ep1.year, 2019);
  assert.equal(ep1.dayOfYear, 294);
  assert.equal(ep1.secondOfDay, 0);
  assert.equal(ep1.toString(), "2019:294:00000");
  assert.deepEqual(ep1.calendarDate(), [2019, 10, 21]);
  assert.equal(ep1.equals(ep2), true);
  assert.equal(ep1.equals(ep3), true);
  assert.equal(ep1.compare(ep3), 0);

  using cal = MetadataEpoch.fromCalendar(2024, 1, 1, 0);
  using utc = cal.toUtcInstant();
  using roundTrip = MetadataEpoch.fromUtcInstant(utc);
  assert.equal(roundTrip.equals(cal), true);
  using midSecond = Instant.fromUtc(2024, 1, 1, 0, 0, 0.75);
  using floored = MetadataEpoch.fromUtcInstant(midSecond);
  assert.equal(floored.equals(cal), true);

  assert.throws(
    () => MetadataEpoch.parse("0000:000:00000"),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "INVALID_EPOCH",
  );
  assert.throws(
    () => MetadataEpoch.fromCalendar(2023, 2, 29, 0),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "INVALID_EPOCH",
  );

  assert.equal(techniqueCode(Technique.Doris), "D");
  assert.equal(techniqueCode(Technique.Slr), "L");
  assert.equal(techniqueCode(Technique.Gnss), "P");
});

test("SatelliteMetadata parses igs_satellite_metadata.snx and matches engine lookups bit-for-bit", () => {
  const ref = goldens.satMetadata;
  const text = fixtureText("sat_metadata/igs_satellite_metadata.snx");
  using meta = SatelliteMetadata.parse(text);
  using meta2 = parseSatMetadata(text);
  assert.equal(meta.equals(meta2), true);

  assert.equal(meta.header.version, ref.headerVersion);
  assert.equal(meta.header.fileAgency, ref.headerFileAgency);
  assert.equal(meta.identifiers.length, ref.counts.identifiers);
  assert.equal(meta.orbitalSlots.length, ref.counts.orbitalSlots);
  assert.equal(meta.prnAssignments.length, ref.counts.prnAssignments);
  assert.equal(meta.frequencyChannels.length, ref.counts.frequencyChannels);
  assert.equal(meta.masses.length, ref.counts.masses);
  assert.equal(meta.centersOfMass.length, ref.counts.centersOfMass);
  assert.equal(meta.eccentricities.length, ref.counts.eccentricities);
  assert.equal(meta.transmitPowers.length, ref.counts.transmitPowers);
  assert.equal(meta.otherBlocks.length, ref.counts.otherBlocks);

  using epoch2024 = MetadataEpoch.fromCalendar(2024, 1, 1, 0);
  using epoch2019 = new MetadataEpoch(2019, 1, 0);
  using epoch2020 = new MetadataEpoch(2020, 1, 0);
  assert.equal(meta.satellitesAt(epoch2024).length, ref.counts.satellitesAt2024);

  using svnG04 = meta.svnAt("G04", epoch2024);
  assert.notEqual(svnG04, undefined);
  assert.equal(svnG04.toString(), ref.g04At2024.svn);
  assert.equal(meta.prnAt(svnG04, epoch2024), "G04");
  assert.equal(meta.noradId(svnG04), ref.g04At2024.noradId);
  assert.equal(meta.cosparId(svnG04), ref.g04At2024.cosparId);
  assert.equal(meta.block(svnG04), ref.g04At2024.block);
  assert.equal(meta.identifier(svnG04)?.noradId, ref.g04At2024.noradId);

  using byNorad = meta.svnForNoradId(ref.g04At2024.noradId);
  using byCospar = meta.svnForCosparId(ref.g04At2024.cosparId);
  assert.equal(byNorad?.equals(svnG04), true);
  assert.equal(byCospar?.equals(svnG04), true);

  using launch = meta.launchDate(svnG04);
  assert.equal(launch?.toString() ?? null, ref.g04At2024.launchDate);
  using decommG04 = meta.decommissionEpoch(svnG04);
  assert.equal(decommG04?.toString() ?? null, ref.g04At2024.decommissionEpoch);

  using svnG036 = Svn.parse("G036");
  using decommG036 = meta.decommissionEpoch(svnG036);
  assert.equal(decommG036?.toString() ?? null, ref.g036Decommission);

  const idG04 = meta.identityForPrnAt("G04", epoch2024);
  const idG04Direct = meta.identityAt(svnG04, epoch2024);
  assert.deepEqual(idG04, idG04Direct);
  assert.equal(idG04.svn, ref.g04At2024.svn);
  assert.equal(idG04.noradId, ref.g04At2024.noradId);
  assert.equal(idG04.cosparId, ref.g04At2024.cosparId);
  assert.equal(idG04.block, ref.g04At2024.block);
  assert.equal(idG04.launchDate, ref.g04At2024.launchDate);
  assert.equal(idG04.decommissionEpoch, ref.g04At2024.decommissionEpoch);
  eqBits(idG04.massKg, ref.g04At2024.massKg, "idG04.massKg");
  eqBits(meta.massKgAt(svnG04, epoch2024), ref.g04At2024.massKg, "massKgAt");
  assert.equal(idG04.txPowerW, ref.g04At2024.txPowerW);
  assert.equal(meta.txPowerWAt(svnG04, epoch2024), ref.g04At2024.txPowerW);

  const slotG04 = meta.orbitalSlotAt(svnG04, epoch2024);
  assert.equal(slotG04.plane, ref.g04At2024.plane);
  assert.equal(slotG04.slot, ref.g04At2024.slot);
  eqVecBits(meta.centerOfMassAt(svnG04, epoch2024), ref.g04At2024.centerOfMassM, "centerOfMassAt");

  using validity = meta.prnValidityAt("G04", epoch2024);
  assert.notEqual(validity, undefined);
  assert.equal(validity.contains(epoch2024), true);
  assert.equal(validity.contains(epoch2019), false);

  assert.equal(meta.prnHistory("G04").length, ref.g04At2024.historyCount);
  const eccs = meta.eccentricitiesOf(svnG04);
  assert.equal(eccs.length, ref.g04At2024.eccentricityCount);
  eqVecBits(eccs[0].positionM, ref.g04At2024.firstEccPosM, "firstEccPosM");

  const reassignments = meta.prnReassignments(epoch2019, epoch2020);
  assert.equal(reassignments.length, ref.reassignments2019Count);
  assert.deepEqual(reassignments[0], ref.reassignments2019First);

  using svnR01 = meta.svnAt("R01", epoch2024);
  assert.equal(svnR01?.toString(), ref.r01At2024.svn);
  assert.equal(meta.frequencyChannelAt(svnR01, epoch2024), ref.r01At2024.channel);

  assert.throws(
    () => SatelliteMetadata.parse("not a sinex file\n"),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "MISSING_HEADER",
  );
  assert.throws(
    () =>
      SatelliteMetadata.parse(
        "%=SNX 2.02 DLR 26:345:52596 DLR 78:053:00000 00:000:00000 P 00000 0\n",
      ),
    (err) => err.name === "SatMetadataError" && err.detail.kind === "MISSING_FOOTER",
  );
});

test("SatelliteMetadata.svnForNoradId rejects non-finite, negative, fractional, and out-of-range inputs", () => {
  const ref = goldens.satMetadata;
  using meta = SatelliteMetadata.parse(fixtureText("sat_metadata/igs_satellite_metadata.snx"));
  const validNorad = ref.g04At2024.noradId;

  assert.equal(meta.svnForNoradId(0), undefined);
  assert.equal(meta.svnForNoradId(2 ** 32 - 1), undefined);

  for (const bad of [
    Number.NaN,
    Number.POSITIVE_INFINITY,
    Number.NEGATIVE_INFINITY,
    -1,
    validNorad + 0.9,
    validNorad + 2 ** 32,
    2 ** 32,
  ]) {
    assert.throws(() => meta.svnForNoradId(bad), RangeError);
  }
});

test("constellation fromSatMetadataAt, mergeSatMetadataAt, and datedRecords match engine", () => {
  const ref = goldens.satMetadata.constellation;
  using meta = SatelliteMetadata.parse(fixtureText("sat_metadata/igs_satellite_metadata.snx"));
  using epoch2024 = MetadataEpoch.fromCalendar(2024, 1, 1, 0);

  const gpsCatalog = fromSatMetadataAt(GnssSystem.Gps, meta, epoch2024);
  const gpsCatalogByStr = fromSatMetadataAt("gps", meta, epoch2024);
  assert.deepEqual(gpsCatalog, gpsCatalogByStr);
  assert.equal(gpsCatalog.epoch, "2024:001:00000");
  assert.equal(gpsCatalog.records.length, ref.gpsCount);
  assert.deepEqual(gpsCatalog.withoutNoradId, ref.gpsWithoutNorad);
  assert.equal(gpsCatalog.records[0].record.sp3Id, ref.gpsFirstSp3Id);
  assert.equal(gpsCatalog.records[0].record.svn, ref.gpsFirstSvn);
  assert.equal(gpsCatalog.records[0].record.noradId, ref.gpsFirstNorad);

  const gloCatalog = fromSatMetadataAt(GnssSystem.Glonass, meta, epoch2024);
  assert.equal(gloCatalog.records.length, ref.gloCount);
  const gloPlain = datedRecords(gloCatalog.records);
  assert.equal(gloPlain.length, ref.gloPlainCount);
  const outOfBand = gloCatalog.records.filter(
    (r) => r.metadata?.frequencyChannel !== null && r.record.fdmaChannel === null,
  ).length;
  assert.equal(outOfBand, ref.gloOutOfBandChannels);

  // Plain records from datedRecords interoperate with validate, diff, and toCsv.
  assert.equal(isValid(validate(gloPlain)), true);
  assert.equal(diff(gloPlain, gloPlain).added.length, 0);
  assert.equal(toCsv(gloPlain).startsWith("prn,norad_cat_id,active,sp3_id\n"), true);

  const celestrak = fromCelestrakJson(fixtureText("constellation/gps_ops_sample.json"));
  const overlaid = mergeSatMetadataAt(celestrak, meta, epoch2024);
  const overlaidPlain = datedRecords(overlaid);
  assert.equal(overlaid.length, ref.overlaidCount);
  assert.equal(overlaidPlain.length, ref.overlaidPlainCount);
  assert.equal(overlaid.filter((r) => r.metadata !== null).length, ref.overlaidMatched);
  assert.equal(overlaid.filter((r) => r.metadataConflict !== null).length, ref.overlaidConflicts);
  assert.equal(overlaidPlain[0].sp3Id, ref.overlaidFirstRecordSp3);
  assert.equal(overlaidPlain[0].svn, ref.overlaidFirstRecordSvn);
});
