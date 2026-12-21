//! Small marshalling helpers shared by the astro/frames/events bindings.
//!
//! The numpy-shaped batch APIs in the Python binding cross to JS as flat
//! `Float64Array`s: an `(n, 3)` matrix is a length-`3n` row-major array, a `(3,)`
//! vector is length 3, and a `(3, 3)` / `(2, 2)` matrix is a flat length-9 / 4
//! row-major array. These helpers validate and reshape those buffers and surface
//! the same shape/finite rejections the Python layer raises, as JS `TypeError` /
//! `RangeError`.

use wasm_bindgen::prelude::*;

use sidereon::passes::UtcInstant;
use sidereon_core::astro::covariance::{Covariance6, Covariance6Error};
use sidereon_core::astro::sgp4::JulianDate as Sgp4JulianDate;
use sidereon_core::astro::time::{JulianDateSplit, TimeScales};

use crate::error::{range_error, type_error};

const UNIX_EPOCH_JD_WHOLE: i128 = 2_440_587;
const UNIX_EPOCH_JD_FRACTION: f64 = 0.5;
const MICROSECONDS_PER_DAY_I64: i64 = 86_400_000_000;

/// Carry whole days from `fraction` (and any fractional part of `whole`) into
/// `jd_whole` without recombining into a single `f64`.
///
/// Matches the engine's split-Julian-date carry arithmetic: when `fraction`
/// leaves `[0, 1)` (for example `TimeScales.ttFraction` / `tdbFraction`
/// exceeding `1.0` during 11:58:51-11:59:22 UTC each day), the whole-day carry
/// is folded into `jd_whole` and the residual stays in `[0, 1)`. Non-finite or
/// unrepresentable inputs are returned unchanged so the engine's own validator
/// produces its typed error.
pub fn carry_split_jd(whole: f64, fraction: f64) -> JulianDateSplit {
    if !whole.is_finite() || !fraction.is_finite() {
        return JulianDateSplit {
            jd_whole: whole,
            fraction,
        };
    }
    if whole.fract() == 0.0 && (0.0..1.0).contains(&fraction) {
        return JulianDateSplit {
            jd_whole: whole,
            fraction,
        };
    }
    let whole_int = whole.floor();
    let whole_frac = whole - whole_int;
    let rem = whole_frac + fraction;
    let carry = rem.floor();
    let mut jd_whole = whole_int + carry;
    if !jd_whole.is_finite() || (jd_whole - whole_int) != carry || (jd_whole - carry) != whole_int {
        return JulianDateSplit {
            jd_whole: whole,
            fraction,
        };
    }
    let mut frac = rem - carry;
    if frac >= 1.0 {
        let next = jd_whole + 1.0;
        if !next.is_finite() || (next - jd_whole) != 1.0 {
            return JulianDateSplit {
                jd_whole: whole,
                fraction,
            };
        }
        jd_whole = next;
        frac -= 1.0;
    } else if frac < 0.0 {
        let prev = jd_whole - 1.0;
        if !prev.is_finite() || (jd_whole - prev) != 1.0 {
            return JulianDateSplit {
                jd_whole: whole,
                fraction,
            };
        }
        jd_whole = prev;
        frac += 1.0;
    }
    JulianDateSplit {
        jd_whole: jd_whole + 0.0,
        fraction: frac + 0.0,
    }
}

/// Convert a Unix-microsecond UTC timestamp into an SGP4 split Julian date
/// `(whole, fraction)` with `fraction` in `[0, 1)`, carrying whole days in
/// integer arithmetic so sub-second precision is never lost through a single
/// `f64` sum.
pub fn unix_us_to_sgp4_jd(epoch_unix_us: i64) -> Sgp4JulianDate {
    let days = i128::from(epoch_unix_us.div_euclid(MICROSECONDS_PER_DAY_I64));
    let rem = epoch_unix_us.rem_euclid(MICROSECONDS_PER_DAY_I64);
    let mut whole = UNIX_EPOCH_JD_WHOLE + days;
    let mut fraction = UNIX_EPOCH_JD_FRACTION + rem as f64 / MICROSECONDS_PER_DAY_I64 as f64;
    if fraction >= 1.0 {
        whole += 1;
        fraction -= 1.0;
    }
    Sgp4JulianDate(whole as f64, fraction)
}

/// Build TEME instants from unix-microsecond epochs (a `BigInt64Array`).
pub fn instants(epochs_unix_us: &[i64]) -> Vec<UtcInstant> {
    epochs_unix_us
        .iter()
        .map(|&us| UtcInstant::from_unix_microseconds(us))
        .collect()
}

const MIN_CIVIL_UTC_UNIX_US: i64 = -62_167_219_200_000_000;
const MAX_CIVIL_UTC_UNIX_US: i64 = 253_402_300_799_999_999;

/// Build an instant that is safe to pass to the civil-UTC time-scale pipeline.
///
/// `UtcInstant` itself deliberately accepts every `i64`; the civil conversion
/// used by astronomy routines is defined only for years 0 through 9999.
pub fn utc_instant(name: &str, unix_us: i64) -> Result<UtcInstant, JsValue> {
    if !(MIN_CIVIL_UTC_UNIX_US..=MAX_CIVIL_UTC_UNIX_US).contains(&unix_us) {
        return Err(range_error(&format!(
            "{name} must represent a UTC civil year from 0 through 9999"
        )));
    }
    Ok(UtcInstant::from_unix_microseconds(unix_us))
}

/// Build checked instants for a batch that enters the civil-UTC pipeline.
pub fn utc_instants(name: &str, epochs_unix_us: &[i64]) -> Result<Vec<UtcInstant>, JsValue> {
    epochs_unix_us
        .iter()
        .enumerate()
        .map(|(index, &us)| utc_instant(&format!("{name}[{index}]"), us))
        .collect()
}

/// Resolve civil time scales only after validating the supported UTC range.
pub fn utc_time_scales(name: &str, unix_us: i64) -> Result<TimeScales, JsValue> {
    utc_instant(name, unix_us)?
        .try_time_scales()
        .ok_or_else(|| {
            range_error(&format!(
                "{name} must represent a UTC civil year from 0 through 9999"
            ))
        })
}

/// Read a length-3 vector, rejecting a wrong length (`TypeError`).
pub fn vec3(name: &str, values: &[f64]) -> Result<[f64; 3], JsValue> {
    if values.len() != 3 {
        return Err(type_error(&format!(
            "{name} must have length 3, got {}",
            values.len()
        )));
    }
    Ok([values[0], values[1], values[2]])
}

/// Read a length-3 vector and require every element finite (`RangeError`).
pub fn vec3_finite(name: &str, values: &[f64]) -> Result<[f64; 3], JsValue> {
    let v = vec3(name, values)?;
    for (i, x) in v.iter().enumerate() {
        if !x.is_finite() {
            return Err(range_error(&format!("{name}[{i}] must be a finite number")));
        }
    }
    Ok(v)
}

/// Reshape a flat row-major `(n, 3)` buffer into rows, rejecting a length that is
/// not a multiple of 3 (`TypeError`) and, when `require_finite`, any non-finite
/// element (`RangeError`).
pub fn rows3(name: &str, values: &[f64], require_finite: bool) -> Result<Vec<[f64; 3]>, JsValue> {
    if !values.len().is_multiple_of(3) {
        return Err(type_error(&format!(
            "{name} length ({}) must be a multiple of 3 (flat row-major n-by-3)",
            values.len()
        )));
    }
    let mut rows = Vec::with_capacity(values.len() / 3);
    for chunk in values.as_chunks::<3>().0 {
        if require_finite && chunk.iter().any(|x| !x.is_finite()) {
            return Err(range_error(&format!(
                "{name} must contain only finite values"
            )));
        }
        rows.push([chunk[0], chunk[1], chunk[2]]);
    }
    Ok(rows)
}

/// Require a non-empty flat batch (`TypeError`).
pub fn reject_empty(name: &str, rows: &[[f64; 3]]) -> Result<(), JsValue> {
    if rows.is_empty() {
        return Err(type_error(&format!("{name} must not be empty")));
    }
    Ok(())
}

/// Require two batches share the same row count (`TypeError`).
pub fn same_len(a_name: &str, a: usize, b_name: &str, b: usize) -> Result<(), JsValue> {
    if a != b {
        return Err(type_error(&format!(
            "{a_name} ({a}) and {b_name} ({b}) must have the same length"
        )));
    }
    Ok(())
}

/// Flatten rows into a row-major `Float64Array`.
pub fn flat3(rows: &[[f64; 3]]) -> Vec<f64> {
    let mut out = Vec::with_capacity(rows.len() * 3);
    for r in rows {
        out.extend_from_slice(r);
    }
    out
}

/// Flatten a 3x3 matrix into a length-9 row-major `Float64Array`.
pub fn mat3_flat(m: &[[f64; 3]; 3]) -> Vec<f64> {
    let mut out = Vec::with_capacity(9);
    for row in m {
        out.extend_from_slice(row);
    }
    out
}

/// Read a length-9 row-major buffer as a 3x3 matrix (`TypeError` on bad length).
pub fn mat3_from_flat(name: &str, values: &[f64]) -> Result<[[f64; 3]; 3], JsValue> {
    if values.len() != 9 {
        return Err(type_error(&format!(
            "{name} must have length 9 (flat row-major 3-by-3), got {}",
            values.len()
        )));
    }
    Ok([
        [values[0], values[1], values[2]],
        [values[3], values[4], values[5]],
        [values[6], values[7], values[8]],
    ])
}

/// Flatten a 2x2 matrix into a length-4 row-major `Float64Array`.
pub fn mat2_flat(m: &[[f64; 2]; 2]) -> Vec<f64> {
    vec![m[0][0], m[0][1], m[1][0], m[1][1]]
}

/// Flatten a typed 6x6 state covariance into a length-36 row-major
/// `Float64Array`, the shape the CCSDS OEM/OPM covariance getters cross on.
pub fn covariance6_flat(cov: &Covariance6) -> Vec<f64> {
    let mut out = Vec::with_capacity(36);
    for row in cov.as_matrix() {
        out.extend_from_slice(row);
    }
    out
}

/// Read a length-36 row-major buffer as a validated 6x6 state covariance.
/// Rejects a wrong length (`TypeError`) and a non-finite, asymmetric, or
/// non-positive-semidefinite matrix (`RangeError`).
pub fn covariance6_from_flat(name: &str, values: &[f64]) -> Result<Covariance6, JsValue> {
    if values.len() != 36 {
        return Err(type_error(&format!(
            "{name} must have length 36 (flat row-major 6-by-6), got {}",
            values.len()
        )));
    }
    let mut matrix = [[0.0_f64; 6]; 6];
    for (i, row) in matrix.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = values[i * 6 + j];
        }
    }
    Covariance6::try_from_matrix(matrix).map_err(|e| covariance6_error(name, e))
}

/// Map a core 6x6 covariance failure to the binding's numeric-input error.
pub fn covariance6_error(name: &str, error: Covariance6Error) -> JsValue {
    range_error(&format!("{name} {}", covariance6_error_message(error)))
}

fn covariance6_error_message(error: Covariance6Error) -> &'static str {
    match error {
        Covariance6Error::NonFinite => "must contain only finite values",
        Covariance6Error::Asymmetric => "must be symmetric",
        Covariance6Error::NotPositiveSemidefinite => "must be positive semidefinite",
        Covariance6Error::NotFactorizable => "must be factorizable",
        Covariance6Error::InvalidInterpolationParameter => {
            "must use an interpolation parameter on [0, 1]"
        }
    }
}

/// Read the 21 lower-triangle values of a 6x6 covariance as a CCSDS message
/// holds them (`CX_X`, `CY_X`, `CY_Y`, `CZ_X`, ... row by row), from either the
/// 21 values themselves or a length-36 row-major matrix. A full matrix whose
/// mirrored entries differ in any bit is refused as a `RangeError`, since only
/// one of the two values could be kept. No definiteness check is applied: the
/// message keeps the values as stated.
pub fn lower_triangle21_from_input(name: &str, values: &[f64]) -> Result<[f64; 21], JsValue> {
    match values.len() {
        21 => {
            let mut out = [0.0_f64; 21];
            out.copy_from_slice(values);
            Ok(out)
        }
        36 => {
            let mut out = [0.0_f64; 21];
            let mut index = 0;
            for i in 0..6 {
                for j in 0..=i {
                    let lower = values[i * 6 + j];
                    let upper = values[j * 6 + i];
                    if lower.to_bits() != upper.to_bits() {
                        return Err(range_error(&format!(
                            "{name} must be symmetric: entries ({i}, {j}) and ({j}, {i}) differ"
                        )));
                    }
                    out[index] = lower;
                    index += 1;
                }
            }
            Ok(out)
        }
        other => Err(type_error(&format!(
            "{name} must have length 21 (lower triangle) or 36 (flat row-major 6-by-6), got {other}"
        ))),
    }
}

/// Expand 21 lower-triangle values into a length-36 row-major symmetric
/// matrix, without validation.
pub fn lower_triangle21_to_full(values: &[f64; 21]) -> Vec<f64> {
    let mut out = vec![0.0_f64; 36];
    let mut index = 0;
    for i in 0..6 {
        for j in 0..=i {
            out[i * 6 + j] = values[index];
            out[j * 6 + i] = values[index];
            index += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidereon_core::astro::sgp4::JulianDate as CoreSgp4Jd;

    #[test]
    fn unix_us_to_sgp4_jd_difference_from_core_from_unix_microseconds_is_documented() {
        // Core `JulianDate::from_unix_microseconds` anchors `whole` on TAI noon
        // (`tai_whole`) and subtracts the TAI-UTC offset from the fraction,
        // yielding negative fractions during the 37 s before UTC noon and
        // 1-ULP rounding differences relative to the 4.6.0 UTC split helper.
        // Verify the helper preserves its 4.6.0 UTC noon-centered split across
        // a full day, Jan 1, and a leap-second day, and record where the bits
        // differ from `CoreSgp4Jd::from_unix_microseconds`.
        let samples: &[(&str, i64)] = &[
            // 2024-01-01T00:00:00Z (Jan 1 midnight)
            ("jan1_midnight", 1_704_067_200_000_000),
            // 2024-01-01T11:59:30Z (within 37 s before UTC noon)
            ("jan1_pre_noon", 1_704_110_370_000_000),
            // 2024-01-01T12:00:00Z (Jan 1 noon)
            ("jan1_noon", 1_704_110_400_000_000),
            // 2016-12-31T23:59:59Z (leap-second day, just before 23:59:60)
            ("leap_day_end", 1_483_228_799_000_000),
            // 2017-01-01T00:00:00Z (immediately after leap second)
            ("post_leap_jan1", 1_483_228_800_000_000),
        ];

        let mut differing_bits = 0usize;
        for &(_label, us) in samples {
            let helper = unix_us_to_sgp4_jd(us);
            let core = CoreSgp4Jd::from_unix_microseconds(us);
            assert!(
                helper.fraction() >= 0.0 && helper.fraction() < 1.0,
                "helper fraction out of [0, 1): {}",
                helper.fraction()
            );
            let sum_diff =
                ((helper.whole() - core.whole()) + (helper.fraction() - core.fraction())).abs();
            assert!(sum_diff < 1e-12, "combined JD mismatch: {sum_diff}");
            if helper.whole().to_bits() != core.whole().to_bits()
                || helper.fraction().to_bits() != core.fraction().to_bits()
            {
                differing_bits += 1;
            }
        }
        // Pre-noon sample always differs in `whole` (TAI noon already crossed),
        // confirming that replacing `unix_us_to_sgp4_jd` would change 4.6.0 bits.
        assert!(differing_bits > 0);

        // Sweep every 60 s across a full 24-hour day (2024-06-15).
        let day_start_us: i64 = 1_718_409_600_000_000;
        let mut day_diffs = 0usize;
        for m in 0..1440 {
            let us = day_start_us + m * 60_000_000;
            let helper = unix_us_to_sgp4_jd(us);
            let core = CoreSgp4Jd::from_unix_microseconds(us);
            let sum_diff =
                ((helper.whole() - core.whole()) + (helper.fraction() - core.fraction())).abs();
            assert!(sum_diff < 1e-12);
            if helper.whole().to_bits() != core.whole().to_bits()
                || helper.fraction().to_bits() != core.fraction().to_bits()
            {
                day_diffs += 1;
            }
        }
        assert!(day_diffs > 0);
    }
}
