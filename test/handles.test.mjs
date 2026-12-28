// A call copies the handles that it takes as options.

import assert from "node:assert/strict";
import { test } from "node:test";

import * as s from "../pkg-node/sidereon.js";
import { fixture } from "./helpers.mjs";

test("a handle stays usable after the calls that take it", () => {
  using tec = s.PppTecConfig.default();
  const mapping = s.pppThinShellMappingFunction(0.5, tec);
  assert.equal(s.pppThinShellMappingFunction(0.5, tec), mapping);

  using random = s.PppKinematicPositionProcessNoise.randomWalk(0.25);
  using noise = new s.PppKinematicProcessNoise(random);
  using again = new s.PppKinematicProcessNoise(random);
  assert.equal(noise.equals(again), true);
  using config = new s.PppKinematicConfig(undefined, undefined, noise);
  assert.equal(config.processNoise.equals(noise), true);

  using obs = s.parseRinexObs(fixture("obs/WTZR00DEU_R_20201770000_01D_30S_MO_120epoch.rnx"));
  using policy = s.SignalPolicy.rtcmDefault();
  const rows = () => obs.pseudoranges(0, policy).length;
  assert.ok(rows() > 0);
  assert.equal(rows(), rows());
});

test("a freed handle is refused", () => {
  const tec = s.PppTecConfig.default();
  tec.free();
  assert.throws(() => s.pppThinShellMappingFunction(0.5, tec));
});

test("the copies are not part of the interface", () => {
  assert.equal("__copyHandle" in s.PppTecConfig.prototype, false);
});
