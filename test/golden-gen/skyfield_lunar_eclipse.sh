#!/usr/bin/env bash
# Writes test/fixtures/almanac/lunar_eclipse_2015_de421.spk and
# test/fixtures/skyfield_lunar_eclipse.json under the portable-math shim and
# netlib BLAS, as the core Skyfield events generator runs.
#
#   bash test/golden-gen/skyfield_lunar_eclipse.sh ENGINE_SOURCE SGP4_SOURCE DE421_BSP
#
# ENGINE_SOURCE is a sidereon v4.4.0 source tree, SGP4_SOURCE the sgp4 2.22
# source directory the core generator module imports, and DE421_BSP the JPL
# de421.bsp kernel. python3 must provide Skyfield 1.54, jplephem 2.24,
# threadpoolctl and NumPy 2.5.5 built with FlexiBLAS, scalar kernels and
# -ffp-contract=off.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
engine=$(cd "${1:?sidereon v4.4.0 source tree required}" && pwd)
sgp4_source=$(cd "${2:?sgp4 2.22 source directory required}" && pwd)
kernel=${3:?de421.bsp required}
build=$(mktemp -d)
trap 'rm -rf "$build"' EXIT
python_executable=${PYTHON:-python3}
shim_manifest="$engine/crates/sidereon-core/fixtures-generators/portable-math/Cargo.toml"

cargo build --release --features preload --manifest-path "$shim_manifest" --target-dir "$build/math"
shim="$build/math/release/libgeometry_oracle_math.so"
env LD_PRELOAD="$shim" PYTHONPATH="$sgp4_source" PORTABLE_MATH_LIBRARY="$shim" \
    PORTABLE_MATH_COUNTS_FILE="$build/calls" FLEXIBLAS=netlib \
    "$python_executable" "$here/skyfield_lunar_eclipse.py" "$engine" "$kernel"
