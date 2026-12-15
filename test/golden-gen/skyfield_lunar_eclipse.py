"""Skyfield 1.54 reference for the grazing total lunar eclipse of 2015-04-04.

Writes `test/fixtures/almanac/lunar_eclipse_2015_de421.spk`, a DE421 excerpt
for March and April 2015, and `test/fixtures/skyfield_lunar_eclipse.json`.

The excerpt is the `jplephem excerpt` command of the core almanac fixture's
`rebuild_excerpt`, with its targets and other dates. The script first runs
`rebuild_excerpt` itself and requires it to reproduce the committed
`almanac_de421.spk` byte for byte.

The search is `eclipselib.lunar_eclipses` with the step and `find_maxima`
tolerance the test passes to `lunarSolarEclipsesSpk`, replaced as the core
Skyfield events generator replaces them. For each eclipse the fixture holds the UTC microsecond of the maximum, its
code, the umbral and penumbral magnitudes, the Moon's apparent ecliptic latitude
at the TT of the maximum, and the distance of the closest approach from each of
the three contacts in Moon diameters. Skyfield runs under the portable-math
shim with netlib BLAS, configured as the core Skyfield events generator
configures it:

    bash test/golden-gen/skyfield_lunar_eclipse.sh ENGINE_SOURCE SGP4_SOURCE DE421_BSP
"""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

DE421_SHA256 = "a20a7139da04cbc462454634918e9a9ca69127044e2cc9d4f9c16e238d2deedc"
EXCERPT_DATES = ("2015/03/01", "2015/05/01")
WINDOW = ((2015, 3, 25), (2015, 4, 15))
STEP_SECONDS = 21600.0
TOLERANCE_SECONDS = 1.0
FIXTURES = Path(__file__).resolve().parent.parent / "fixtures"
EXCERPT = FIXTURES / "almanac" / "lunar_eclipse_2015_de421.spk"
OUTPUT = FIXTURES / "skyfield_lunar_eclipse.json"


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def build_excerpt(almanac, kernel):
    with tempfile.TemporaryDirectory() as scratch:
        committed = almanac.OUTPUT
        almanac.OUTPUT = Path(scratch) / committed.name
        try:
            almanac.rebuild_excerpt(kernel)
            if sha256(almanac.OUTPUT) != sha256(committed):
                raise RuntimeError("rebuild_excerpt does not reproduce almanac_de421.spk")
        finally:
            almanac.OUTPUT = committed
    subprocess.run(
        [
            sys.executable,
            "-m",
            "jplephem",
            "excerpt",
            "--targets",
            almanac.TARGETS,
            *EXCERPT_DATES,
            str(kernel),
            str(EXCERPT),
        ],
        check=True,
    )
    return committed


def main():
    engine = Path(sys.argv[1]).resolve()
    kernel = Path(sys.argv[2]).resolve()
    core = engine / "crates" / "sidereon-core"
    sys.path.insert(0, str(core / "fixtures-generators"))
    sys.path.insert(0, str(core / "tests" / "fixtures" / "almanac"))
    import gen_almanac_golden as almanac
    import generate_skyfield_events as reference
    from skyfield import eclipselib
    from skyfield.api import load
    from skyfield.constants import DAY_S
    from skyfield.framelib import ecliptic_frame
    from skyfield.jpllib import SpiceKernel

    if sha256(kernel) != DE421_SHA256:
        raise RuntimeError("de421.bsp does not match its published SHA256")
    committed = build_excerpt(almanac, kernel)

    assert reference.skyfield.__version__ == "1.54"
    assert reference.np.__version__ == "2.5.5"
    assert reference.jplephem.__version__ == "2.24"
    kernels = reference.numerical_kernels()
    reference.configure_skyfield()
    ts = load.timescale(builtin=True)
    eph = SpiceKernel(str(EXCERPT))
    earth, moon = eph["earth"], eph["moon"]
    start, end = ts.utc(*WINDOW[0]), ts.utc(*WINDOW[1])

    search = eclipselib.find_maxima

    def find_maxima(t0, t1, f, num):
        f.step_days = STEP_SECONDS / DAY_S
        return search(t0, t1, f, TOLERANCE_SECONDS / DAY_S, num)

    eclipselib.find_maxima = find_maxima
    try:
        times, codes, details = eclipselib.lunar_eclipses(start, end, eph)
    finally:
        eclipselib.find_maxima = search

    eclipses = []
    for i, code in enumerate(codes):
        t = ts.tt_jd(times.tt[i])
        latitude = earth.at(t).observe(moon).apparent().frame_latlon(ecliptic_frame)[0]
        approach = details["closest_approach_radians"][i]
        radius = details["moon_radius_radians"][i]
        umbra = details["umbra_radius_radians"][i]
        penumbra = details["penumbra_radius_radians"][i]
        eclipses.append({
            "unix_us": str(reference.unix_us(t)),
            "tt_bits": "0x" + reference.bits(times.tt[i]),
            "code": int(code),
            "umbral_magnitude_bits": "0x" + reference.bits(details["umbral_magnitude"][i]),
            "penumbral_magnitude_bits": "0x" + reference.bits(details["penumbral_magnitude"][i]),
            "moon_latitude_deg_bits": "0x" + reference.bits(latitude.degrees),
            # Distance of the closest approach from the total, partial and
            # penumbral contacts, in Moon diameters.
            "contact_margins": [
                float(abs(approach + radius - umbra) / (2 * radius)),
                float(abs(approach - radius - umbra) / (2 * radius)),
                float(abs(approach - radius - penumbra) / (2 * radius)),
            ],
        })

    provenance = reference.portable_math_provenance()
    if not provenance["libc"].strip():
        del provenance["libc"]
    document = {
        "skyfield": reference.skyfield.__version__,
        "jplephem": reference.jplephem.__version__,
        "numpy": reference.np.__version__,
        **kernels,
        **provenance,
        "de421_sha256": DE421_SHA256,
        "excerpt": {
            "targets": almanac.TARGETS,
            "dates": list(EXCERPT_DATES),
            "sha256": sha256(EXCERPT),
            "reproduces": {committed.name: sha256(committed)},
        },
        "window_unix_us": [str(reference.unix_us(start)), str(reference.unix_us(end))],
        "step_seconds": STEP_SECONDS,
        "tolerance_seconds": TOLERANCE_SECONDS,
        "eclipses": eclipses,
    }
    OUTPUT.write_text(json.dumps(document, indent=2) + "\n")


if __name__ == "__main__":
    main()
