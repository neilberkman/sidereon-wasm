#![cfg(feature = "orbits")]
#![deny(unreachable_patterns)]

use sidereon_wasm::OrbitFitEstimator;

#[test]
fn orbit_fit_estimator_requires_wildcard_arm() {
    use OrbitFitEstimator::*;
    let index = |estimator: OrbitFitEstimator| match estimator {
        Auto => 0,
        NormalizedQr => 1,
        TrustRegion => 2,
        _ => unreachable!(),
    };
    for estimator in [Auto, NormalizedQr, TrustRegion] {
        assert_eq!(index(estimator), estimator as u32);
    }
}
