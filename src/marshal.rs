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
#[cfg(feature = "orbits")]
use sidereon_core::astro::covariance::{Covariance6, Covariance6Error};
#[cfg(feature = "orbits")]
use sidereon_core::astro::time::normalize_julian_date_split;
#[cfg(any(test, feature = "orbits"))]
use sidereon_core::astro::time::JulianDateSplit;
use sidereon_core::astro::time::{
    instant_from_calendar, instant_to_calendar,
    instant_to_j2000_seconds as core_instant_to_j2000_seconds,
    instant_to_rounded_whole_j2000_seconds, j2000_seconds_from_split, Instant, InstantRepr,
    LeapSecondHandling, TimeConversionError, TimeModelError, TimeRounding, TimeScale, TimeScales,
};

use crate::error::{range_error, type_error};

#[cfg(feature = "orbits")]
/// Carry whole days from `fraction` (and any fractional part of `whole`) into
/// `jd_whole` with the engine's `normalize_julian_date_split`, for example a
/// `TimeScales.ttFraction` above `1.0`. A `*.5` or `*.0` whole part stays on
/// its boundary. A pair the engine cannot carry (non-finite or beyond the day
/// range) is returned unchanged, so the function that receives it reports its
/// own typed error.
pub fn carry_split_jd(whole: f64, fraction: f64) -> JulianDateSplit {
    normalize_julian_date_split(whole, fraction).unwrap_or(JulianDateSplit {
        jd_whole: whole,
        fraction,
    })
}

/// Whether two counts of seconds since J2000 state one instant. The spacing of
/// doubles is 1.2e-7 s there, and each count can be rounded. False for a NaN.
pub(crate) fn same_second(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0e-6
}

/// Seconds since J2000 of an epoch in its own scale.
///
/// A `:60` label has no second of its own on this axis. It gives the second
/// that follows it plus its fraction, the reading of
/// `LeapSecondHandling::FollowingSecond` and, for whole seconds, of
/// `Sp3::epochs_j2000_seconds`.
pub fn instant_to_j2000_seconds(epoch: &Instant) -> f64 {
    core_instant_to_j2000_seconds(*epoch)
        .or_else(|error| match error {
            TimeConversionError::InvalidLeapSecond { .. } => {
                let following = instant_to_rounded_whole_j2000_seconds(
                    *epoch,
                    TimeRounding::Floor,
                    LeapSecondHandling::FollowingSecond,
                )?;
                let label = instant_to_calendar(*epoch)?;
                Ok(following as f64 + label.second.fract())
            }
            other => Err(other),
        })
        // Only a date whose seconds exceed the f64 range gets here: infinity.
        .unwrap_or_else(|_| match epoch.repr {
            InstantRepr::JulianDate(split) => {
                j2000_seconds_from_split(split.jd_whole, split.fraction)
            }
            InstantRepr::Nanos(nanos) => nanos as f64,
        })
}

/// `instant_from_calendar` for the signed calendar fields of a JS call.
pub fn instant_from_civil_fields(
    scale: TimeScale,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
) -> Result<Instant, TimeConversionError> {
    let field = |field: &'static str, value: i32| {
        u8::try_from(value).map_err(|_| TimeConversionError::OutOfRange {
            field,
            reason: "is not a calendar field",
        })
    };
    instant_from_calendar(
        scale,
        year,
        field("month", month)?,
        field("day", day)?,
        field("hour", hour)?,
        field("minute", minute)?,
        second,
    )
}

/// The refusal of an engine time conversion in the shape of the other time
/// input errors: the refused field and the reason.
pub fn time_input_error(error: TimeConversionError) -> TimeModelError {
    let field = error.field();
    let reason = match error {
        TimeConversionError::NotFinite { .. } => "must be finite",
        TimeConversionError::OutOfRange { reason, .. }
        | TimeConversionError::InvalidLeapSecond { reason, .. }
        | TimeConversionError::UnsupportedScale { reason, .. }
        | TimeConversionError::NotWholeUnit { reason, .. } => reason,
        TimeConversionError::BeforeLeapSecondTable { .. } => {
            "must not precede the leap-second table (1960-01-01T00:00:00 UTC)"
        }
        _ => "is not a valid time",
    };
    TimeModelError::InvalidInput { field, reason }
}

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
/// Flatten a 2x2 matrix into a length-4 row-major `Float64Array`.
pub fn mat2_flat(m: &[[f64; 2]; 2]) -> Vec<f64> {
    vec![m[0][0], m[0][1], m[1][0], m[1][1]]
}

#[cfg(feature = "orbits")]
/// Flatten a typed 6x6 state covariance into a length-36 row-major
/// `Float64Array`, the shape the CCSDS OEM/OPM covariance getters cross on.
pub fn covariance6_flat(cov: &Covariance6) -> Vec<f64> {
    let mut out = Vec::with_capacity(36);
    for row in cov.as_matrix() {
        out.extend_from_slice(row);
    }
    out
}

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
/// Map a core 6x6 covariance failure to the binding's numeric-input error.
pub fn covariance6_error(name: &str, error: Covariance6Error) -> JsValue {
    range_error(&format!("{name} {}", covariance6_error_message(error)))
}

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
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

#[cfg(feature = "orbits")]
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

    #[cfg(feature = "orbits")]
    #[test]
    fn carried_dates_keep_their_boundary() {
        for (whole, fraction, expected) in [
            (2_460_000.5, 1.25, (2_460_001.5, 0.25)),
            (2_460_000.0, -0.25, (2_459_999.0, 0.75)),
            (2_460_000.5, 0.75, (2_460_000.5, 0.75)),
        ] {
            let split = carry_split_jd(whole, fraction);
            assert_eq!((split.jd_whole, split.fraction), expected);
        }
        assert!(carry_split_jd(f64::NAN, 0.0).jd_whole.is_nan());
        assert_eq!(carry_split_jd(1e300, 2.0).fraction, 2.0);
    }

    #[test]
    fn leap_labels_in_both_stored_forms_follow_the_label() {
        let label = instant_from_calendar(TimeScale::Utc, 2016, 12, 31, 23, 59, 60.25).unwrap();
        assert_eq!(instant_to_j2000_seconds(&label), 536_500_800.25);
        // The pair SP3 and RINEX clock epochs hold.
        let stored = Instant::from_julian_date(
            TimeScale::Utc,
            JulianDateSplit {
                jd_whole: 2_457_754.5,
                fraction: -0.75 / 86_400.0,
            },
        );
        assert_eq!(instant_to_j2000_seconds(&stored), 536_500_800.25);
        let before = instant_from_calendar(TimeScale::Utc, 2016, 12, 31, 23, 59, 59.25).unwrap();
        assert_eq!(instant_to_j2000_seconds(&before), 536_500_799.25);
    }
}
