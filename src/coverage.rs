//! One-epoch satellite/station coverage grid.
//!
//! Thin wrapper over `sidereon_core::astro::coverage`. The look-angle grid and
//! its visibility / access-count / max-elevation reductions all live in the
//! crate; this layer only collects the wrapped TLE satellites and ground
//! stations, calls the scalar kernel grid builder, and re-encodes the cells and
//! reductions. The grid is row-major `[satellite][station]`.

use wasm_bindgen::prelude::*;

use sidereon_core::astro::coverage::{
    look_angles_batch_with_validity, station_coverage, try_access_counts, try_max_elevation,
    try_visible_mask, LookAngleGrid,
};
use sidereon_core::astro::sgp4::Satellite;
use sidereon_core::astro::time::DegradeReason;

use crate::error::{index_arg, type_error, ut1_validity};
use crate::marshal::utc_instant;
use crate::sgp4::{GroundStation, Tle};

#[wasm_bindgen(typescript_custom_section)]
const COVERAGE_TYPES: &str = r#"
/** What one station sees of the satellites of a `CoverageGrid`. */
export interface StationCoverage {
  visible: number;
  /** Degrees; null without a satellite that has a look angle. */
  maxElevationDeg: number | null;
  /** The satellites without a look angle, by their row in the grid. */
  failed: Array<{ satelliteIndex: number; message: string; cause: LookAngleErrorCause }>;
}
"#;

/// A computed look-angle grid for a set of satellites and ground stations at one
/// epoch. Build with [`coverageLookAngles`].
#[wasm_bindgen]
pub struct CoverageGrid {
    grid: LookAngleGrid,
    station_count: usize,
    ut1_degraded: Option<DegradeReason>,
}

#[wasm_bindgen]
impl CoverageGrid {
    /// Number of satellites (grid rows).
    #[wasm_bindgen(getter, js_name = satelliteCount)]
    pub fn satellite_count(&self) -> usize {
        self.grid.len()
    }

    /// Number of ground stations (grid columns).
    #[wasm_bindgen(getter, js_name = stationCount)]
    pub fn station_count(&self) -> usize {
        self.station_count
    }

    /// The UT1 departure the grid accepted under the `"permissive"` policy:
    /// `"beforeCoverage"` or `"afterCoverage"`, or `undefined` when the epoch
    /// lay inside the UT1 table.
    #[wasm_bindgen(getter, js_name = ut1Degraded, unchecked_return_type = "Ut1DegradeReason | undefined")]
    pub fn ut1_degraded(&self) -> Option<String> {
        self.ut1_degraded
            .map(|reason| crate::spp::degrade_reason_label(reason).to_owned())
    }

    /// The look angle for one satellite/station pair as `[azimuthDeg,
    /// elevationDeg, rangeKm]`, or `undefined` when that cell failed (the
    /// satellite was below the horizon geometry the kernel rejects) or the
    /// indices are out of range.
    #[wasm_bindgen(js_name = lookAngle)]
    pub fn look_angle(
        &self,
        satellite_index: f64,
        station_index: f64,
    ) -> Result<Option<Vec<f64>>, JsValue> {
        let satellite_index = index_arg(satellite_index, "satelliteIndex")?;
        let station_index = index_arg(station_index, "stationIndex")?;
        Ok(
            match self
                .grid
                .get(satellite_index)
                .and_then(|row| row.get(station_index))
            {
                Some(Ok(look)) => Some(vec![look.azimuth_deg, look.elevation_deg, look.range_km]),
                _ => None,
            },
        )
    }

    /// Complete typed error for one failed satellite/station cell, or
    /// `undefined` for a successful cell or an out-of-range index. The value
    /// uses the same `Error.detail` mapper as the scalar look-angle API.
    #[wasm_bindgen(js_name = cellError, unchecked_return_type = "(Error & { detail: LookAngleErrorDetail }) | undefined")]
    pub fn cell_error(
        &self,
        satellite_index: f64,
        station_index: f64,
    ) -> Result<Option<JsValue>, JsValue> {
        let satellite_index = index_arg(satellite_index, "satelliteIndex")?;
        let station_index = index_arg(station_index, "stationIndex")?;
        Ok(
            match self
                .grid
                .get(satellite_index)
                .and_then(|row| row.get(station_index))
            {
                Some(Err(error)) => Some(crate::sgp4_error::look_angle_error(error.clone())),
                _ => None,
            },
        )
    }

    /// Row-major `[satellite][station]` visibility mask at `minElevationDeg`, as a
    /// flat `Uint8Array` of `1` (visible) / `0`. Error cells are not visible.
    /// An invalid threshold throws.
    /// @deprecated The same as `tryVisibleMask`.
    #[wasm_bindgen(js_name = visibleMask)]
    pub fn visible_mask(&self, min_elevation_deg: f64) -> Result<Vec<u8>, JsValue> {
        self.try_visible_mask(min_elevation_deg)
    }

    /// Number of visible satellites per station at `minElevationDeg`, as a flat
    /// array of length `stationCount`. An invalid threshold throws.
    /// @deprecated The same as `tryAccessCounts`.
    #[wasm_bindgen(js_name = accessCounts)]
    pub fn access_counts(&self, min_elevation_deg: f64) -> Result<Vec<usize>, JsValue> {
        self.try_access_counts(min_elevation_deg)
    }

    /// Checked visibility mask; invalid thresholds return a typed look-angle error.
    #[wasm_bindgen(js_name = tryVisibleMask)]
    pub fn try_visible_mask(&self, min_elevation_deg: f64) -> Result<Vec<u8>, JsValue> {
        try_visible_mask(&self.grid, min_elevation_deg)
            .map(|rows| rows.into_iter().flatten().map(u8::from).collect())
            .map_err(crate::sgp4_error::look_angle_error)
    }

    /// Checked visible-satellite counts per station.
    #[wasm_bindgen(js_name = tryAccessCounts)]
    pub fn try_access_counts(&self, min_elevation_deg: f64) -> Result<Vec<usize>, JsValue> {
        try_access_counts(&self.grid, min_elevation_deg)
            .map_err(crate::sgp4_error::look_angle_error)
    }

    /// The largest elevation per station, degrees, as a flat array of length
    /// `stationCount`. Throws the error of the first satellite without a look angle;
    /// `stationCoverage` keeps the other satellites.
    #[wasm_bindgen(js_name = maxElevationDeg)]
    pub fn max_elevation_deg(&self) -> Result<Vec<f64>, JsValue> {
        Ok(try_max_elevation(&self.grid)
            .map_err(crate::sgp4_error::look_angle_error)?
            .into_iter()
            .map(|cell| cell.unwrap_or(f64::NAN))
            .collect())
    }

    /// For each station the number of satellites at or above `minElevationDeg`, the
    /// largest elevation, and the satellites without a look angle with the error of
    /// each. These are in neither of the other two values.
    #[wasm_bindgen(js_name = stationCoverage, unchecked_return_type = "StationCoverage[]")]
    pub fn station_coverage(&self, min_elevation_deg: f64) -> Result<JsValue, JsValue> {
        let stations: Vec<_> = station_coverage(&self.grid, min_elevation_deg)
            .map_err(crate::sgp4_error::look_angle_error)?
            .into_iter()
            .map(|station| {
                let failed: Vec<_> = station
                    .failed
                    .iter()
                    .map(|(index, error)| {
                        serde_json::json!({
                            "satelliteIndex": index,
                            "message": error.to_string(),
                            "cause": crate::sgp4_error::look_angle_cause(error),
                        })
                    })
                    .collect();
                serde_json::json!({
                    "visible": station.visible,
                    "maxElevationDeg": station.max_elevation_deg,
                    "failed": failed,
                })
            })
            .collect();
        crate::error::to_plain_js(&stations, "StationCoverage[]")
    }
}

/// Build a look-angle coverage grid for `satellites` and `stations` at the
/// `epochUnixUs` (Unix microseconds) epoch. Each cell is the per-pair look angle
/// from `sidereon_core::astro::coverage::look_angles_batch_with_validity`.
/// `ut1Validity` is `"strict"` (the default), under which an epoch outside the
/// UT1 table fails every cell, or `"permissive"`, which computes the cells and
/// reports the departure in `ut1Degraded`.
#[wasm_bindgen(js_name = coverageLookAngles)]
pub fn coverage_look_angles(
    satellites: Vec<Tle>,
    stations: Vec<GroundStation>,
    epoch_unix_us: js_sys::BigInt,
    ut1: Option<String>,
) -> Result<CoverageGrid, JsValue> {
    let epoch_unix_us = crate::error::i64_arg(epoch_unix_us, "epochUnixUs")?;

    let mode = ut1_validity(ut1)?;
    if satellites.is_empty() {
        return Err(type_error("satellites must not be empty"));
    }
    if stations.is_empty() {
        return Err(type_error("stations must not be empty"));
    }
    let sats: Vec<Satellite> = satellites
        .iter()
        .map(|tle| tle.core_satellite().clone())
        .collect();
    let core_stations: Vec<_> = stations.iter().map(GroundStation::core).collect();
    let datetime = utc_instant("epochUnixUs", epoch_unix_us)?;
    let validated = look_angles_batch_with_validity(&sats, &core_stations, datetime, mode);
    Ok(CoverageGrid {
        grid: validated.value,
        station_count: core_stations.len(),
        ut1_degraded: validated.degraded,
    })
}
