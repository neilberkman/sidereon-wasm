#![cfg(feature = "full")]
#![deny(unreachable_patterns)]

use sidereon_wasm::{
    AlmanacFormat, AlmanacHealth, AlmanacTimeScale, BeidouSatelliteType, BeidouSppSignal,
    BroadcastFitMessage, BroadcastSelectionPolicy, BvlsStatus, C04Series, CdsDayWidth,
    CdsSubmillisResolution, CelestialPoleConvention, ComparedSource, DopplerEarthRotation,
    EarthOrientationProduct, EcksteinHechlerTerms, EopFlag, ErpLodConvention, ErpOutOfRangePolicy,
    ErpUt1Convention, ErpZonalTidePolicy, FinalsValueSource, FiniteDiffScaling, FitTarget,
    GeoidInterpolation, GeoidLengthUnit, GridRegistration, GridRowOrder, HorizonCoveragePolicy,
    HorizonVerdict, IauBody, Iso8601DateFormat, Iso8601Separator, Iso8601UtcSuffix,
    LeapSecondFileFormat, MissingFieldPolicy, ModernNavMessage, MoonFrameSeries,
    NavMessagePreference, PlateMotionModel, PositiveLongitudeSense, QpStatus, SatelliteEventKind,
    SbasIonoVarianceModel, SubPointMethod, Technique, TectonicPlate, TrustRegionSubproblem,
    UntestedReason,
};

#[test]
fn broadcast_fit_message_requires_wildcard_arm() {
    use BroadcastFitMessage::*;
    let index = |message: BroadcastFitMessage| match message {
        GpsLnav => 0,
        GpsCnav => 1,
        _ => unreachable!(),
    };
    for message in [GpsLnav, GpsCnav] {
        assert_eq!(index(message), message as u32);
    }
}

#[test]
fn compared_source_requires_wildcard_arm() {
    use ComparedSource::*;
    let index = |source: ComparedSource| match source {
        Predicted => 0,
        Truth => 1,
        _ => unreachable!(),
    };
    for source in [Predicted, Truth] {
        assert_eq!(index(source), source as u32);
    }
}

#[test]
fn technique_requires_wildcard_arm() {
    use Technique::*;
    let index = |technique: Technique| match technique {
        Doris => 0,
        Slr => 1,
        Gnss => 2,
        _ => unreachable!(),
    };
    for technique in [Doris, Slr, Gnss] {
        assert_eq!(index(technique), technique as u32);
    }
}

#[test]
fn satellite_event_kind_requires_wildcard_arm() {
    use SatelliteEventKind::*;
    let index = |kind: SatelliteEventKind| match kind {
        Maneuver => 0,
        ClockJump => 1,
        Outage => 2,
        _ => unreachable!(),
    };
    for kind in [Maneuver, ClockJump, Outage] {
        assert_eq!(index(kind), kind as u32);
    }
}

#[test]
fn untested_reason_requires_wildcard_arm() {
    use UntestedReason::*;
    let index = |reason: UntestedReason| match reason {
        TooFewSamples => 0,
        GapTooLong => 1,
        FitFailed => 2,
        ClockGap => 3,
        BroadcastExtrapolation => 4,
        IsolatedDataSet => 5,
        RunEnd => 6,
        _ => unreachable!(),
    };
    for reason in [
        TooFewSamples,
        GapTooLong,
        FitFailed,
        ClockGap,
        BroadcastExtrapolation,
        IsolatedDataSet,
        RunEnd,
    ] {
        assert_eq!(index(reason), reason as u32);
    }
}

#[test]
fn fit_target_requires_wildcard_arm() {
    use FitTarget::*;
    let index = |target: FitTarget| match target {
        Orbit => 0,
        Clock => 1,
        OrbitAndClock => 2,
        _ => unreachable!(),
    };
    for target in [Orbit, Clock, OrbitAndClock] {
        assert_eq!(index(target), target as u32);
    }
}

#[test]
fn v47_geo_terrain_enums_require_wildcard_arm() {
    let hcp = |v: HorizonCoveragePolicy| match v {
        HorizonCoveragePolicy::RequireComplete => 0,
        HorizonCoveragePolicy::AllowPartial => 1,
        _ => unreachable!(),
    };
    assert_eq!(hcp(HorizonCoveragePolicy::AllowPartial), 1);

    let hv = |v: HorizonVerdict| match v {
        HorizonVerdict::Blocked => 0,
        HorizonVerdict::Clear => 1,
        HorizonVerdict::Unknown => 2,
        _ => unreachable!(),
    };
    assert_eq!(hv(HorizonVerdict::Unknown), 2);

    let gi = |v: GeoidInterpolation| match v {
        GeoidInterpolation::Bilinear => 0,
        GeoidInterpolation::BilinearProjFused => 1,
        GeoidInterpolation::NgsBiquadratic => 2,
        GeoidInterpolation::NgsIntgSpline => 3,
        _ => unreachable!(),
    };
    assert_eq!(gi(GeoidInterpolation::NgsIntgSpline), 3);

    let gr = |v: GridRegistration| match v {
        GridRegistration::NodeCentered => 0,
        GridRegistration::CellCentered => 1,
        _ => unreachable!(),
    };
    assert_eq!(gr(GridRegistration::CellCentered), 1);

    let gro = |v: GridRowOrder| match v {
        GridRowOrder::SouthToNorth => 0,
        GridRowOrder::NorthToSouth => 1,
        _ => unreachable!(),
    };
    assert_eq!(gro(GridRowOrder::NorthToSouth), 1);

    let glu = |v: GeoidLengthUnit| match v {
        GeoidLengthUnit::Meters => 0,
        GeoidLengthUnit::Millimeters => 1,
        GeoidLengthUnit::Centimeters => 2,
        GeoidLengthUnit::Feet => 3,
        GeoidLengthUnit::UsSurveyFeet => 4,
        _ => unreachable!(),
    };
    assert_eq!(glu(GeoidLengthUnit::UsSurveyFeet), 4);

    let tp = |v: TectonicPlate| match v {
        TectonicPlate::Amuria => 0,
        TectonicPlate::Antarctica => 1,
        TectonicPlate::Arabia => 2,
        TectonicPlate::Australia => 3,
        TectonicPlate::Caribbean => 4,
        TectonicPlate::Eurasia => 5,
        TectonicPlate::India => 6,
        TectonicPlate::Nazca => 7,
        TectonicPlate::NorthAmerica => 8,
        TectonicPlate::Nubia => 9,
        TectonicPlate::Pacific => 10,
        TectonicPlate::SouthAmerica => 11,
        TectonicPlate::Somalia => 12,
        _ => unreachable!(),
    };
    assert_eq!(tp(TectonicPlate::Somalia), 12);

    let pmm = |v: PlateMotionModel| match v {
        PlateMotionModel::Itrf2014Pmm => 0,
        PlateMotionModel::Itrf2020Pmm => 1,
        PlateMotionModel::Itrf2020PmmRotationOnly => 2,
        _ => unreachable!(),
    };
    assert_eq!(pmm(PlateMotionModel::Itrf2020PmmRotationOnly), 2);
}

#[test]
fn v47_almanac_and_erp_enums_require_wildcard_arm() {
    let af = |v: AlmanacFormat| match v {
        AlmanacFormat::Sem => 0,
        AlmanacFormat::Yuma => 1,
        _ => unreachable!(),
    };
    assert_eq!(af(AlmanacFormat::Yuma), 1);

    let ah = |v: AlmanacHealth| match v {
        AlmanacHealth::Healthy => 0,
        AlmanacHealth::PartiallyHealthy => 1,
        AlmanacHealth::Unhealthy => 2,
        _ => unreachable!(),
    };
    assert_eq!(ah(AlmanacHealth::Unhealthy), 2);

    let euc = |v: ErpUt1Convention| match v {
        ErpUt1Convention::Ut1MinusUtc => 0,
        ErpUt1Convention::Ut1MinusTai => 1,
        ErpUt1Convention::Ut1rMinusUtc => 2,
        ErpUt1Convention::Ut1rMinusTai => 3,
        ErpUt1Convention::Ut1sMinusUtc => 4,
        ErpUt1Convention::Ut1sMinusTai => 5,
        _ => unreachable!(),
    };
    assert_eq!(euc(ErpUt1Convention::Ut1sMinusTai), 5);

    let elc = |v: ErpLodConvention| match v {
        ErpLodConvention::Lod => 0,
        ErpLodConvention::LodR => 1,
        ErpLodConvention::LodS => 2,
        _ => unreachable!(),
    };
    assert_eq!(elc(ErpLodConvention::LodS), 2);

    let ezt = |v: ErpZonalTidePolicy| match v {
        ErpZonalTidePolicy::RefuseRegularized => 0,
        ErpZonalTidePolicy::RestoreIers2010 => 1,
        _ => unreachable!(),
    };
    assert_eq!(ezt(ErpZonalTidePolicy::RestoreIers2010), 1);

    let eoor = |v: ErpOutOfRangePolicy| match v {
        ErpOutOfRangePolicy::Strict => 0,
        ErpOutOfRangePolicy::ExtrapolateRtklib => 1,
        _ => unreachable!(),
    };
    assert_eq!(eoor(ErpOutOfRangePolicy::ExtrapolateRtklib), 1);
}

#[test]
fn v47_eop_and_data_enums_require_wildcard_arm() {
    let ef = |v: EopFlag| match v {
        EopFlag::Final => 0,
        EopFlag::Predicted => 1,
        _ => unreachable!(),
    };
    assert_eq!(ef(EopFlag::Predicted), 1);

    let fvs = |v: FinalsValueSource| match v {
        FinalsValueSource::BulletinB => 0,
        FinalsValueSource::BulletinAFinal => 1,
        FinalsValueSource::BulletinAPredicted => 2,
        _ => unreachable!(),
    };
    assert_eq!(fvs(FinalsValueSource::BulletinAPredicted), 2);

    let cpc = |v: CelestialPoleConvention| match v {
        CelestialPoleConvention::Iau2000A => 0,
        CelestialPoleConvention::Iau1980 => 1,
        _ => unreachable!(),
    };
    assert_eq!(cpc(CelestialPoleConvention::Iau1980), 1);

    let mfp = |v: MissingFieldPolicy| match v {
        MissingFieldPolicy::SkipRow => 0,
        MissingFieldPolicy::Zero => 1,
        _ => unreachable!(),
    };
    assert_eq!(mfp(MissingFieldPolicy::Zero), 1);

    let c04 = |v: C04Series| match v {
        C04Series::Eop20C04 => 0,
        C04Series::Eop14C04 => 1,
        _ => unreachable!(),
    };
    assert_eq!(c04(C04Series::Eop14C04), 1);

    let lsf = |v: LeapSecondFileFormat| match v {
        LeapSecondFileFormat::LeapSecondsList => 0,
        LeapSecondFileFormat::IersLeapSecondDat => 1,
        LeapSecondFileFormat::UsnoTaiUtcDat => 2,
        _ => unreachable!(),
    };
    assert_eq!(lsf(LeapSecondFileFormat::UsnoTaiUtcDat), 2);

    let eop_prod = |v: EarthOrientationProduct| match v {
        EarthOrientationProduct::Finals2000AAll => 0,
        EarthOrientationProduct::Finals2000ADaily => 1,
        EarthOrientationProduct::FinalsAll => 2,
        EarthOrientationProduct::Eop20C04 => 3,
        EarthOrientationProduct::Eop14C04 => 4,
        EarthOrientationProduct::IersLeapSecondsList => 5,
        EarthOrientationProduct::IanaLeapSecondsList => 6,
        EarthOrientationProduct::IersLeapSecondDat => 7,
        EarthOrientationProduct::UsnoTaiUtcDat => 8,
        _ => unreachable!(),
    };
    assert_eq!(eop_prod(EarthOrientationProduct::UsnoTaiUtcDat), 8);
}

#[test]
fn v47_astro_enums_require_wildcard_arm() {
    let ats = |v: AlmanacTimeScale| match v {
        AlmanacTimeScale::Tt => 0,
        AlmanacTimeScale::Tdb => 1,
        _ => unreachable!(),
    };
    assert_eq!(ats(AlmanacTimeScale::Tdb), 1);

    let eht = |v: EcksteinHechlerTerms| match v {
        EcksteinHechlerTerms::Orekit => 0,
        EcksteinHechlerTerms::Published => 1,
        _ => unreachable!(),
    };
    assert_eq!(eht(EcksteinHechlerTerms::Published), 1);
}

#[test]
fn v47_nav_spp_sbas_lsq_enums_require_wildcard_arm() {
    let bsp = |v: BroadcastSelectionPolicy| match v {
        BroadcastSelectionPolicy::RtklibNearestReference => 0,
        BroadcastSelectionPolicy::LatestUsable => 1,
        _ => unreachable!(),
    };
    assert_eq!(bsp(BroadcastSelectionPolicy::LatestUsable), 1);

    let bds = |v: BeidouSppSignal| match v {
        BeidouSppSignal::B1i => 0,
        BeidouSppSignal::B2i => 1,
        BeidouSppSignal::B3i => 2,
        BeidouSppSignal::B1c => 3,
        BeidouSppSignal::B1cData => 4,
        BeidouSppSignal::B1cPilot => 5,
        BeidouSppSignal::B2aData => 6,
        BeidouSppSignal::B2aPilot => 7,
        BeidouSppSignal::B2bI => 8,
        _ => unreachable!(),
    };
    assert_eq!(bds(BeidouSppSignal::B2bI), 8);

    let der = |v: DopplerEarthRotation| match v {
        DopplerEarthRotation::RtklibResdop => 0,
        DopplerEarthRotation::RangeDerivative => 1,
        _ => unreachable!(),
    };
    assert_eq!(der(DopplerEarthRotation::RangeDerivative), 1);

    let siv = |v: SbasIonoVarianceModel| match v {
        SbasIonoVarianceModel::RtklibAgeScaled => 0,
        SbasIonoVarianceModel::Do229 => 1,
        _ => unreachable!(),
    };
    assert_eq!(siv(SbasIonoVarianceModel::Do229), 1);

    let bvls = |v: BvlsStatus| match v {
        BvlsStatus::IterationLimit => 0,
        BvlsStatus::Optimality => 1,
        BvlsStatus::CostChange => 2,
        BvlsStatus::Unconstrained => 3,
        _ => unreachable!(),
    };
    assert_eq!(bvls(BvlsStatus::Unconstrained), 3);

    let qp = |v: QpStatus| match v {
        QpStatus::Optimal => 0,
        _ => unreachable!(),
    };
    assert_eq!(qp(QpStatus::Optimal), 0);

    let trs = |v: TrustRegionSubproblem| match v {
        TrustRegionSubproblem::SciPy => 0,
        TrustRegionSubproblem::MinpackLmpar => 1,
        _ => unreachable!(),
    };
    assert_eq!(trs(TrustRegionSubproblem::MinpackLmpar), 1);

    let fds = |v: FiniteDiffScaling| match v {
        FiniteDiffScaling::Unscaled => 0,
        FiniteDiffScaling::FromXScale => 1,
        _ => unreachable!(),
    };
    assert_eq!(fds(FiniteDiffScaling::FromXScale), 1);
}

#[test]
fn v47_time_body_frames_and_modern_nav_enums_require_wildcard_arm() {
    let df = |v: Iso8601DateFormat| match v {
        Iso8601DateFormat::Calendar => 0,
        Iso8601DateFormat::Ordinal => 1,
        _ => unreachable!(),
    };
    assert_eq!(df(Iso8601DateFormat::Ordinal), 1);

    let sep = |v: Iso8601Separator| match v {
        Iso8601Separator::T => 0,
        Iso8601Separator::Space => 1,
        _ => unreachable!(),
    };
    assert_eq!(sep(Iso8601Separator::Space), 1);

    let suf = |v: Iso8601UtcSuffix| match v {
        Iso8601UtcSuffix::Auto => 0,
        Iso8601UtcSuffix::None => 1,
        _ => unreachable!(),
    };
    assert_eq!(suf(Iso8601UtcSuffix::None), 1);

    let dw = |v: CdsDayWidth| match v {
        CdsDayWidth::Bits16 => 0,
        CdsDayWidth::Bits24 => 1,
        _ => unreachable!(),
    };
    assert_eq!(dw(CdsDayWidth::Bits24), 1);

    let sr = |v: CdsSubmillisResolution| match v {
        CdsSubmillisResolution::None => 0,
        CdsSubmillisResolution::Microseconds => 1,
        CdsSubmillisResolution::Picoseconds => 2,
        _ => unreachable!(),
    };
    assert_eq!(sr(CdsSubmillisResolution::Picoseconds), 2);

    let body = |v: IauBody| match v {
        IauBody::Sun => 0,
        IauBody::Mars => 7,
        IauBody::Pluto => 60,
        _ => 1,
    };
    assert_eq!(body(IauBody::Pluto), 60);

    let ms = |v: MoonFrameSeries| match v {
        MoonFrameSeries::De421 => 0,
        MoonFrameSeries::De440 => 1,
        _ => unreachable!(),
    };
    assert_eq!(ms(MoonFrameSeries::De440), 1);

    let pls = |v: PositiveLongitudeSense| match v {
        PositiveLongitudeSense::East => 0,
        PositiveLongitudeSense::West => 1,
        _ => unreachable!(),
    };
    assert_eq!(pls(PositiveLongitudeSense::West), 1);

    let spm = |v: SubPointMethod| match v {
        SubPointMethod::NearPoint => 0,
        SubPointMethod::Intercept => 1,
        _ => unreachable!(),
    };
    assert_eq!(spm(SubPointMethod::Intercept), 1);

    let mnm = |v: ModernNavMessage| match v {
        ModernNavMessage::BeidouCnav1 => 0,
        ModernNavMessage::BeidouCnav2 => 1,
        ModernNavMessage::BeidouCnav3 => 2,
        ModernNavMessage::NavicL1 => 3,
        _ => unreachable!(),
    };
    assert_eq!(mnm(ModernNavMessage::NavicL1), 3);

    let bst = |v: BeidouSatelliteType| match v {
        BeidouSatelliteType::Geo => 0,
        BeidouSatelliteType::Igso => 1,
        BeidouSatelliteType::Meo => 2,
        _ => unreachable!(),
    };
    assert_eq!(bst(BeidouSatelliteType::Meo), 2);

    let nmp = |v: NavMessagePreference| match v {
        NavMessagePreference::PreferLegacy => 0,
        NavMessagePreference::PreferModern => 1,
        _ => unreachable!(),
    };
    assert_eq!(nmp(NavMessagePreference::PreferModern), 1);
}
