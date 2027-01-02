import * as full from "@neilberkman/sidereon";
import * as orbits from "@neilberkman/sidereon/orbits";
import * as positioning from "@neilberkman/sidereon/positioning";

const time = full.ClockInstant.fromUnixSeconds(full.TimeScale.Utc, 0n);
const epoch = orbits.ClockInstant.fromUnixSeconds(orbits.TimeScale.Utc, 0n);
const fix = positioning.ClockInstant.fromUnixSeconds(positioning.TimeScale.Utc, 0n);
epoch.equals(epoch);
fix.equals(fix);
// @ts-expect-error Each clock belongs to one instance.
epoch.equals(fix);
// @ts-expect-error Identical methods do not make clocks interchangeable.
fix.equals(epoch);
// @ts-expect-error The full entry has its own handles too.
time.equals(fix);
// @ts-expect-error The full entry has its own handles too.
epoch.equals(time);

const bytes = new Uint8Array();
const orbit = orbits.loadSp3(bytes);
const source = positioning.loadSp3(bytes);
declare const request: Parameters<typeof source.solveSpp>[0];
positioning.solveSpp(source, request);
source.solveSpp(request);
orbits.meanToEccentric(0.2, 0.01);
// @ts-expect-error The positioning entry does not propagate TLEs.
new positioning.Tle("", "");
// @ts-expect-error The orbits entry has no position solver.
orbits.solveSpp(orbit, request);
// @ts-expect-error Reading an orbit does not require a position solver.
orbit.solveSpp(request);
// @ts-expect-error Simulation requires the full entry.
orbits.simulateScenario("{}");
// @ts-expect-error Simulation requires the full entry.
positioning.simulateScenario("{}");

// Structural mocks and assignment to ordinary coordinate interfaces remain valid.
const station: full.GroundStation = {
  latitudeDeg: 3,
  longitudeDeg: 9,
  altitudeM: 0,
  free() {},
  [Symbol.dispose]() {},
};
const coordinates: { latitudeDeg: number; longitudeDeg: number; altitudeM: number } = station;
void coordinates;

type Expect<T extends true> = T;
type Accepted<Value, Input> = Value extends Input ? true : false;
type Refused<Value, Input> = Value extends Input ? false : true;
type AlmanacInput = ConstructorParameters<typeof orbits.GnssAlmanac>[1][number];
type PFieldInput = Parameters<typeof orbits.decodeCcsdsCuc>[1];
type OrbitInput = orbits.BroadcastOrbitParameters;
type ClockInput = orbits.BroadcastClockParameters["clock"];
type Reference = Parameters<positioning.GeoidGrid["setReference"]>[0];
type Grid = positioning.SppRequest["sbasIono"];
type Weights = positioning.RaimOptions["weights"];
type Thresholds = Parameters<typeof positioning.classifyGeometryQuality>[6];
type Policy = positioning.IonexSlantPolicyLike;
type Series = orbits.ClockSampleSeriesInput;

export type EntryInputs = [
  Expect<Accepted<orbits.AlmanacRecord | orbits.AlmanacRecordInput, AlmanacInput>>,
  Expect<Refused<full.AlmanacRecord, AlmanacInput>>,
  Expect<Accepted<orbits.CcsdsCucPField | orbits.CcsdsCucPFieldInput, PFieldInput>>,
  Expect<Refused<full.CcsdsCucPField, PFieldInput>>,
  Expect<Accepted<orbits.ClockPolynomialJs | orbits.ClockPolynomialInput, ClockInput>>,
  Expect<Refused<full.ClockPolynomialJs, ClockInput>>,
  Expect<Accepted<orbits.ClockSample[] | orbits.ClockSampleInput[], Series>>,
  Expect<Refused<full.ClockSample[], Series>>,
  Expect<
    Accepted<
      orbits.CnavParametersJs | { adotMS: number; deltaN0DotRadS2: number },
      OrbitInput["cnav"]
    >
  >,
  Expect<Refused<full.CnavParametersJs, OrbitInput["cnav"]>>,
  Expect<
    Accepted<orbits.KeplerianElementsJs | orbits.KeplerianElementsInput, OrbitInput["elements"]>
  >,
  Expect<Refused<full.KeplerianElementsJs, OrbitInput["elements"]>>,
  Expect<Accepted<positioning.GeoidReference | positioning.GeoidReferenceInput, Reference>>,
  Expect<Refused<full.GeoidReference, Reference>>,
  Expect<Accepted<positioning.GeometryQualityThresholds | { condCutoff: number }, Thresholds>>,
  Expect<Refused<orbits.GeometryQualityThresholds, Thresholds>>,
  Expect<Accepted<positioning.IonexSlantPolicy | positioning.IonexSlantPolicyInput, Policy>>,
  Expect<Refused<full.IonexSlantPolicy, Policy>>,
  Expect<Accepted<positioning.RaimWeights | positioning.RaimWeightsInput, Weights>>,
  Expect<Accepted<Array<{ satelliteId: string; weight: number }>, Weights>>,
  Expect<Accepted<"unit" | Record<string, number>, Weights>>,
  Expect<Refused<full.RaimWeights, Weights>>,
  Expect<Refused<full.RaimWeights, positioning.FdeRequest["weights"]>>,
  Expect<Accepted<positioning.SbasIonoGrid | positioning.SbasIonoGridInput, Grid>>,
  Expect<Refused<full.SbasIonoGrid, Grid>>,
];

export type Helpers = [
  orbits.Matrix3,
  positioning.Matrix3,
  orbits.NdmTextIssue,
  positioning.SppInputRequest,
  positioning.SppInputRequestArgument,
  positioning.SppNoPolicyRequest,
  positioning.PppCycleSlipPolicy,
  positioning.PppRaimStatus,
  positioning.PppTecErrorKind,
  positioning.SsrReferencePointTag,
  positioning.SsrRtcmIngestReport,
  orbits.ProductSelectionFailure,
  positioning.ProductSelectionFailure,
];
