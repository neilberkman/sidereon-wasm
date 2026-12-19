#![deny(unreachable_patterns)]

use sidereon_wasm::{
    BroadcastFitMessage, ComparedSource, FitTarget, SatelliteEventKind, Technique, UntestedReason,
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
