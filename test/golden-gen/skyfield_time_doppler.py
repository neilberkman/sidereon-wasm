"""Skyfield 1.54 split time and topocentric Doppler reference values."""

from datetime import timedelta
import json
from pathlib import Path
import sys


def main(core):
    sys.path.insert(0, str(core / "fixtures-generators"))
    import generate_skyfield_events as reference
    from skyfield.constants import DAY_S

    assert reference.skyfield.__version__ == "1.54"
    assert reference.np.__version__ == "2.5.5"
    kernels = reference.numerical_kernels()
    reference.configure_skyfield()
    timescale, ut1_table = reference.embedded_ut1_timescale()
    frames = Path(__file__).resolve().parent.parent / "fixtures" / "frames_time.json"
    delta_t = []
    for row in json.loads(frames.read_text())["epochs"]:
        micros = row["unix_micros"]
        at = reference.epoch(timescale, micros)
        # Subtract the two clock readings as dates on a common scale.
        tt = timescale.tt_jd(at.whole, at.tt_fraction)
        ut1 = timescale.tt_jd(at.whole, at.ut1_fraction)
        delta_t.append({
            "unix_us": micros,
            "tt_minus_ut1_s": "0x" + reference.bits((tt - ut1) * DAY_S),
        })

    doppler = []
    for row in reference.doppler_rows(timescale):
        utc = reference.EPOCH + timedelta(microseconds=row["unix_us"])
        doppler.append({
            "utc": [utc.year, utc.month, utc.day, utc.hour, utc.minute,
                    utc.second + utc.microsecond / 1_000_000],
            **{
                key: ["0x" + value for value in values]
                if isinstance(values, list) else "0x" + values
                for key, values in row.items() if key != "unix_us"
            },
        })
    print(json.dumps({
        "skyfield": reference.skyfield.__version__,
        "numpy": reference.np.__version__,
        **kernels,
        **reference.portable_math_provenance(),
        "ut1_table": ut1_table,
        "delta_t": delta_t,
        "doppler": doppler,
    }, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
