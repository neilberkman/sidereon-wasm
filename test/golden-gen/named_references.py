"""Select cases from the numerical reference fixtures."""

import json
from pathlib import Path
import sys


def vtec_frames(stream):
    frames = {}
    offset = 0
    while offset < len(stream):
        assert stream[offset] == 0xD3
        length = int.from_bytes(stream[offset + 1:offset + 3], "big") & 0x3FF
        stop = offset + length + 6
        body = int.from_bytes(stream[offset + 3:offset + 6], "big")
        number = body >> 12
        if number == 1264 or (number == 4076 and (body >> 1) & 0xFF == 201):
            assert number not in frames
            frames[number] = stream[offset:stop].hex()
        offset = stop
    assert set(frames) == {1264, 4076}
    return frames


def skyfield_passes(inputs, observations):
    windows = []
    for index in (0, 4, 10):
        window = inputs["passes"][index]
        events = observations["passes"][index]["events"]
        passes = []
        for offset in range(0, len(events), 3):
            rise, peak, setting = events[offset:offset + 3]
            assert [rise[1], peak[1], setting[1]] == [0, 1, 2]
            passes.append({
                "rise_us": str(rise[0]),
                "peak_us": str(peak[0]),
                "set_us": str(setting[0]),
                "elevation_bits": "0x" + peak[2],
            })
        windows.append({
            **inputs["satellites"][window["satellite"]],
            "station": inputs["stations"][window["station"]],
            "start_us": str(window["start_unix_us"]),
            "end_us": str(window["end_unix_us"]),
            "mask_deg": window["mask_deg"],
            "passes": passes,
        })
    return windows


def vallado_anomalies(fixtures):
    doc = json.loads((fixtures / "astrodynamics" / "vallado.json").read_text())
    cases = {}
    for method, argument in (("newtonm", "m"), ("newtone", "e0"), ("newtonnu", "nu")):
        rows = [
            row for row in doc[method]
            if row["ecc"] == "3fd999999999999a" and row[argument] in {
                "3fe0000000000000", "3ff0000000000000", "4000000000000000",
            }
        ]
        assert rows
        cases[method] = rows
    return {
        "revision": doc["revision"],
        "python": doc["python_version"],
        "numpy": doc["numpy_version"],
        "portable_math": doc["portable_math_build_flags"],
        "libm": doc["portable_math_shim"]["libm_version"],
        "blas": doc["flexiblas"],
        **cases,
    }


def rtklib_msm4(bands):
    stem = "rtk2go_tiftga_msm3_msm4.rtcm3"
    stream = (bands / stem).read_bytes()
    with (bands / f"{stem}.rtklib.jsonl").open() as src:
        row = next(row for row in map(json.loads, src) if row["type"] == 1094)
    start = row["offset"]
    size = (int.from_bytes(stream[start + 1:start + 3], "big") & 0x3FF) + 6
    return {
        "revision": "75a2e56275485b21a67bd35bc94bbeb8936e1a74",
        "flags": "-O2 -ffp-contract=off -fno-fast-math",
        "libm": "0.2.16",
        "frame": stream[start:start + size].hex(),
        "ranges": {
            obs["sat"]: "0x" + signal["P"]
            for obs in row["obs"] if obs["sat"].startswith("E")
            for signal in obs["sig"] if signal["code"] == "1C" and int(signal["P"], 16)
        },
    }


def main(fixtures):
    cnav = json.loads((fixtures / "orekit_cnav_oracle.json").read_text())
    bands = fixtures / "rtcm" / "families"
    vtec = [json.loads(row) for row in (bands / "bnc_vtec.jsonl").read_text().splitlines()]
    geodesic = (fixtures / "geodesic" / "geographiclib.bits").read_text().splitlines()
    passes = json.loads((fixtures / "skyfield_passes" / "skyfield_passes.json").read_text())
    events = json.loads((fixtures / "skyfield_events.json").read_text())
    direct_and_inverse = {"table-01", "table-02", "table-03", "nearly-antipodal-meridian"}
    print(json.dumps({
        "orekit": {
            "source": cnav["source"],
            "cases": [row for row in cnav["cases"] if row["variant"] == "broadcast"],
        },
        "bnc": {
            "version": "2.13.7",
            "compiler": "GCC 16.2.1",
            "flags": "-std=c++17 -O2 -ffp-contract=off -fno-fast-math",
            "math": "portable libm 0.2.16 and BNC newmat",
            "frames": vtec_frames((bands / "bnc_encoded_ssr.rtcm3").read_bytes()),
            "cases": vtec[:14],
        },
        "geographiclib": {
            "source": [line.removeprefix("# ") for line in geodesic[:3]],
            "cases": [line for line in geodesic if line.startswith(("D ", "I "))
                      and line.split()[1] in direct_and_inverse],
        },
        "skyfield": {
            "source": {key: events[key] for key in (
                "skyfield", "sgp4", "sgp4_flags", "numpy", "numpy_contraction",
                "flexiblas_version", "flexiblas_backend", "libc",
            )},
            "portable_math": {key: events["portable_math_shim"][key] for key in (
                "crate", "libm_version", "source_sha256",
            )},
            "windows": skyfield_passes(passes, events),
        },
        "vallado": vallado_anomalies(fixtures),
        "rtklibMsm4": rtklib_msm4(bands),
    }, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
