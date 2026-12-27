//! Terrestrial frame catalog and tectonic plate motion binding.
//!
//! The built-in 14-parameter Helmert catalog, published ITRF2014-PMM and
//! ITRF2020-PMM tectonic plate rotation models, and all epoch-aware transforms
//! live in `sidereon_core::frame_catalog`. This module exposes them as WASM
//! handles and marshals Cartesian metre arrays across the JS boundary.

use serde::Serialize;
use wasm_bindgen::prelude::*;

use sidereon_core::frame_catalog::{
    catalog as core_catalog, catalog_entry as core_catalog_entry,
    plate_displacement as core_plate_displacement,
    plate_motion_origin_rate_bias as core_plate_motion_origin_rate_bias,
    plate_motion_poles as core_plate_motion_poles, plate_rotation_pole as core_plate_rotation_pole,
    plate_velocity as core_plate_velocity, plate_velocity_enu as core_plate_velocity_enu,
    propagate_position as core_propagate_position,
    propagate_position_on_plate as core_propagate_position_on_plate, transform as core_transform,
    transform_between_epochs as core_transform_between_epochs,
    transform_from_epoch as core_transform_from_epoch, FrameCatalogError as CoreFrameCatalogError,
    HelmertParameters as CoreHelmertParameters, HelmertRates as CoreHelmertRates,
    HelmertTransform as CoreHelmertTransform, OriginRateBias as CoreOriginRateBias,
    PlateMotionModel as CorePlateMotionModel, PlateRotationPole as CorePlateRotationPole,
    PlateVelocityEnu as CorePlateVelocityEnu, TectonicPlate as CoreTectonicPlate,
    TerrestrialDisplacementM as CoreTerrestrialDisplacementM,
    TerrestrialFrame as CoreTerrestrialFrame, TerrestrialPositionM, TerrestrialVelocityMPerYear,
    ITRF2014_PMM_POLES, ITRF2020_PMM_ORIGIN_RATE_BIAS, ITRF2020_PMM_POLES,
};

use crate::error::{engine_error, index_arg, range_error, type_error};
use crate::marshal::vec3_finite;

/// A supported terrestrial reference-frame realization.
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TerrestrialFrame {
    /// International Terrestrial Reference Frame 2020.
    Itrf2020,
    /// International Terrestrial Reference Frame 2014.
    Itrf2014,
    /// International Terrestrial Reference Frame 2008.
    Itrf2008,
    /// European Terrestrial Reference Frame 2020.
    Etrf2020,
}

impl From<TerrestrialFrame> for CoreTerrestrialFrame {
    fn from(frame: TerrestrialFrame) -> Self {
        match frame {
            TerrestrialFrame::Itrf2020 => Self::Itrf2020,
            TerrestrialFrame::Itrf2014 => Self::Itrf2014,
            TerrestrialFrame::Itrf2008 => Self::Itrf2008,
            TerrestrialFrame::Etrf2020 => Self::Etrf2020,
        }
    }
}

impl From<CoreTerrestrialFrame> for TerrestrialFrame {
    fn from(frame: CoreTerrestrialFrame) -> Self {
        match frame {
            CoreTerrestrialFrame::Itrf2020 => Self::Itrf2020,
            CoreTerrestrialFrame::Itrf2014 => Self::Itrf2014,
            CoreTerrestrialFrame::Itrf2008 => Self::Itrf2008,
            CoreTerrestrialFrame::Etrf2020 => Self::Etrf2020,
        }
    }
}

fn parse_terrestrial_frame_num(value: f64, field: &str) -> Result<CoreTerrestrialFrame, JsValue> {
    match index_arg(value, field)? {
        0 => Ok(CoreTerrestrialFrame::Itrf2020),
        1 => Ok(CoreTerrestrialFrame::Itrf2014),
        2 => Ok(CoreTerrestrialFrame::Itrf2008),
        3 => Ok(CoreTerrestrialFrame::Etrf2020),
        other => Err(range_error(&format!(
            "invalid TerrestrialFrame value {other} for {field}"
        ))),
    }
}

/// Stable string label for a [`TerrestrialFrame`] enum value.
#[wasm_bindgen(js_name = terrestrialFrameLabel)]
pub fn terrestrial_frame_label(frame: TerrestrialFrame) -> String {
    CoreTerrestrialFrame::from(frame).to_string()
}

/// Named tectonic plate covered by the published ITRF plate motion models.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TectonicPlate {
    /// Amuria (`AMUR`, ITRF2020-PMM only).
    Amuria,
    /// Antarctica (`ANTA`).
    Antarctica,
    /// Arabia (`ARAB`).
    Arabia,
    /// Australia (`AUST`).
    Australia,
    /// Caribbean (`CARB`, ITRF2020-PMM only).
    Caribbean,
    /// Eurasia (`EURA`).
    Eurasia,
    /// India (`INDI`).
    India,
    /// Nazca (`NAZC`).
    Nazca,
    /// North America (`NOAM`).
    NorthAmerica,
    /// Nubia (`NUBI`).
    Nubia,
    /// Pacific (`PCFC`).
    Pacific,
    /// South America (`SOAM`).
    SouthAmerica,
    /// Somalia (`SOMA`).
    Somalia,
}

impl From<CoreTectonicPlate> for TectonicPlate {
    fn from(plate: CoreTectonicPlate) -> Self {
        match plate {
            CoreTectonicPlate::Amuria => Self::Amuria,
            CoreTectonicPlate::Antarctica => Self::Antarctica,
            CoreTectonicPlate::Arabia => Self::Arabia,
            CoreTectonicPlate::Australia => Self::Australia,
            CoreTectonicPlate::Caribbean => Self::Caribbean,
            CoreTectonicPlate::Eurasia => Self::Eurasia,
            CoreTectonicPlate::India => Self::India,
            CoreTectonicPlate::Nazca => Self::Nazca,
            CoreTectonicPlate::NorthAmerica => Self::NorthAmerica,
            CoreTectonicPlate::Nubia => Self::Nubia,
            CoreTectonicPlate::Pacific => Self::Pacific,
            CoreTectonicPlate::SouthAmerica => Self::SouthAmerica,
            CoreTectonicPlate::Somalia => Self::Somalia,
            _ => unreachable!("unsupported TectonicPlate variant"),
        }
    }
}

fn parse_tectonic_plate_num(value: f64) -> Result<CoreTectonicPlate, JsValue> {
    match index_arg(value, "plate")? {
        0 => Ok(CoreTectonicPlate::Amuria),
        1 => Ok(CoreTectonicPlate::Antarctica),
        2 => Ok(CoreTectonicPlate::Arabia),
        3 => Ok(CoreTectonicPlate::Australia),
        4 => Ok(CoreTectonicPlate::Caribbean),
        5 => Ok(CoreTectonicPlate::Eurasia),
        6 => Ok(CoreTectonicPlate::India),
        7 => Ok(CoreTectonicPlate::Nazca),
        8 => Ok(CoreTectonicPlate::NorthAmerica),
        9 => Ok(CoreTectonicPlate::Nubia),
        10 => Ok(CoreTectonicPlate::Pacific),
        11 => Ok(CoreTectonicPlate::SouthAmerica),
        12 => Ok(CoreTectonicPlate::Somalia),
        other => Err(range_error(&format!("invalid TectonicPlate value {other}"))),
    }
}

/// Published tectonic plate motion model.
#[wasm_bindgen]
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PlateMotionModel {
    /// ITRF2014-PMM (Altamimi et al., 2017, Table 1): 11 plates, no origin-rate bias.
    Itrf2014Pmm,
    /// ITRF2020-PMM (Altamimi et al., 2023, Tables 1 and 2): 13 plates plus origin-rate bias.
    Itrf2020Pmm,
    /// ITRF2020-PMM rotation poles only (Altamimi et al., 2023, Table 1): 13 plates without origin-rate bias.
    Itrf2020PmmRotationOnly,
}

impl From<CorePlateMotionModel> for PlateMotionModel {
    fn from(model: CorePlateMotionModel) -> Self {
        match model {
            CorePlateMotionModel::Itrf2014Pmm => Self::Itrf2014Pmm,
            CorePlateMotionModel::Itrf2020Pmm => Self::Itrf2020Pmm,
            CorePlateMotionModel::Itrf2020PmmRotationOnly => Self::Itrf2020PmmRotationOnly,
            _ => unreachable!("unsupported PlateMotionModel variant"),
        }
    }
}

fn parse_plate_motion_model_num(value: f64) -> Result<CorePlateMotionModel, JsValue> {
    match index_arg(value, "model")? {
        0 => Ok(CorePlateMotionModel::Itrf2014Pmm),
        1 => Ok(CorePlateMotionModel::Itrf2020Pmm),
        2 => Ok(CorePlateMotionModel::Itrf2020PmmRotationOnly),
        other => Err(range_error(&format!(
            "invalid PlateMotionModel value {other}"
        ))),
    }
}

/// Four-letter ITRF / PROJ code for a [`TectonicPlate`] (e.g. `"EURA"`).
#[wasm_bindgen(js_name = tectonicPlateCode)]
pub fn tectonic_plate_code(
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
) -> Result<String, JsValue> {
    Ok(parse_tectonic_plate_num(plate)?.code().to_string())
}

/// English name for a [`TectonicPlate`] (e.g. `"Eurasia"`).
#[wasm_bindgen(js_name = tectonicPlateName)]
pub fn tectonic_plate_name(
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
) -> Result<String, JsValue> {
    Ok(parse_tectonic_plate_num(plate)?.name().to_string())
}

/// Look up a [`TectonicPlate`] by its four-letter ITRF code or English name
/// (ASCII case-insensitive), returning `undefined` when unknown.
#[wasm_bindgen(js_name = tectonicPlateFromName)]
pub fn tectonic_plate_from_name(name: &str) -> Option<TectonicPlate> {
    CoreTectonicPlate::from_name(name).map(TectonicPlate::from)
}

/// Human-readable display label for a [`PlateMotionModel`].
#[wasm_bindgen(js_name = plateMotionModelLabel)]
pub fn plate_motion_model_label(
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<String, JsValue> {
    Ok(parse_plate_motion_model_num(model)?.to_string())
}

/// Reference terrestrial frame realization in which a [`PlateMotionModel`] is defined.
#[wasm_bindgen(js_name = plateMotionModelReferenceFrame)]
pub fn plate_motion_model_reference_frame(
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<TerrestrialFrame, JsValue> {
    Ok(parse_plate_motion_model_num(model)?
        .reference_frame()
        .into())
}

/// Published paper citation and table number(s) for a [`PlateMotionModel`].
#[wasm_bindgen(js_name = plateMotionModelProvenance)]
pub fn plate_motion_model_provenance(
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<String, JsValue> {
    Ok(parse_plate_motion_model_num(model)?
        .provenance()
        .to_string())
}

fn frame_catalog_error(error: CoreFrameCatalogError) -> JsValue {
    match error {
        CoreFrameCatalogError::InvalidInput { .. } => range_error(&error.to_string()),
        CoreFrameCatalogError::NoCatalogPath { .. } => type_error(&error.to_string()),
        CoreFrameCatalogError::SingularTransform { .. } => engine_error(error),
    }
}

fn position(values: &[f64], field: &str) -> Result<TerrestrialPositionM, JsValue> {
    TerrestrialPositionM::from_array(vec3_finite(field, values)?).map_err(frame_catalog_error)
}

fn velocity(values: &[f64], field: &str) -> Result<TerrestrialVelocityMPerYear, JsValue> {
    TerrestrialVelocityMPerYear::from_array(vec3_finite(field, values)?)
        .map_err(frame_catalog_error)
}

fn optional_velocity(
    values: Option<Vec<f64>>,
    field: &str,
) -> Result<Option<TerrestrialVelocityMPerYear>, JsValue> {
    values
        .as_deref()
        .map(|values| velocity(values, field))
        .transpose()
}

fn finite(value: f64, field: &str) -> Result<f64, JsValue> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(range_error(&format!("{field} must be a finite number")))
    }
}

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| engine_error(format!("failed to serialize result: {e}")))
}

/// Helmert parameters in the units used by the published catalog tables.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct HelmertParameters {
    inner: CoreHelmertParameters,
}

impl From<CoreHelmertParameters> for HelmertParameters {
    fn from(inner: CoreHelmertParameters) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl HelmertParameters {
    /// Construct Helmert parameters from translation millimetres, scale parts
    /// per billion, and rotation milliarcseconds.
    #[wasm_bindgen(constructor)]
    pub fn new(
        translation_mm: &[f64],
        scale_ppb: f64,
        rotation_mas: &[f64],
    ) -> Result<HelmertParameters, JsValue> {
        Ok(Self {
            inner: CoreHelmertParameters {
                translation_mm: vec3_finite("translationMm", translation_mm)?,
                scale_ppb: finite(scale_ppb, "scalePpb")?,
                rotation_mas: vec3_finite("rotationMas", rotation_mas)?,
            },
        })
    }

    /// Translation components `[Tx, Ty, Tz]`, in millimetres.
    #[wasm_bindgen(getter, js_name = translationMm)]
    pub fn translation_mm(&self) -> Vec<f64> {
        self.inner.translation_mm.to_vec()
    }

    /// Scale difference, in parts per billion.
    #[wasm_bindgen(getter, js_name = scalePpb)]
    pub fn scale_ppb(&self) -> f64 {
        self.inner.scale_ppb
    }

    /// Rotation components `[Rx, Ry, Rz]`, in milliarcseconds.
    #[wasm_bindgen(getter, js_name = rotationMas)]
    pub fn rotation_mas(&self) -> Vec<f64> {
        self.inner.rotation_mas.to_vec()
    }
}

/// Helmert parameter rates in the units used by the published catalog tables.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct HelmertRates {
    inner: CoreHelmertRates,
}

impl From<CoreHelmertRates> for HelmertRates {
    fn from(inner: CoreHelmertRates) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl HelmertRates {
    /// Construct Helmert parameter rates from translation millimetres per year,
    /// scale parts per billion per year, and rotation milliarcseconds per year.
    #[wasm_bindgen(constructor)]
    pub fn new(
        translation_mm_per_year: &[f64],
        scale_ppb_per_year: f64,
        rotation_mas_per_year: &[f64],
    ) -> Result<HelmertRates, JsValue> {
        Ok(Self {
            inner: CoreHelmertRates {
                translation_mm_per_year: vec3_finite(
                    "translationMmPerYear",
                    translation_mm_per_year,
                )?,
                scale_ppb_per_year: finite(scale_ppb_per_year, "scalePpbPerYear")?,
                rotation_mas_per_year: vec3_finite("rotationMasPerYear", rotation_mas_per_year)?,
            },
        })
    }

    /// Translation rates `[Tx, Ty, Tz]`, in millimetres per year.
    #[wasm_bindgen(getter, js_name = translationMmPerYear)]
    pub fn translation_mm_per_year(&self) -> Vec<f64> {
        self.inner.translation_mm_per_year.to_vec()
    }

    /// Scale rate, in parts per billion per year.
    #[wasm_bindgen(getter, js_name = scalePpbPerYear)]
    pub fn scale_ppb_per_year(&self) -> f64 {
        self.inner.scale_ppb_per_year
    }

    /// Rotation rates `[Rx, Ry, Rz]`, in milliarcseconds per year.
    #[wasm_bindgen(getter, js_name = rotationMasPerYear)]
    pub fn rotation_mas_per_year(&self) -> Vec<f64> {
        self.inner.rotation_mas_per_year.to_vec()
    }
}

/// One published 14-parameter Helmert catalog entry.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct HelmertTransform {
    inner: CoreHelmertTransform,
}

impl From<CoreHelmertTransform> for HelmertTransform {
    fn from(inner: CoreHelmertTransform) -> Self {
        Self { inner }
    }
}

#[wasm_bindgen]
impl HelmertTransform {
    /// Published source frame for the forward transform.
    #[wasm_bindgen(getter)]
    pub fn from(&self) -> TerrestrialFrame {
        self.inner.from.into()
    }

    /// Published target frame for the forward transform.
    #[wasm_bindgen(getter)]
    pub fn to(&self) -> TerrestrialFrame {
        self.inner.to.into()
    }

    /// Parameter reference epoch, expressed as a decimal year.
    #[wasm_bindgen(getter, js_name = referenceEpochYear)]
    pub fn reference_epoch_year(&self) -> f64 {
        self.inner.reference_epoch_year
    }

    /// Parameters at `referenceEpochYear`.
    #[wasm_bindgen(getter)]
    pub fn parameters(&self) -> HelmertParameters {
        self.inner.parameters.into()
    }

    /// Linear rates of the seven Helmert parameters.
    #[wasm_bindgen(getter)]
    pub fn rates(&self) -> HelmertRates {
        self.inner.rates.into()
    }

    /// Published table or memo that supplied this entry.
    #[wasm_bindgen(getter)]
    pub fn provenance(&self) -> String {
        self.inner.provenance.to_string()
    }

    /// Evaluate the seven Helmert parameters at a decimal year.
    #[wasm_bindgen(js_name = parametersAt)]
    pub fn parameters_at(&self, epoch_year: f64) -> Result<HelmertParameters, JsValue> {
        self.inner
            .parameters_at(epoch_year)
            .map(HelmertParameters::from)
            .map_err(frame_catalog_error)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TerrestrialStateJs {
    position_m: [f64; 3],
    velocity_m_per_year: Option<[f64; 3]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HelmertRatesPlainJs {
    translation_mm_per_year: [f64; 3],
    scale_ppb_per_year: f64,
    rotation_mas_per_year: [f64; 3],
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OriginRateBiasJs {
    translation_mm_per_year: [f64; 3],
    translation_sigma_mm_per_year: [f64; 3],
    translation_m_per_year: [f64; 3],
    provenance: &'static str,
}

impl From<CoreOriginRateBias> for OriginRateBiasJs {
    fn from(orb: CoreOriginRateBias) -> Self {
        Self {
            translation_mm_per_year: orb.translation_mm_per_year,
            translation_sigma_mm_per_year: orb.translation_sigma_mm_per_year,
            translation_m_per_year: orb.translation_m_per_year(),
            provenance: orb.provenance,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlateRotationPoleJs {
    plate: u32,
    plate_code: &'static str,
    plate_name: &'static str,
    model: u32,
    site_count: usize,
    omega_mas_per_year: [f64; 3],
    omega_sigma_mas_per_year: [f64; 3],
    omega_rad_per_year: [f64; 3],
    angular_rate_deg_per_myr: f64,
    angular_rate_sigma_deg_per_myr: f64,
    residual_wrms_en_mm_per_year: [f64; 2],
    helmert_rates: HelmertRatesPlainJs,
    provenance: &'static str,
}

impl From<&CorePlateRotationPole> for PlateRotationPoleJs {
    fn from(pole: &CorePlateRotationPole) -> Self {
        let hr = pole.helmert_rates();
        Self {
            plate: TectonicPlate::from(pole.plate) as u32,
            plate_code: pole.plate.code(),
            plate_name: pole.plate.name(),
            model: PlateMotionModel::from(pole.model) as u32,
            site_count: pole.site_count,
            omega_mas_per_year: pole.omega_mas_per_year,
            omega_sigma_mas_per_year: pole.omega_sigma_mas_per_year,
            omega_rad_per_year: pole.omega_rad_per_year(),
            angular_rate_deg_per_myr: pole.angular_rate_deg_per_myr,
            angular_rate_sigma_deg_per_myr: pole.angular_rate_sigma_deg_per_myr,
            residual_wrms_en_mm_per_year: pole.residual_wrms_en_mm_per_year,
            helmert_rates: HelmertRatesPlainJs {
                translation_mm_per_year: hr.translation_mm_per_year,
                scale_ppb_per_year: hr.scale_ppb_per_year,
                rotation_mas_per_year: hr.rotation_mas_per_year,
            },
            provenance: pole.provenance,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TerrestrialDisplacementJs {
    dx_m: f64,
    dy_m: f64,
    dz_m: f64,
}

impl From<CoreTerrestrialDisplacementM> for TerrestrialDisplacementJs {
    fn from(d: CoreTerrestrialDisplacementM) -> Self {
        Self {
            dx_m: d.dx_m,
            dy_m: d.dy_m,
            dz_m: d.dz_m,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlateVelocityEnuJs {
    east_m_per_year: f64,
    north_m_per_year: f64,
    up_m_per_year: f64,
}

impl From<CorePlateVelocityEnu> for PlateVelocityEnuJs {
    fn from(v: CorePlateVelocityEnu) -> Self {
        Self {
            east_m_per_year: v.east_m_per_year,
            north_m_per_year: v.north_m_per_year,
            up_m_per_year: v.up_m_per_year,
        }
    }
}

/// Return the built-in terrestrial frame catalog entries.
#[wasm_bindgen(js_name = frameCatalog)]
pub fn frame_catalog() -> Vec<HelmertTransform> {
    core_catalog()
        .iter()
        .copied()
        .map(|inner| HelmertTransform { inner })
        .collect()
}

/// Return the published catalog entry for the requested forward direction.
#[wasm_bindgen(js_name = frameCatalogEntry)]
pub fn frame_catalog_entry(
    from: TerrestrialFrame,
    to: TerrestrialFrame,
) -> Option<HelmertTransform> {
    core_catalog_entry(from.into(), to.into())
        .copied()
        .map(|inner| HelmertTransform { inner })
}

/// Propagate a station position from one decimal year to another.
#[wasm_bindgen(js_name = frameCatalogPropagatePosition)]
pub fn frame_catalog_propagate_position(
    position_m: &[f64],
    velocity_m_per_year: &[f64],
    from_epoch_year: f64,
    to_epoch_year: f64,
) -> Result<Vec<f64>, JsValue> {
    let position = position(position_m, "positionM")?;
    let velocity = velocity(velocity_m_per_year, "velocityMPerYear")?;
    let out = core_propagate_position(position, velocity, from_epoch_year, to_epoch_year)
        .map_err(frame_catalog_error)?;
    Ok(out.as_array().to_vec())
}

/// Transform a Cartesian station position and optional velocity between frames.
#[wasm_bindgen(js_name = frameCatalogTransform, unchecked_return_type = "TerrestrialState")]
pub fn frame_catalog_transform(
    position_m: &[f64],
    velocity_m_per_year: Option<Vec<f64>>,
    from: TerrestrialFrame,
    to: TerrestrialFrame,
    epoch_year: f64,
) -> Result<JsValue, JsValue> {
    let state = core_transform(
        position(position_m, "positionM")?,
        optional_velocity(velocity_m_per_year, "velocityMPerYear")?,
        from.into(),
        to.into(),
        epoch_year,
    )
    .map_err(frame_catalog_error)?;
    to_js(&TerrestrialStateJs {
        position_m: state.position.as_array(),
        velocity_m_per_year: state.velocity.map(TerrestrialVelocityMPerYear::as_array),
    })
}

/// Propagate a station to a transform epoch, then transform it between frames.
#[wasm_bindgen(js_name = frameCatalogTransformFromEpoch, unchecked_return_type = "TerrestrialState")]
pub fn frame_catalog_transform_from_epoch(
    position_m: &[f64],
    velocity_m_per_year: &[f64],
    position_epoch_year: f64,
    from: TerrestrialFrame,
    to: TerrestrialFrame,
    transform_epoch_year: f64,
) -> Result<JsValue, JsValue> {
    let state = core_transform_from_epoch(
        position(position_m, "positionM")?,
        velocity(velocity_m_per_year, "velocityMPerYear")?,
        position_epoch_year,
        from.into(),
        to.into(),
        transform_epoch_year,
    )
    .map_err(frame_catalog_error)?;
    to_js(&TerrestrialStateJs {
        position_m: state.position.as_array(),
        velocity_m_per_year: state.velocity.map(TerrestrialVelocityMPerYear::as_array),
    })
}

// --- Tectonic plate motion models (ITRF2014-PMM, ITRF2020-PMM) --------------

/// Published ITRF2014-PMM absolute plate rotation poles (Altamimi et al., 2017, Table 1).
#[wasm_bindgen(
    js_name = itrf2014PmmPoles,
    unchecked_return_type = "PlateRotationPole[]"
)]
pub fn itrf2014_pmm_poles() -> Result<JsValue, JsValue> {
    let poles: Vec<PlateRotationPoleJs> = ITRF2014_PMM_POLES
        .iter()
        .map(PlateRotationPoleJs::from)
        .collect();
    to_js(&poles)
}

/// Published ITRF2020-PMM absolute plate rotation poles (Altamimi et al., 2023, Table 1).
#[wasm_bindgen(
    js_name = itrf2020PmmPoles,
    unchecked_return_type = "PlateRotationPole[]"
)]
pub fn itrf2020_pmm_poles() -> Result<JsValue, JsValue> {
    let poles: Vec<PlateRotationPoleJs> = ITRF2020_PMM_POLES
        .iter()
        .map(PlateRotationPoleJs::from)
        .collect();
    to_js(&poles)
}

/// Published 3D Origin Rate Bias for ITRF2020-PMM (Altamimi et al., 2023, Table 2).
#[wasm_bindgen(
    js_name = itrf2020PmmOriginRateBias,
    unchecked_return_type = "OriginRateBias"
)]
pub fn itrf2020_pmm_origin_rate_bias() -> Result<JsValue, JsValue> {
    to_js(&OriginRateBiasJs::from(ITRF2020_PMM_ORIGIN_RATE_BIAS))
}

/// Return all published plate rotation poles belonging to `model`.
#[wasm_bindgen(
    js_name = plateMotionPoles,
    unchecked_return_type = "PlateRotationPole[]"
)]
pub fn plate_motion_poles(
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<JsValue, JsValue> {
    let model = parse_plate_motion_model_num(model)?;
    let poles: Vec<PlateRotationPoleJs> = core_plate_motion_poles(model)
        .iter()
        .map(PlateRotationPoleJs::from)
        .collect();
    to_js(&poles)
}

/// Look up the published rotation pole for `plate` in `model`, returning `null`
/// if `plate` is not defined in `model`.
#[wasm_bindgen(
    js_name = plateRotationPole,
    unchecked_return_type = "PlateRotationPole | null"
)]
pub fn plate_rotation_pole(
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<JsValue, JsValue> {
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    to_js(&core_plate_rotation_pole(plate, model).map(PlateRotationPoleJs::from))
}

/// Return the published origin-rate bias for `model`, or `null` when the model
/// carries no origin-rate bias.
#[wasm_bindgen(
    js_name = plateMotionOriginRateBias,
    unchecked_return_type = "OriginRateBias | null"
)]
pub fn plate_motion_origin_rate_bias(
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<JsValue, JsValue> {
    let model = parse_plate_motion_model_num(model)?;
    to_js(&core_plate_motion_origin_rate_bias(model).map(OriginRateBiasJs::from))
}

/// Compute the 3D Cartesian plate velocity `v = omega x r + T_dot` at
/// `positionM`, returning `[vx, vy, vz]` in metres per year (`Float64Array`).
#[wasm_bindgen(js_name = plateVelocity)]
pub fn plate_velocity(
    position_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<Vec<f64>, JsValue> {
    let pos = position(position_m, "positionM")?;
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    let vel = core_plate_velocity(pos, plate, model).map_err(frame_catalog_error)?;
    Ok(vel.as_array().to_vec())
}

/// Compute the local WGS84 geodetic East-North-Up plate velocity at `positionM`,
/// in metres per year.
#[wasm_bindgen(js_name = plateVelocityEnu, unchecked_return_type = "PlateVelocityEnu")]
pub fn plate_velocity_enu(
    position_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<JsValue, JsValue> {
    let pos = position(position_m, "positionM")?;
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    let enu = core_plate_velocity_enu(pos, plate, model).map_err(frame_catalog_error)?;
    to_js(&PlateVelocityEnuJs::from(enu))
}

/// Compute the 3D Cartesian tectonic displacement from `fromEpochYear` to
/// `toEpochYear` at `positionM`, in metres.
#[wasm_bindgen(
    js_name = plateDisplacement,
    unchecked_return_type = "TerrestrialDisplacementM"
)]
pub fn plate_displacement(
    position_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
    from_epoch_year: f64,
    to_epoch_year: f64,
) -> Result<JsValue, JsValue> {
    let pos = position(position_m, "positionM")?;
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    let disp = core_plate_displacement(pos, plate, model, from_epoch_year, to_epoch_year)
        .map_err(frame_catalog_error)?;
    to_js(&TerrestrialDisplacementJs::from(disp))
}

/// Move Earth-fixed Cartesian coordinates from `fromEpochYear` to `toEpochYear`
/// within the model's reference frame using a published plate motion model,
/// returning `[xM, yM, zM]` (`Float64Array`).
#[wasm_bindgen(js_name = propagatePositionOnPlate)]
pub fn propagate_position_on_plate(
    position_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
    from_epoch_year: f64,
    to_epoch_year: f64,
) -> Result<Vec<f64>, JsValue> {
    let pos = position(position_m, "positionM")?;
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    let out = core_propagate_position_on_plate(pos, plate, model, from_epoch_year, to_epoch_year)
        .map_err(frame_catalog_error)?;
    Ok(out.as_array().to_vec())
}

/// Transform a Cartesian terrestrial coordinate from `(from, sourceEpochYear)`
/// to `(to, targetEpochYear)` using a named tectonic plate and plate motion
/// model, composing with the catalog's 14-parameter Helmert transforms.
#[wasm_bindgen(
    js_name = transformBetweenEpochs,
    unchecked_return_type = "TerrestrialState"
)]
#[allow(clippy::too_many_arguments)]
pub fn transform_between_epochs(
    position_m: &[f64],
    #[wasm_bindgen(unchecked_param_type = "TerrestrialFrame")] from: f64,
    source_epoch_year: f64,
    #[wasm_bindgen(unchecked_param_type = "TerrestrialFrame")] to: f64,
    target_epoch_year: f64,
    #[wasm_bindgen(unchecked_param_type = "TectonicPlate")] plate: f64,
    #[wasm_bindgen(unchecked_param_type = "PlateMotionModel")] model: f64,
) -> Result<JsValue, JsValue> {
    let pos = position(position_m, "positionM")?;
    let from = parse_terrestrial_frame_num(from, "from")?;
    let to = parse_terrestrial_frame_num(to, "to")?;
    let plate = parse_tectonic_plate_num(plate)?;
    let model = parse_plate_motion_model_num(model)?;
    let state = core_transform_between_epochs(
        pos,
        from,
        source_epoch_year,
        to,
        target_epoch_year,
        plate,
        model,
    )
    .map_err(frame_catalog_error)?;
    to_js(&TerrestrialStateJs {
        position_m: state.position.as_array(),
        velocity_m_per_year: state.velocity.map(TerrestrialVelocityMPerYear::as_array),
    })
}

#[wasm_bindgen(typescript_custom_section)]
const TS_PLATE_MOTION: &str = r#"
export interface HelmertRatesPlain {
    translationMmPerYear: [number, number, number];
    scalePpbPerYear: number;
    rotationMasPerYear: [number, number, number];
}

export interface OriginRateBias {
    translationMmPerYear: [number, number, number];
    translationSigmaMmPerYear: [number, number, number];
    translationMPerYear: [number, number, number];
    provenance: string;
}

export interface PlateRotationPole {
    plate: TectonicPlate;
    plateCode: string;
    plateName: string;
    model: PlateMotionModel;
    siteCount: number;
    omegaMasPerYear: [number, number, number];
    omegaSigmaMasPerYear: [number, number, number];
    omegaRadPerYear: [number, number, number];
    angularRateDegPerMyr: number;
    angularRateSigmaDegPerMyr: number;
    residualWrmsEnMmPerYear: [number, number];
    helmertRates: HelmertRatesPlain;
    provenance: string;
}

export interface TerrestrialDisplacementM {
    dxM: number;
    dyM: number;
    dzM: number;
}

export interface PlateVelocityEnu {
    eastMPerYear: number;
    northMPerYear: number;
    upMPerYear: number;
}

export interface TerrestrialState {
    positionM: [number, number, number];
    velocityMPerYear: [number, number, number] | null;
}
"#;
