import { test } from "node:test";
import assert from "node:assert/strict";

import {
  loadSp3,
  openPreciseInterpolantArtifact,
  preciseInterpolantArtifactChecksum64,
} from "../pkg-node/sidereon.js";
import { coreGoldens, fixture, f64Bits, hexToF64 } from "./helpers.mjs";

const STORE_ALIGNMENT = 4096n;
const alignUp = (value) => ((value + STORE_ALIGNMENT - 1n) / STORE_ALIGNMENT) * STORE_ALIGNMENT;

// The store checksum reads its own header field (bytes 40..48) as zero.
function fnv1a64(bytes, hasHeader = true) {
  let hash = 0xcbf29ce484222325n;
  for (let index = 0; index < bytes.length; index++) {
    const byte = hasHeader && index >= 40 && index < 48 ? 0 : bytes[index];
    hash = ((hash ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return hash;
}

// The product shares one split epoch table across all satellite records.
function checkLayout(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const satCount = view.getUint32(12, true);
  const product = 64 + 96 * satCount;
  const epochs = BigInt(view.getUint32(product, true));
  let offset = BigInt(product + 32);
  for (const field of [8, 16, 24]) {
    assert.equal(view.getBigUint64(product + field, true), offset);
    offset += epochs * 8n;
  }
  assert.equal(view.getBigUint64(24, true), alignUp(offset));
  for (let sat = 0; sat < satCount; sat++) {
    const record = 64 + 96 * sat;
    const positions = BigInt(view.getUint32(record + 4, true));
    const clocks = BigInt(view.getUint32(record + 8, true));
    const accuracy = BigInt(view.getUint32(record + 12, true));
    const start = alignUp(offset);
    assert.equal(view.getBigUint64(record + 64, true), start);
    assert.equal(view.getBigUint64(record + 16, true), start);
    // Orbit indices are u32. Coordinate arrays start on an eight-byte boundary.
    offset = (start + positions * 4n + 7n) & ~7n;
    for (const field of [24, 32, 40]) {
      assert.equal(view.getBigUint64(record + field, true), offset);
      offset += positions * 8n;
    }
    offset += (3n * positions + accuracy) * 16n;
    assert.equal(view.getBigUint64(record + 48, true), offset);
    offset += clocks * 16n;
    assert.equal(view.getBigUint64(record + 56, true), offset);
    offset += accuracy * 24n;
    assert.equal(view.getBigUint64(record + 72, true), offset - start);
  }
  return { satCount, totalLength: offset };
}

// Expected evaluations, length and checksum are the core's own for the same
// product (test/golden-gen `preciseArtifact`).
const golden = coreGoldens().preciseArtifact;

test("precise interpolant artifact bytes open and match SP3 interpolation bits", () => {
  const sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const bytes = sp3.preciseInterpolantArtifactBytes();
  const second = sp3.preciseInterpolantArtifactBytes();
  assert.deepEqual(bytes, second);

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  assert.equal(new TextDecoder().decode(bytes.subarray(0, 8)), "PEMAP001");
  assert.equal(view.getUint16(8, true), golden.version);
  assert.equal(view.getBigUint64(32, true), BigInt(bytes.length));
  const { satCount, totalLength } = checkLayout(bytes);
  assert.equal(totalLength, BigInt(bytes.length));
  assert.equal(bytes.length, golden.byteLength);

  const artifact = openPreciseInterpolantArtifact(bytes);
  assert.equal(artifact.byteLength, bytes.length);
  assert.equal(artifact.satellites.length, satCount);
  assert.equal(artifact.checksum64, fnv1a64(bytes));
  assert.equal(artifact.checksum64, view.getBigUint64(40, true));
  assert.equal(artifact.checksum64, BigInt(golden.checksum64));
  assert.equal(preciseInterpolantArtifactChecksum64(bytes), artifact.checksum64);
  assert.equal(artifact.timeScale, "Gpst");
  assert.deepEqual(artifact.satellites.slice(0, 5), ["G01", "G02", "G03", "G05", "G06"]);

  const epochs = sp3.epochsJ2000Seconds();
  const queries = [epochs[10], 0.5 * (epochs[10] + epochs[11])];
  queries.forEach((query, index) => {
    const expected = golden.g16[index];
    assert.equal(f64Bits(query), BigInt(expected.queryJ2000S));
    const mapped = artifact.evaluate("G16", query);
    const interpolated = sp3.interpolate("G16", Float64Array.of(query));
    const position = expected.positionM.map((value) => BigInt(value));
    assert.deepEqual(Array.from(mapped.positionM, f64Bits), position);
    assert.equal(f64Bits(mapped.clockS), BigInt(expected.clockS));
    assert.deepEqual(Array.from(interpolated.positionM, f64Bits), position);
    assert.equal(f64Bits(interpolated.clockS[0]), BigInt(expected.clockS));
  });
});

test("a version 6 UTC artifact reopens with the parsed SP3 state and clock bits", () => {
  const bytes = fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
  const text = bytes.toString("utf8").replace("%c M  cc GPS", "%c M  cc UTC");
  using sp3 = loadSp3(Buffer.from(text));
  const artifactBytes = sp3.preciseInterpolantArtifactBytes();
  const view = new DataView(
    artifactBytes.buffer,
    artifactBytes.byteOffset,
    artifactBytes.byteLength,
  );
  assert.equal(view.getUint16(8, true), 6);
  using artifact = openPreciseInterpolantArtifact(artifactBytes);
  assert.equal(artifact.timeScale, "Utc");
  const epochs = sp3.epochsJ2000Seconds();
  for (const epoch of [epochs[10], (epochs[10] + epochs[11]) / 2]) {
    using parsed = sp3.interpolate("G16", Float64Array.of(epoch));
    const reopened = artifact.evaluate("G16", epoch);
    assert.deepEqual(
      Array.from(reopened.positionM, f64Bits),
      Array.from(parsed.positionM, f64Bits),
    );
    assert.equal(f64Bits(reopened.clockS), f64Bits(parsed.clockS[0]));
  }
});

test("a UTC product answers a scalar query at a fractional-second epoch on that record", () => {
  // Every epoch moves to 0.12345678 s past its minute. A scalar query equal to
  // one ordinary retained epoch of a UTC product interpolates at that epoch, so
  // each Neville offset is the whole multiple of 900 s it is in the GPS product
  // and the result carries the core bits for the GPS product's node.
  const text = fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3")
    .toString("utf8")
    .replace("%c M  cc GPS", "%c M  cc UTC")
    .replace(/^(\*.*) 0\.00000000$/gm, "$1 0.12345678");
  using sp3 = loadSp3(Buffer.from(text));
  const epochs = sp3.epochsJ2000Seconds();
  assert.notEqual(epochs[10], Math.trunc(epochs[10]));
  const expected = golden.g16[0];
  const position = expected.positionM.map((value) => BigInt(value));
  // The record's Z of -6459.396517 km. 4.3.0 returned -6459772.631243111 m here.
  assert.equal(hexToF64(expected.positionM[2]), -6459396.517000002);

  using parsed = sp3.interpolate("G16", Float64Array.of(epochs[10]));
  assert.deepEqual(Array.from(parsed.positionM, f64Bits), position);
  assert.equal(f64Bits(parsed.clockS[0]), BigInt(expected.clockS));

  using artifact = openPreciseInterpolantArtifact(sp3.preciseInterpolantArtifactBytes());
  const reopened = artifact.evaluate("G16", epochs[10]);
  assert.deepEqual(Array.from(reopened.positionM, f64Bits), position);
  assert.equal(f64Bits(reopened.clockS), BigInt(expected.clockS));
});

function legacyClockArtifact(version) {
  const positionEpochs = Array.from({ length: 11 }, (_, index) => 646233300 + index * 900);
  const clockEpochs = [646236000, 646236900, 646237800, 646239600];
  const clockUs = [136.08157, 136.097132, 136.1127, 136.144855];
  // Sidereon 4.3.0 coefficients for the four-node arc with a missing clock
  // before its last node, in descending powers.
  const coefficients = [
    [0x3d7dbc7e13f1ca83n, 0x3d7dbc7e13f1ca83n, 0xbd8c39fecc15db01n],
    [0xbe3395ed9bab22b4n, 0x3d9049ffe9fe2600n, 0x3e339e129ba021c0n],
    [0x3ef4ffb60f02bc71n, 0x3ef0b2e9aa2d2c97n, 0x3ef5034a517de689n],
    [0x4061029c38b04ab6n, 0x4061031bb4916ca4n, 0x4061039b3d07c84bn],
  ];

  const satelliteIndex = 64;
  const dataOffset = Number(STORE_ALIGNMENT);
  const positionArrayBytes = positionEpochs.length * 8;
  // Version 2 has 16-byte accuracy records. Zero denotes unknown accuracy.
  const accuracyBytes = version === 2 ? (positionEpochs.length * 3 + clockEpochs.length) * 16 : 0;
  const clockNodes = dataOffset + 4 * positionArrayBytes + accuracyBytes;
  const arcIndex = clockNodes + 24 * clockEpochs.length;
  const arcTimes = arcIndex + 64;
  const coefficientStart = arcTimes + 8 * clockEpochs.length;
  const totalLength = coefficientStart + 8 * coefficients.length * coefficients[0].length;
  const bytes = new Uint8Array(totalLength);
  const view = new DataView(bytes.buffer);
  const writeOffset = (at, value) => view.setBigUint64(at, BigInt(value), true);

  bytes.set(new TextEncoder().encode("PEMAP001"));
  view.setUint16(8, version, true);
  bytes[10] = 7; // GPST
  view.setUint32(12, 1, true);
  writeOffset(16, satelliteIndex);
  writeOffset(24, dataOffset);
  writeOffset(32, totalLength);

  bytes.set(["G".charCodeAt(0), 1], satelliteIndex);
  view.setUint32(satelliteIndex + 4, positionEpochs.length, true);
  view.setUint32(satelliteIndex + 8, clockEpochs.length, true);
  view.setUint32(satelliteIndex + 12, 1, true);
  const positions = [
    positionEpochs,
    ...[20000, 14000, 21000].map((km) => positionEpochs.map(() => km)),
  ];
  positions.forEach((column, index) => {
    const offset = dataOffset + index * positionArrayBytes;
    writeOffset(satelliteIndex + 16 + index * 8, offset);
    column.forEach((value, node) => view.setFloat64(offset + node * 8, value, true));
  });
  writeOffset(satelliteIndex + 48, clockNodes);
  writeOffset(satelliteIndex + 56, arcIndex);
  writeOffset(satelliteIndex + 64, dataOffset);
  writeOffset(satelliteIndex + 72, totalLength - dataOffset);

  clockEpochs.forEach((epoch, index) => {
    view.setFloat64(clockNodes + index * 24, epoch, true);
    view.setFloat64(clockNodes + index * 24 + 8, clockUs[index], true);
    view.setFloat64(arcTimes + index * 8, epoch, true);
  });
  view.setUint32(arcIndex, clockEpochs.length, true);
  view.setUint32(arcIndex + 4, coefficients[0].length, true);
  writeOffset(arcIndex + 8, arcTimes);
  coefficients.forEach((column, index) => {
    const offset = coefficientStart + index * 8 * column.length;
    writeOffset(arcIndex + 16 + index * 8, offset);
    column.forEach((bits, interval) => view.setBigUint64(offset + interval * 8, bits, true));
  });

  view.setBigUint64(satelliteIndex + 80, fnv1a64(bytes.subarray(dataOffset), false), true);
  view.setBigUint64(40, fnv1a64(bytes), true);
  return bytes;
}

for (const version of [1, 2]) {
  test(`a version ${version} artifact refits a cubic clock with unequal final intervals`, () => {
    using artifact = openPreciseInterpolantArtifact(legacyClockArtifact(version));
    // SciPy 1.18.0 CubicSpline (not-a-knot), Reference LAPACK 3.12.1.
    for (const [epoch, expectedClockUs] of [
      [646238250, "0x406103dba9fbe76c"],
      [646238700, "0x4061041cdee34fc6"],
      [646239300, "0x4061047578832d5c"],
    ]) {
      assert.equal(
        f64Bits(artifact.evaluate("G01", epoch).clockS),
        f64Bits(hexToF64(expectedClockUs) * 1e-6),
      );
    }
  });
}

test("precise interpolant artifact maps public byte framing and index failures", () => {
  const sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const bytes = sp3.preciseInterpolantArtifactBytes();
  const withChecksum = (mutate) => {
    const changed = Uint8Array.from(bytes);
    mutate(changed, new DataView(changed.buffer));
    const view = new DataView(changed.buffer);
    view.setBigUint64(40, 0n, true);
    view.setBigUint64(40, fnv1a64(changed), true);
    return changed;
  };
  const cases = [
    {
      name: "bad magic",
      bytes: Uint8Array.of(0, 1, 2, 3, 4, 5, 6, 7),
      kind: "BadMagic",
      check: (error) => {
        assert.equal(error.detail.found, "[00, 01, 02, 03, 04, 05, 06, 07]");
        assert.equal(
          error.message,
          "precise interpolant store parse error: missing store magic, found [00, 01, 02, 03, 04, 05, 06, 07]",
        );
      },
    },
    {
      name: "short fixed header",
      bytes: bytes.slice(0, 32),
      kind: "HeaderTruncated",
      check: (error) => {
        assert.equal(error.detail.available, "32");
        assert.equal(
          error.message,
          "precise interpolant store truncated: 32 bytes, shorter than the 64-byte header",
        );
      },
    },
    {
      name: "unsupported version",
      bytes: withChecksum((_changed, view) => view.setUint16(8, 99, true)),
      kind: "UnsupportedVersion",
      check: (error) => {
        assert.equal(error.detail.version, 99);
        assert.equal(error.message, "precise interpolant store version 99 is not supported");
      },
    },
    {
      name: "invalid index offset",
      bytes: withChecksum((_changed, view) => view.setBigUint64(16, 72n, true)),
      kind: "Parse",
      check: (error) => {
        assert.equal(error.detail.reason, "index offset must be 64, got 72");
        assert.equal(
          error.message,
          "precise interpolant store parse error: index offset must be 64, got 72",
        );
      },
    },
    {
      name: "unsupported time scale",
      bytes: withChecksum((changed) => {
        changed[10] = 255;
      }),
      kind: "UnsupportedTimeScale",
      check: (error) => {
        assert.equal(error.detail.tag, 255);
        assert.equal(
          error.message,
          "precise interpolant store time-scale tag 255 is not supported",
        );
      },
    },
    {
      name: "unsupported satellite system",
      bytes: withChecksum((changed) => {
        changed[64] = 255;
      }),
      kind: "UnsupportedSatelliteSystem",
      check: (error) => {
        assert.equal(error.detail.tag, 255);
        assert.equal(
          error.message,
          "precise interpolant store satellite-system tag 255 is not supported",
        );
      },
    },
    {
      name: "trailing bytes",
      bytes: withChecksum((changed, view) => {
        view.setBigUint64(32, BigInt(bytes.length - 1), true);
        changed[changed.length - 1] = 0;
      }),
      kind: "TrailingBytes",
      check: (error) => {
        assert.equal(error.detail.declared, String(bytes.length - 1));
        assert.equal(error.detail.available, String(bytes.length));
        assert.equal(
          error.message,
          `precise interpolant store has trailing bytes: header declares ${bytes.length - 1} bytes but ${bytes.length} are present`,
        );
      },
    },
    {
      name: "satellite range out of bounds",
      bytes: withChecksum((_changed, view) =>
        view.setBigUint64(64 + 72, BigInt(bytes.length), true),
      ),
      kind: "RangeOutOfBounds",
      check: (error) => {
        assert.equal(error.detail.region, "satellite data");
        assert.equal(error.detail.satelliteId, "G01");
        assert.equal(
          error.detail.offset,
          new DataView(bytes.buffer).getBigUint64(64 + 64, true).toString(),
        );
        assert.equal(error.detail.len, String(bytes.length));
        assert.equal(error.detail.available, String(bytes.length));
      },
    },
    {
      name: "satellite payload checksum",
      bytes: withChecksum((changed) => {
        const view = new DataView(changed.buffer);
        const offset = Number(view.getBigUint64(64 + 64, true));
        const length = Number(view.getBigUint64(64 + 72, true));
        changed[offset + length - 1] ^= 1;
      }),
      kind: "SatelliteChecksum",
      check: (error) => {
        assert.equal(error.detail.satelliteId, "G01");
        assert.equal(typeof error.detail.expected, "string");
        assert.equal(typeof error.detail.found, "string");
        assert.match(
          error.message,
          /^precise interpolant satellite G01 checksum expected 0x[0-9a-f]+ but found 0x[0-9a-f]+$/,
        );
      },
    },
  ];

  assert.equal(cases.length, 9);
  for (const entry of cases) {
    assert.throws(
      () => openPreciseInterpolantArtifact(entry.bytes),
      (error) => {
        assert.ok(error instanceof Error, entry.name);
        assert.equal(error.name, entry.kind, entry.name);
        assert.equal(error.kind, entry.kind, entry.name);
        assert.equal(error.detail.name, entry.kind, entry.name);
        entry.check(error);
        return true;
      },
      entry.name,
    );
  }
});

test("precise interpolant artifact rejects corrupt and truncated bytes with typed errors", () => {
  const sp3 = loadSp3(fixture("GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"));
  const bytes = sp3.preciseInterpolantArtifactBytes();
  const hex = (value) => `0x${value.toString(16).padStart(16, "0")}`;

  const corrupt = Uint8Array.from(bytes);
  corrupt[corrupt.length - 1] ^= 0x80;
  assert.throws(
    () => openPreciseInterpolantArtifact(corrupt),
    (error) =>
      error instanceof Error &&
      error.kind === "Checksum" &&
      error.detail.expected === hex(fnv1a64(bytes)) &&
      error.detail.found === hex(fnv1a64(corrupt)),
  );

  // A short store is reported by its declared and present lengths, never as a
  // checksum mismatch.
  assert.throws(
    () => openPreciseInterpolantArtifact(bytes.slice(0, bytes.length - 1)),
    (error) =>
      error instanceof Error &&
      error.kind === "Truncated" &&
      error.detail.declared === String(bytes.length) &&
      error.detail.available === String(bytes.length - 1),
  );
});
