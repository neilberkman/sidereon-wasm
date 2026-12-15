"""SciPy CubicSpline clocks for a cubic-clock source built from extracted SP3 samples.

The samples are the ones `sp3PreciseEphemerisSamples` extracts from
`test/fixtures/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3`, with the G16 clock at
epoch index 12 removed. A cubic-clock sample source evaluates
`scipy.interpolate.CubicSpline(x, y)` (not-a-knot, extrapolating) on each clock
arc between clock events. `x` holds the whole J2000 seconds of the samples that
carry a clock, and `y` their clocks in microseconds, `clockS / 1e-6`. The parsed
`clockS` is the record's microsecond value times 1e-6, so
`y = (clock_us * 1e-6) / 1e-6`, as the core clock-spline generator forms its
sample nodes. The product has no clock events, so G16 has one arc.

Each expected value is the SciPy result in microseconds, as IEEE-754 bits.
The reference runs with the contraction-off SciPy `_ppoly` evaluator and netlib
Reference BLAS/LAPACK 3.12.1 that the core clock-spline generator builds:

    bash test/golden-gen/scipy_cubic_clock_samples.sh ENGINE_SOURCE SCIPY_ARCHIVE LAPACK_ARCHIVE
"""

import json
from pathlib import Path
import sys

SATELLITE = "G16"
REMOVED_CLOCK_EPOCH = 12
# (epoch index, seconds after that epoch). The first query lies in the interval
# whose later end lost its clock; the second has clocks at both ends.
QUERIES = [(11, 450), (40, 300)]
FIXTURES = Path(__file__).resolve().parent.parent / "fixtures"
PRODUCT = FIXTURES / "GRG0MGXFIN_20201760000_01D_15M_ORB.SP3"


def product_nodes(text, reference):
    """Whole J2000 seconds of every epoch, and the G16 clock text per epoch."""
    from datetime import datetime

    lines = text.splitlines()
    # The first %c line names the time system.
    system = next(line for line in lines if line.startswith("%c "))[9:12]
    if system != "GPS":
        raise RuntimeError(f"expected a GPS time product, found {system!r}")
    epochs, clocks = [], {}
    for line in lines:
        if line.startswith("*  "):
            fields = line[2:].split()
            year, month, day, hour, minute = (int(value) for value in fields[:5])
            if float(fields[5]) != 0.0:
                raise RuntimeError(f"expected whole-second epochs, found {line!r}")
            epochs.append(float(reference.j2000_seconds(datetime(year, month, day, hour, minute))))
        elif line.startswith("P" + SATELLITE):
            clocks[len(epochs) - 1] = line[46:60].strip()
    return epochs, clocks


def main():
    engine, output, evaluator, flags = sys.argv[1:]
    sys.path.insert(0, str(Path(engine) / "crates" / "sidereon-core" / "fixtures-generators"))
    import generate_sp3_clock_spline as reference
    import numpy as np
    import scipy
    from scipy.interpolate import _ppoly
    from scipy.linalg import lapack

    if Path(_ppoly.__file__).resolve() != Path(evaluator).resolve():
        raise RuntimeError("contraction-off SciPy evaluator is required")
    if "-ffp-contract=off" not in flags.split():
        raise RuntimeError("contraction-off compiler flags are required")
    lapack_version = ".".join(str(part) for part in lapack.ilaver())
    # The v3.12.1 source release returns 3.12.0 from ILAVER.
    if lapack_version != "3.12.0":
        raise RuntimeError(f"Reference LAPACK 3.12.1 is required, found ILAVER {lapack_version}")
    if scipy.__version__ != "1.18.0":
        raise RuntimeError(f"SciPy 1.18.0 is required, found {scipy.__version__}")

    epochs, clocks = product_nodes(PRODUCT.read_text(), reference)
    if sorted(clocks) != list(range(len(epochs))):
        raise RuntimeError(f"{SATELLITE} must have a clock at every epoch")
    if any(value.startswith("999999") for value in clocks.values()):
        raise RuntimeError(f"{SATELLITE} must have no missing clock values")
    arc = [index for index in range(len(epochs)) if index != REMOVED_CLOCK_EPOCH]
    x = [epochs[index] for index in arc]
    y = [(float(clocks[index]) * 1.0e-6) / 1.0e-6 for index in arc]
    queries = [epochs[index] + offset for index, offset in QUERIES]
    for query in queries:
        if not x[0] <= query <= x[-1]:
            raise RuntimeError(f"query {query} lies outside the clock arc")

    document = json.dumps(
        {
            "scipy": scipy.__version__,
            "numpy": np.__version__,
            "lapack": "3.12.1",
            "evaluator_flags": flags,
            "product": PRODUCT.name,
            "satellite": SATELLITE,
            "removed_clock_epoch_index": REMOVED_CLOCK_EPOCH,
            "x_j2000_s": x,
            "clock_us_bits": [reference.to_bits(value) for value in y],
            "queries": [
                {"t_j2000_s": query, "clock_us_bits": bits}
                for query, bits in zip(queries, reference.spline_values(x, y, queries))
            ],
        },
        indent=2,
    )
    Path(output).write_text(document + "\n")


if __name__ == "__main__":
    main()
