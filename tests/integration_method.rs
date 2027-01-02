#![cfg(feature = "orbits")]

use sidereon_wasm::IntegrationMethod;

#[test]
fn explicit_methods_support_exhaustive_selection() {
    use IntegrationMethod::*;
    let index = |method: IntegrationMethod| match method {
        RungeKutta4 => 0,
        DormandPrince54 => 1,
        DormandPrince853 => 2,
    };
    for method in [RungeKutta4, DormandPrince54, DormandPrince853] {
        assert_eq!(index(method), method as u32);
    }
}
