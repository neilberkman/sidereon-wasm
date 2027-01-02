import * as NodeBindings from "../pkg/sidereon.cjs";
import * as WebBindings from "../pkg/sidereon.js";
import {
  type BrowserExactProductCache,
  type ExactCachePruneReport,
  type ExactCacheSingleFlightOpen,
  type ExactCacheSingleFlightOptions,
  ExactCacheSingleFlightOptionsError,
  ExactCacheSingleFlightOwnershipLostError,
  ExactCacheSingleFlightTimeoutError,
} from "../types/exact-cache.js";
import type {
  EcefToLla,
  AnomalyErrorDetail,
  AstroErrorDetail,
  DataCatalogErrorDetail,
  DomainErrorDetail,
  ElementsErrorDetail,
  EquinoctialErrorDetail,
  ExactCacheErrorDetail,
  ExactFloatDetail,
  FrameDomainErrorDetail,
  PropagationErrorDetail,
  PreciseObservableStateBatch,
  PreciseObservableStateElementResult,
  TimeModelErrorDetail,
  ScenarioErrorDetail,
  CoreErrorExactFloat,
  CoreDtedTileErrorDetail,
  CoreIonexEpochErrorDetail,
  CoreRtcmConversionCause,
  CoreRtcmDepartureDetail,
  CoreRtcmEncodeCause,
  CoreRtcmLnavRecordError,
  CoreRtcmMsmOptionalProblem,
  CoreSbasEncodeCause,
  RtcmGlonassConversionErrorDetail,
  IonexCoverageError,
  IonexCoveragePolicy,
  IonexDiagnosticEpoch,
  IonexHeader,
  IonexMapCube,
  IonexMappingDeclaration,
  IonexMappingFunction,
  IonexMissingNodePolicy,
  IonexMissingNodes,
  IonexNodeGap,
  IonexParseResult,
  IonexSlantBatchResult,
  IonexSlantDelayEvaluation,
  IonexSlantPolicyInput,
  IonexSlantPolicyLike,
  IonexSlantRefusal,
  IonexSlantRequest,
  IonexWarning,
  TecGridEvaluation,
  TecGridSamples,
  TecGridSamplesInput,
  TecSample,
  BiasError,
  BiasNoticeDetail,
} from "../types/sidereon-extra.js";
import type {
  InertialImuSampleInput,
  InertialImuSpec,
  InertialMechanizationInput,
  InertialNavState,
  InertialNavStateInput,
  InertialSimulatorOptions,
  StationDisplacementRequest,
  StationDisplacementResult,
  StationDisplacementBatchRequest,
  StationDisplacementBatchRow,
  InertialQuaternion,
  InertialErrorDetail,
  InertialMechanizationConfig,
  InertialRateRandomWalk,
  TideErrorDetail,
} from "../types/sidereon-extra.js";
import { ImuGrade, StationTideConstants } from "../pkg/sidereon.js";
import type {
  IonexHeader as NodeIonexHeader,
  IonexMapCube as NodeIonexMapCube,
  IonexParseResult as NodeIonexParseResult,
  IonexSlantBatchResult as NodeIonexSlantBatchResult,
  IonexSlantDelayEvaluation as NodeIonexSlantDelayEvaluation,
  IonexSlantRequest as NodeIonexSlantRequest,
  TecGridEvaluation as NodeTecGridEvaluation,
  TecGridSamples as NodeTecGridSamples,
  TecSample as NodeTecSample,
} from "../pkg/sidereon.cjs";

type Equal<Left, Right> =
  (<Value>() => Value extends Left ? 1 : 2) extends <Value>() => Value extends Right ? 1 : 2
    ? true
    : false;
type Assert<Condition extends true> = Condition;
type IsAny<Value> = 0 extends 1 & Value ? true : false;

type _WebOrbitFitReturn = Assert<
  Equal<ReturnType<typeof WebBindings.fitPreciseEphemerisSampleOrbit>, WebBindings.OrbitFitReport>
>;
type _NodeOrbitFitReturn = Assert<
  Equal<ReturnType<typeof NodeBindings.fitPreciseEphemerisSampleOrbit>, NodeBindings.OrbitFitReport>
>;
type _WebOrbitFitOptionsNotAny = Assert<
  Equal<IsAny<Parameters<typeof WebBindings.fitPreciseEphemerisSampleOrbit>[2]>, false>
>;
type _NodeOrbitFitSamplesNotAny = Assert<
  Equal<IsAny<Parameters<typeof NodeBindings.fitPreciseEphemerisSampleOrbit>[0]>, false>
>;
type ExpectedDllJitterOptions = {
  cn0DbHz: number;
  loopBandwidthHz: number;
  integrationTimeS: number;
  correlatorSpacingChips: number;
  receiverBandwidthHz: number;
};
type ExpectedDllJitterResult = {
  seconds: number;
  chips: number;
  meters: number;
  squaringLoss: number;
};
type ExpectedMultipathEnvelopeOptions = {
  multipathToDirectRatio: number;
  correlatorSpacingChips: number;
  receiverBandwidthHz: number;
};
type ExpectedMultipathEnvelopePoint = {
  delayChips: number;
  delayS: number;
  inPhaseChips: number;
  inPhaseS: number;
  inPhaseM: number;
  antiPhaseChips: number;
  antiPhaseS: number;
  antiPhaseM: number;
  runningAverageChips: number;
  runningAverageS: number;
  runningAverageM: number;
};

type _WebDllOptionsMatchRuntime = Assert<
  Equal<
    Parameters<WebBindings.SignalAnalysisModulation["dllThermalNoiseJitter"]>[0],
    ExpectedDllJitterOptions
  >
>;
type _NodeDllOptionsMatchRuntime = Assert<
  Equal<
    Parameters<NodeBindings.SignalAnalysisModulation["dllThermalNoiseJitter"]>[0],
    ExpectedDllJitterOptions
  >
>;
type _WebDllResultMatchesRuntime = Assert<
  Equal<
    ReturnType<WebBindings.SignalAnalysisModulation["dllThermalNoiseJitter"]>,
    ExpectedDllJitterResult
  >
>;
type _NodeDllResultMatchesRuntime = Assert<
  Equal<
    ReturnType<NodeBindings.SignalAnalysisModulation["dllThermalNoiseJitter"]>,
    ExpectedDllJitterResult
  >
>;
type _WebMultipathOptionsMatchRuntime = Assert<
  Equal<
    Parameters<WebBindings.SignalAnalysisModulation["multipathErrorEnvelope"]>[0],
    ExpectedMultipathEnvelopeOptions
  >
>;
type _NodeMultipathOptionsMatchRuntime = Assert<
  Equal<
    Parameters<NodeBindings.SignalAnalysisModulation["multipathErrorEnvelope"]>[0],
    ExpectedMultipathEnvelopeOptions
  >
>;
type _WebMultipathResultMatchesRuntime = Assert<
  Equal<
    ReturnType<WebBindings.SignalAnalysisModulation["multipathErrorEnvelope"]>,
    ExpectedMultipathEnvelopePoint[]
  >
>;
type _NodeMultipathResultMatchesRuntime = Assert<
  Equal<
    ReturnType<NodeBindings.SignalAnalysisModulation["multipathErrorEnvelope"]>,
    ExpectedMultipathEnvelopePoint[]
  >
>;

type _ExactCachePruneReturn = Assert<
  Equal<Awaited<ReturnType<BrowserExactProductCache["prune"]>>, ExactCachePruneReport>
>;
type _ExactCachePruneNeedsOptions = Assert<
  Equal<Parameters<BrowserExactProductCache["prune"]>["length"], 1>
>;
type _ExactCacheOpenReturn = Assert<
  Equal<
    Awaited<ReturnType<BrowserExactProductCache["openSingleFlight"]>>,
    ExactCacheSingleFlightOpen
  >
>;
type ExactCacheSingleFlightDecision =
  { action: "wait"; delayMs: number } | { action: "takeover" } | { action: "timeout" };
type _WebExactCacheSingleFlightDecision = Assert<
  Equal<
    ReturnType<WebBindings.ExactCacheSingleFlightWait["observe"]>,
    ExactCacheSingleFlightDecision
  >
>;
type _NodeExactCacheSingleFlightDecision = Assert<
  Equal<
    ReturnType<NodeBindings.ExactCacheSingleFlightWait["observe"]>,
    ExactCacheSingleFlightDecision
  >
>;
type _WebExactCacheSingleFlightDecisionNotAny = Assert<
  Equal<IsAny<ReturnType<WebBindings.ExactCacheSingleFlightWait["observe"]>>, false>
>;
type _NodeExactCacheSingleFlightDecisionNotAny = Assert<
  Equal<IsAny<ReturnType<NodeBindings.ExactCacheSingleFlightWait["observe"]>>, false>
>;
type _WebSp3ObservableBatch = Assert<
  Equal<ReturnType<WebBindings.Sp3["observableStatesAtJ2000S"]>, PreciseObservableStateBatch>
>;
type _NodeSp3ObservableBatch = Assert<
  Equal<ReturnType<NodeBindings.Sp3["observableStatesAtJ2000S"]>, PreciseObservableStateBatch>
>;
type _WebObservableElementDetail = Assert<
  Equal<PreciseObservableStateElementResult["detail"], WebBindings.ObservablesErrorDetail | null>
>;
type _TimeModelErrorDetail = Assert<
  Equal<
    TimeModelErrorDetail,
    {
      kind: "INVALID_INPUT";
      field: string;
      reason: string;
      message: string;
    }
  >
>;
type _TimeOffsetErrorDetail = Assert<
  Equal<
    WebBindings.TimeOffsetErrorDetail,
    | {
        readonly family: "TimeOffsetError";
        readonly kind: "EPOCH_REQUIRED";
        readonly message: string;
        readonly scale: "UTC" | "GLONASST";
      }
    | {
        readonly family: "TimeOffsetError";
        readonly kind: "UNSUPPORTED";
        readonly message: string;
        readonly scale: "TCG" | "TDB" | "TCB";
      }
    | {
        readonly family: "TimeOffsetError";
        readonly kind: "NON_FINITE_EPOCH";
        readonly message: string;
        readonly scale: "UTC" | "GLONASST";
      }
  >
>;
type _TimeModelCoreErrorDetail = Assert<
  Equal<
    WebBindings.TimeModelCoreErrorDetail,
    {
      readonly family: "TimeModelError";
      readonly kind: "TIME_MODEL_INVALID_INPUT";
      readonly message: string;
      readonly field: string;
      readonly reason: string;
    }
  >
>;
const inertialStateInput: InertialNavStateInput = {
  tJ2000S: 0,
  positionEcefM: [6_378_137, 0, 0],
  velocityEcefMps: [0, 0, 0],
  attitudeBodyToEcef: [
    [1, 0, 0],
    [0, 1, 0],
    [0, 0, 1],
  ],
};
const inertialSampleInput: InertialImuSampleInput = {
  kind: "increment",
  tJ2000S: 1,
  deltaVelocityMps: [0, 0, 0],
  deltaThetaRad: [0, 0, 0],
  dtS: 1,
};
const inertialSpec: InertialImuSpec = {
  accelVrwMpsSqrtS: 0,
  gyroArwRadSqrtS: 0,
  accelBiasInstabMps2: 0,
  gyroBiasInstabRps: 0,
  accelBiasTauS: 1,
  gyroBiasTauS: 1,
};
const inertialOptions: InertialSimulatorOptions = { output: "increment", seed: 7n };
const stationDisplacementRequest: StationDisplacementRequest = {
  stationEcefM: [6_378_137, 0, 0],
  year: 2020,
  month: 1,
  day: 1,
  hour: 0,
  minute: 0,
  second: 0,
  constants: StationTideConstants.Conventions,
  validity: "strict",
};
const stationDisplacementResult: StationDisplacementResult = {
  ecefM: [0, 0, 0],
  solidEarthTideEcefM: null,
  poleTideEcefM: null,
  oceanLoadingEcefM: null,
  degraded: null,
};
const inertialQuaternion: InertialQuaternion = { w: 1, x: 0, y: 0, z: 0 };
const inertialFailure: InertialErrorDetail = { kind: "NON_MONOTONIC_SAMPLE" };
const mechanizationInput: InertialMechanizationInput = {
  state: inertialStateInput,
  increment: { tJ2000S: 1, deltaVelocityMps: [0, 0, 0], deltaThetaRad: [0, 0, 0], dtS: 1 },
};
const tideBatchRequest: StationDisplacementBatchRequest = {
  stationEcefM: [6_378_137, 0, 0],
  epochs: [{ year: 2020, month: 1, day: 1, hour: 0, minute: 0, second: 0 }],
};
const tideBatchRow: StationDisplacementBatchRow = {
  index: 0,
  value: stationDisplacementResult,
  error: null,
};
const mechanizationConfig: InertialMechanizationConfig = { coningCorrection: "off" };
const randomWalk: InertialRateRandomWalk = { accelMps2SqrtS: 0.01, gyroRpsSqrtS: 0.001 };
const typedTideRefusal: TideErrorDetail = {
  kind: "TIME_SCALE",
  coverage: { kind: "OUTSIDE_COVERAGE", reason: "AFTER_COVERAGE" },
  message: "outside coverage",
};
void inertialStateInput;
void inertialSampleInput;
void inertialSpec;
void inertialOptions;
void stationDisplacementRequest;
void stationDisplacementResult;
void inertialQuaternion;
void inertialFailure;
void mechanizationInput;
void tideBatchRequest;
void tideBatchRow;
void mechanizationConfig;
void randomWalk;
void typedTideRefusal;
const inertialMechanizer = new WebBindings.StrapdownMechanizer(inertialStateInput);
const propagatedInertialState: InertialNavState = inertialMechanizer.propagate(inertialSampleInput);
inertialMechanizer.setImuErrorModel({
  bias: { accelMps2: [0, 0, 0], gyroRps: [0, 0, 0] },
  calibration: {
    accelScaleMisalignment: [
      [0, 0, 0],
      [0, 0, 0],
      [0, 0, 0],
    ],
    gyroScaleMisalignment: [
      [0, 0, 0],
      [0, 0, 0],
      [0, 0, 0],
    ],
  },
});
inertialMechanizer.setConfig(mechanizationConfig);
const imuSimulator = new WebBindings.ImuSimulator(inertialSpec, inertialOptions);
const simulatorBias: { accelMps2: [number, number, number]; gyroRps: [number, number, number] } =
  imuSimulator.bias();
const imuBatch = WebBindings.simulateImuSamplesFromIncrements(
  [{ tJ2000S: 1, deltaVelocityMps: [0, 0, 0], deltaThetaRad: [0, 0, 0], dtS: 1 }],
  inertialSpec,
  inertialOptions,
);
const stationResult: StationDisplacementResult = WebBindings.stationTideDisplacement(
  stationDisplacementRequest,
);
const attitudeQuaternion: InertialQuaternion = WebBindings.dcmToQuaternion(
  inertialStateInput.attitudeBodyToEcef,
);
const stateFromIncrement: InertialNavState = WebBindings.mechanizeEcef(mechanizationInput);
const tideBatch: StationDisplacementBatchRow[] =
  WebBindings.stationTideDisplacementBatch(tideBatchRequest);
const memsSpec: InertialImuSpec = WebBindings.imuSpecPreset(ImuGrade.Mems);
const gravityConstants = WebBindings.wgs84GravityConstants();
const generatedRandomWalk: InertialRateRandomWalk = WebBindings.imuRateRandomWalk(0.01, 0.001);
void propagatedInertialState;
void imuBatch;
void stationResult;
void attitudeQuaternion;
void stateFromIncrement;
void tideBatch;
void memsSpec;
void gravityConstants;
void generatedRandomWalk;
inertialMechanizer.free();
imuSimulator.free();
void simulatorBias;
const exactCacheSingleFlightOptions: ExactCacheSingleFlightOptions = {
  pollIntervalMs: 50,
  heartbeatIntervalMs: 5_000,
  livenessTimeoutMs: 30_000,
  waitTimeoutMs: 1_800_000,
};
const exactCacheOptionsError: TypeError = new ExactCacheSingleFlightOptionsError();
const exactCacheTimeoutError: Error = new ExactCacheSingleFlightTimeoutError();
const exactCacheOwnershipError: Error = new ExactCacheSingleFlightOwnershipLostError();
void exactCacheSingleFlightOptions;
void exactCacheOptionsError;
void exactCacheTimeoutError;
void exactCacheOwnershipError;

type WebNtripConfig = ConstructorParameters<typeof WebBindings.NtripClientMachine>[0];
type NodeNtripConfig = ConstructorParameters<typeof NodeBindings.NtripClientMachine>[0];
type WebTrackConfig = ConstructorParameters<typeof WebBindings.TrackFilterConfig>[0];
type NodeTrackConfig = ConstructorParameters<typeof NodeBindings.TrackFilterConfig>[0];

type _WebNtripConfigIsTyped = Assert<Equal<WebNtripConfig, WebBindings.NtripConfig>>;
type _NodeNtripConfigIsTyped = Assert<Equal<NodeNtripConfig, NodeBindings.NtripConfig>>;
type _WebTrackConfigIsTyped = Assert<Equal<WebTrackConfig, WebBindings.TrackFilterConfigInput>>;
type _NodeTrackConfigIsTyped = Assert<Equal<NodeTrackConfig, NodeBindings.TrackFilterConfigInput>>;
type _WebTrackFromPositionIsTyped = Assert<
  Equal<
    [
      Parameters<typeof WebBindings.TrackFilter.fromPosition>[0],
      Parameters<typeof WebBindings.TrackFilterConfig.fromPosition>[0],
    ],
    [WebBindings.TrackFilterFromPositionInput, WebBindings.TrackFilterFromPositionInput]
  >
>;
type _NodeTrackFromPositionIsTyped = Assert<
  Equal<
    [
      Parameters<typeof NodeBindings.TrackFilter.fromPosition>[0],
      Parameters<typeof NodeBindings.TrackFilterConfig.fromPosition>[0],
    ],
    [NodeBindings.TrackFilterFromPositionInput, NodeBindings.TrackFilterFromPositionInput]
  >
>;
type _WebTrackStateIsTyped = Assert<
  Equal<WebBindings.TrackFilter["state"], WebBindings.TrackState>
>;
type _NodeTrackStateIsTyped = Assert<
  Equal<NodeBindings.TrackFilter["state"], NodeBindings.TrackState>
>;
type _WebTrackPredictionIsTyped = Assert<
  Equal<ReturnType<WebBindings.TrackFilter["predict"]>, WebBindings.TrackPrediction>
>;
type _NodeTrackPredictionIsTyped = Assert<
  Equal<ReturnType<NodeBindings.TrackFilter["predictRecorded"]>, NodeBindings.TrackPrediction>
>;
type _WebTrackPositionInnovationInputIsTyped = Assert<
  Equal<
    Parameters<WebBindings.TrackFilter["positionInnovation"]>[0],
    WebBindings.TrackPositionObservationInput
  >
>;
type _NodeTrackStateInnovationInputIsTyped = Assert<
  Equal<
    Parameters<NodeBindings.TrackFilter["stateInnovation"]>[0],
    NodeBindings.TrackStateObservationInput
  >
>;
type _WebTrackInnovationIsTyped = Assert<
  Equal<ReturnType<WebBindings.TrackFilter["positionInnovation"]>, WebBindings.TrackInnovation>
>;
type _NodeTrackInnovationIsTyped = Assert<
  Equal<ReturnType<NodeBindings.TrackFilter["stateInnovation"]>, NodeBindings.TrackInnovation>
>;
type _WebTrackUpdateIsTyped = Assert<
  Equal<ReturnType<WebBindings.TrackFilter["updatePosition"]>, WebBindings.TrackUpdate>
>;
type _NodeTrackUpdateIsTyped = Assert<
  Equal<ReturnType<NodeBindings.TrackFilter["updateState"]>, NodeBindings.TrackUpdate>
>;
type _WebTrackGatedUpdateIsTyped = Assert<
  Equal<ReturnType<WebBindings.TrackFilter["updatePositionGated"]>, WebBindings.TrackGatedUpdate>
>;
type _NodeTrackGatedUpdateIsTyped = Assert<
  Equal<
    ReturnType<NodeBindings.TrackFilter["updatePositionGatedRecorded"]>,
    NodeBindings.TrackGatedUpdate
  >
>;
type _WebTrackConfigObjectIsTyped = Assert<
  Equal<ReturnType<WebBindings.TrackFilterConfig["toObject"]>, WebBindings.TrackFilterConfigObject>
>;
type _NodeTrackConfigObjectIsTyped = Assert<
  Equal<
    ReturnType<NodeBindings.TrackFilterConfig["toObject"]>,
    NodeBindings.TrackFilterConfigObject
  >
>;

const webContentStart: WebBindings.Sp3ContentStartConvention =
  WebBindings.sp3ContentStartConvention("gfz_ult", 2022, 9, 7, "0300");
const nodeContentStart: NodeBindings.Sp3ContentStartConvention =
  NodeBindings.sp3ContentStartConvention("gfz_ult", 2022, 9, 7, "0300");
const webContentStartOffset: bigint = WebBindings.sp3ContentStartOffsetSeconds(webContentStart);
const nodeContentStartOffset: bigint = NodeBindings.sp3ContentStartOffsetSeconds(nodeContentStart);
const webSupportedSamples: string[] = WebBindings.supportedSamples(
  "gfz_ult",
  "sp3",
  2021,
  5,
  15,
  "0000",
);
const nodeSupportedSamples: string[] = NodeBindings.supportedSamples(
  "gfz_ult",
  "sp3",
  2021,
  5,
  15,
  "0000",
);
void webContentStartOffset;
void nodeContentStartOffset;
void webSupportedSamples;
void nodeSupportedSamples;

const sourceSensors: WebBindings.SourceSensor[] = [
  { positionM: [0, 0] },
  { positionM: new Float64Array([1, 0]), propagationSpeedMS: 343 },
  { positionM: [0, 1] },
];
const sourceArrivalTimes = new Float64Array([1, 2, 3]);
const sourceOptions: WebBindings.SourceLocateOptions = {
  mode: "toa",
  timingSigmaS: 0.001,
  includeInfluence: false,
};
const webSourceSolution: WebBindings.SourceSolution = WebBindings.locateSource(
  sourceSensors,
  sourceArrivalTimes,
  343,
  sourceOptions,
);
const nodeSourceSolution: NodeBindings.SourceSolution = NodeBindings.locateSource(
  sourceSensors,
  sourceArrivalTimes,
  343,
  { includeInfluence: true },
);
const webSourceRows: WebBindings.SourceLocateBatchEntry[] = WebBindings.locateSourceBatch(
  sourceSensors,
  [sourceArrivalTimes, [1, 2, 3]],
  343,
  sourceOptions,
);
const nodeSourceRows: NodeBindings.SourceLocateBatchEntry[] = NodeBindings.locateSourceBatch(
  sourceSensors,
  [],
  343,
);
for (const row of [...webSourceRows, ...nodeSourceRows]) {
  if (row.ok) {
    const positionM: number[] = row.solution.positionM;
    void positionM;
  } else {
    const name: "RangeError" | "TypeError" | "Error" = row.detail.name;
    const text: string = row.error;
    void [name, text];
    if (row.detail.kind === "DID_NOT_CONVERGE") void row.detail.status.toFixed();
  }
}
// @ts-expect-error a batch takes a list of events, not the times of one
void (() => NodeBindings.locateSourceBatch(sourceSensors, sourceArrivalTimes, 343));
// @ts-expect-error there is no option for threads
void (() => NodeBindings.locateSourceBatch(sourceSensors, [], 343, { parallel: true }));
const webSourceSeed: WebBindings.SourceInitialGuess = WebBindings.closedFormInitialGuess(
  sourceSensors,
  sourceArrivalTimes,
  343,
  WebBindings.sourceSolveModeToa(),
);
const nodeLegacySourceSeed: NodeBindings.SourceInitialGuess = NodeBindings.chanHoInitialGuess(
  sourceSensors,
  sourceArrivalTimes,
  343,
  NodeBindings.sourceSolveModeTdoa(0),
);
const influenceScore: number = webSourceSolution.perSensorInfluence[0].score;
void webSourceSolution;
void nodeSourceSolution;
void webSourceSeed;
void nodeLegacySourceSeed;
void influenceScore;

type ExpectedStencilExtent = { beforeS: number; afterS: number };
type ExpectedContinuityVerdict = (
  fromJ2000S: number,
  throughJ2000S: number,
  orbitClass?: WebBindings.Sp3SpeedBoundInput | null,
  residualToleranceM?: number | null,
  gapThresholdFactor?: number | null,
  orbitResidualTolerance?: WebBindings.Sp3OrbitResidualTolerance | null,
) => WebBindings.WindowContinuityVerdict;
type ExpectedMergeContinuityVerdict = (
  fromJ2000S: number,
  throughJ2000S: number,
) => WebBindings.WindowContinuityVerdict | null;
type ExpectedNodeMergeContinuityVerdict = (
  fromJ2000S: number,
  throughJ2000S: number,
) => NodeBindings.WindowContinuityVerdict | null;
// One variable takes the verdict of a merge and that of a product.
declare const mergeReport: NodeBindings.Sp3MergeReport;
declare const continuityProduct: NodeBindings.Sp3;
let eitherVerdict = mergeReport.continuityVerdict(0, 1);
eitherVerdict ??= continuityProduct.continuityVerdict(0, 1);
const verdictViolations: NodeBindings.MergeContinuityViolation[] | undefined =
  eitherVerdict.report.violations;
void verdictViolations;
type ExpectedNextIssueDue = (
  center: string,
  content: string,
  now: Date,
) => WebBindings.NominalIssue;
type ExpectedNodeNextIssueDue = (
  center: string,
  content: string,
  now: Date,
) => NodeBindings.NominalIssue;

type _WebStencilExtent = Assert<
  Equal<ReturnType<WebBindings.Sp3["stencilExtent"]>, ExpectedStencilExtent>
>;
type _NodeStencilExtent = Assert<
  Equal<ReturnType<NodeBindings.Sp3["stencilExtent"]>, ExpectedStencilExtent>
>;
type _WebContinuityVerdict = Assert<
  Equal<WebBindings.Sp3["continuityVerdict"], ExpectedContinuityVerdict>
>;
type _NodeContinuityVerdict = Assert<
  Equal<NodeBindings.Sp3["continuityVerdict"], ExpectedContinuityVerdict>
>;
type _WebMergeContinuityVerdict = Assert<
  Equal<WebBindings.Sp3MergeReport["continuityVerdict"], ExpectedMergeContinuityVerdict>
>;
type _NodeMergeContinuityVerdict = Assert<
  Equal<NodeBindings.Sp3MergeReport["continuityVerdict"], ExpectedNodeMergeContinuityVerdict>
>;
type ExpectedClockOmissionReason =
  "datum_not_observable" | "preferred_source_without_clock" | "no_consensus";
type ExpectedDroppedEpochReason = "off_target_grid" | "not_on_tick_axis";
type _WebClockOmissionReason = Assert<
  Equal<WebBindings.Sp3ClockOmission["reason"], ExpectedClockOmissionReason>
>;
type _NodeClockOmissionReason = Assert<
  Equal<NodeBindings.Sp3ClockOmission["reason"], ExpectedClockOmissionReason>
>;
type _WebDroppedEpochReason = Assert<
  Equal<WebBindings.Sp3DroppedInputEpoch["reason"], ExpectedDroppedEpochReason>
>;
type _NodeDroppedEpochReason = Assert<
  Equal<NodeBindings.Sp3DroppedInputEpoch["reason"], ExpectedDroppedEpochReason>
>;
type _WebOmittedEpochs = Assert<
  Equal<WebBindings.Sp3MergeReport["omittedEpochsJ2000Seconds"], Float64Array>
>;
type _NodeOmittedEpochs = Assert<
  Equal<NodeBindings.Sp3MergeReport["omittedEpochsJ2000Seconds"], Float64Array>
>;
type _WebMergeContinuity = Assert<
  Equal<WebBindings.Sp3MergeReport["continuity"], WebBindings.MergeContinuityReport | null>
>;
type _NodeMergeContinuity = Assert<
  Equal<NodeBindings.Sp3MergeReport["continuity"], NodeBindings.MergeContinuityReport | null>
>;
type _WebMergeProvenance = Assert<
  Equal<WebBindings.Sp3MergeReport["provenance"], WebBindings.MergeProvenance | null>
>;
type _NodeMergeProvenance = Assert<
  Equal<NodeBindings.Sp3MergeReport["provenance"], NodeBindings.MergeProvenance | null>
>;
type _WebMergeProvenanceOption = Assert<
  Equal<WebBindings.Sp3MergeOptions["provenance"], "summary" | "full" | null | undefined>
>;
type _WebNextIssueDue = Assert<Equal<typeof WebBindings.nextIssueDue, ExpectedNextIssueDue>>;
type _NodeNextIssueDue = Assert<Equal<typeof NodeBindings.nextIssueDue, ExpectedNodeNextIssueDue>>;

const webNominalIssue: WebBindings.NominalIssue = WebBindings.nextIssueDue(
  "igs_ult",
  "sp3",
  new Date("2026-08-04T02:59:59Z"),
);
const nodeNominalIssue: NodeBindings.NominalIssue = NodeBindings.nextIssueDue(
  "igs_ult",
  "sp3",
  new Date("2026-08-04T02:59:59Z"),
);
const webDueAt: Date = webNominalIssue.dueAt;
const nodeDueAt: Date = nodeNominalIssue.dueAt;
const webIdentity: WebBindings.GnssProductIdentity = webNominalIssue.identity;
const nodeIdentity: NodeBindings.GnssProductIdentity = nodeNominalIssue.identity;
const webObserved: WebBindings.NominalCoverageInterval | null = webNominalIssue.covers.observed;
const nodePredicted: NodeBindings.NominalCoverageInterval | null =
  nodeNominalIssue.covers.predicted;
const mergeOptions: WebBindings.Sp3MergeOptions = {
  verifyContinuity: { orbitClass: null, residualToleranceM: 0.5 },
};
const openIdentity = nodeIdentity.withoutFormatVersion();
const statedIdentity: NodeBindings.GnssProductIdentity = nodeIdentity.withFormatVersion("SP3-d");
const alternatives: NodeBindings.GnssProductIdentity[] = openIdentity.cacheLookupAlternatives();
const satisfied: boolean = openIdentity.isSatisfiedBy(statedIdentity);
const served: boolean = openIdentity.isServedByCached("direct", "nasa_cddis", statedIdentity);
const relpath: string = statedIdentity.cacheProductRelpath("direct");
const layoutRoot: string = NodeBindings.productCacheLayoutRoot();
const requestTarget: NodeBindings.ProductRequestTarget = NodeBindings.productRequestTarget(
  "nasa_cddis",
  "https://cddis.nasa.gov/archive/a",
);
const redirectTarget: WebBindings.ProductRequestTarget = WebBindings.resolveProductRedirect(
  "nasa_cddis",
  requestTarget.url,
  null,
  NodeBindings.maxProductRedirects(),
);
const sourceAction: "continue" | "stop" = NodeBindings.catalogSourceAction("notPublished");
const sourceSummary: NodeBindings.ProductSourceSummary | null =
  NodeBindings.summarizeCatalogSources(["retired", "unavailable"]);
const centerFailed: boolean = NodeBindings.centerAbsenceIsFailure("http_status");
NodeBindings.centerAbsenceIsFailure("authentication_failed");
// @ts-expect-error a failure of the own cache is no reason for an absent center
NodeBindings.centerAbsenceIsFailure("cache_write_failure");
const failureKinds: NodeBindings.AcquisitionFailureKind[] = NodeBindings.acquisitionFailureKinds();
const failureOfStatus: {
  kind: NodeBindings.AcquisitionFailureKind;
  detail: NodeBindings.TransportFailureDetail | null;
} | null = NodeBindings.acquisitionFailureFromStatus(503, false);
const failureOutcome: NodeBindings.ProductSourceOutcome = NodeBindings.acquisitionFailureOutcome({
  kind: "transport_failure",
  source: "direct",
  detail: "timeout",
});
const walkStep: NodeBindings.CandidateWalkStep = NodeBindings.candidateWalkStep(2, 2, [
  { candidate: 0, source: 0, outcome: "loginFailed" },
  { candidate: 0, source: 1, outcome: "delivered" },
  { candidate: 1, source: 1, outcome: "cacheFailed" },
]);
if (walkStep.kind === "exhausted") {
  const firstFailure: number | null = walkStep.failure;
  void firstFailure;
}
// @ts-expect-error an attempt states its outcome
NodeBindings.candidateWalkStep(1, 1, [{ candidate: 0, source: 0 }]);
void [failureKinds, failureOfStatus, failureOutcome];
type _AbsenceReason = Assert<
  Equal<
    NodeBindings.CenterAbsenceReason,
    | "no_candidate"
    | "catalog_unavailable"
    | "unclassified"
    | "authentication_required"
    | "authentication_failed"
    | "authorization_denied"
    | "product_not_published"
    | "retired_endpoint"
    | "redirect_policy_failure"
    | "malformed_url"
    | "transport_failure"
    | "http_client_failure"
    | "http_status"
    | "invalid_content_type"
    | "error_document"
    | "content_length_mismatch"
    | "download_size_exceeded"
    | "checksum_mismatch"
    | "decompression_failure"
    | "product_validation_failure"
    | "offline_cache_miss"
    | "unsupported_distribution"
    | "unclassified_failure"
  >
>;
// @ts-expect-error a source outcome is one of the listed names
NodeBindings.catalogSourceAction("missing");
const issuePlan = new NodeBindings.CommonIssuePlan(["igs_ult", "esa_ult"], new Date(), "all");
const issueStep: NodeBindings.CommonIssueStep = issuePlan.step();
if (issueStep.kind === "probe") issuePlan.record(issueStep, "available");
else if (issueStep.kind === "selected") void issueStep.available.length;
void [alternatives, satisfied, served, relpath, layoutRoot];
void [redirectTarget, sourceAction, sourceSummary, centerFailed];
void webDueAt;
void nodeDueAt;
void webIdentity;
void nodeIdentity;
void webObserved;
void nodePredicted;
void mergeOptions;

const webExactEpoch = WebBindings.ExactEpoch.fromCivil(2000, 1, 1, 12, 0, 0.1);
const nodeExactEpoch = NodeBindings.ExactEpoch.fromCivil(2000, 1, 1, 12, 0, 0.1);
const webExactQuery = WebBindings.ExactEpochQuery.fromEpoch(webExactEpoch).addBinarySeconds(0.25);
const nodeExactQuery =
  NodeBindings.ExactEpochQuery.fromEpoch(nodeExactEpoch).subtractBinarySeconds(0.25);
const webExactParts: [bigint, bigint, bigint, number] = [
  webExactEpoch.wholeSeconds,
  webExactEpoch.attoseconds,
  webExactEpoch.subAttosecondDigits,
  webExactEpoch.subAttosecondPlaces,
];
const nodeExactElapsed: number = nodeExactQuery.secondsSince(nodeExactEpoch.asQuery());
const webEpochCompare: number = webExactEpoch.compare(WebBindings.ExactEpoch.j2000());
const webEpochFromJ2000: WebBindings.ExactEpoch = WebBindings.ExactEpoch.j2000();
const webDecimalOffset: WebBindings.ExactEpoch = webEpochFromJ2000.checkedAddSeconds(0.125);
const nodeEpochElapsed: number = nodeExactQuery.secondsSinceEpoch(nodeExactEpoch);
const attosecondsPerSecond: bigint = WebBindings.exactEpochAttosecondsPerSecond();
const webExactSolve: typeof WebBindings.solveWithExactEpoch = WebBindings.solveWithExactEpoch;
const webSsrExactSpp: typeof WebBindings.solveSppWithSsrExactEpoch =
  WebBindings.solveSppWithSsrExactEpoch;
const webSsrPppFloat: typeof WebBindings.solvePppFloatWithSsr = WebBindings.solvePppFloatWithSsr;
const webSsrPppFixed: typeof WebBindings.solvePppFixedWithSsr = WebBindings.solvePppFixedWithSsr;
const webAccuracySidecars: typeof WebBindings.sp3PreciseEphemerisAccuracySamples =
  WebBindings.sp3PreciseEphemerisAccuracySamples;
const navicMessage: WebBindings.RtcmMessageInput = {
  type: "navicEphemeris",
  satelliteId: 1,
  weekNumber: 0,
  aF0: 0,
  aF1: 0,
  aF2: 0,
  ura: 0,
  tOc: 0,
  tGd: 0,
  deltaN: 0,
  iodec: 0,
  reserved: 0,
  l5Flag: false,
  sFlag: false,
  cUc: 0,
  cUs: 0,
  cIc: 0,
  cIs: 0,
  cRc: 0,
  cRs: 0,
  idot: 0,
  m0: 0n,
  tOe: 0,
  eccentricity: 0n,
  sqrtA: 0n,
  omega0: 0n,
  omega: 0n,
  omegaDot: 0,
  i0: 0n,
  spareDf544: 0,
  spareDf545: 0,
};
const legacyMessage: WebBindings.RtcmMessageInput = {
  type: "legacyObservations",
  messageNumber: 1002,
  referenceStationId: 0,
  epochTime: 0,
  synchronousGnss: false,
  satelliteCount: 0,
  divergenceFreeSmoothing: false,
  smoothingInterval: 0,
  satellites: [],
};
const projectionMessage: WebBindings.RtcmMessageInput = {
  type: "projection",
  systemId: 1,
  projectionType: 3,
  parameters: {
    kind: "naturalOrigin",
    latitude: 0n,
    longitude: 0n,
    addScale: 0,
    falseEasting: 0n,
    falseNorthing: 0n,
  },
};
const nodeAccuracyFactory: typeof NodeBindings.preciseEphemerisSamplesFromSamplesWithAccuracy =
  NodeBindings.preciseEphemerisSamplesFromSamplesWithAccuracy;
type _CubicClockSamples = Assert<
  Equal<
    Parameters<typeof WebBindings.preciseEphemerisSamplesFromCubicClockSamples>,
    Parameters<typeof WebBindings.preciseEphemerisSamplesFromSamples>
  >
>;
type _CubicClockAccuracySamples = Assert<
  Equal<
    Parameters<typeof NodeBindings.preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy>,
    Parameters<typeof NodeBindings.preciseEphemerisSamplesFromSamplesWithAccuracy>
  >
>;
type _CubicClockSource = Assert<
  Equal<
    ReturnType<typeof NodeBindings.preciseEphemerisSamplesFromCubicClockSamples>,
    NodeBindings.PreciseEphemerisSampleSource
  >
>;
const webSsrPolicy: typeof WebBindings.SsrCorrectionSizePolicy.Strict =
  WebBindings.SsrCorrectionSizePolicy.Strict;
type _WebSp3Accuracy = Assert<
  Equal<ReturnType<WebBindings.Sp3["recordAccuracy"]>, Sp3RecordAccuracy>
>;
type _NodeSp3RawAccuracy = Assert<
  Equal<ReturnType<NodeBindings.Sp3["recordAccuracyCodes"]>, Sp3RawRecordAccuracy>
>;
type _AccuracyOutcome = Assert<
  Equal<Extract<Sp3AccuracyValue, { kind: "known" }>["value"], number>
>;
type _AccuracySampleEpoch = Assert<Equal<Sp3PreciseEphemerisAccuracySample["epoch"], number>>;
type _AccuracySampleHasLosslessInstant = Assert<
  Equal<
    Sp3PreciseEphemerisAccuracySample["instant"]["representation"]["kind"],
    "julianDate" | "nanos"
  >
>;
type _SampleInstantNanosAreExactText = Assert<
  Equal<
    Extract<
      NonNullable<Sp3PreciseEphemerisSample["instant"]>["representation"],
      { kind: "nanos" }
    >["nanos"],
    string
  >
>;
type _SamplePositionAxes = Assert<
  Equal<Sp3PreciseEphemerisSample["positionEcefM"], [number, number, number]>
>;
type _AccuracyErrorKind = Assert<
  Equal<
    PreciseSamplesErrorDetail["kind"],
    | "EMPTY"
    | "SINGLE_SAMPLE_SATELLITE"
    | "NON_MONOTONIC_EPOCHS"
    | "MIXED_TIME_SCALES"
    | "EPOCH_NOT_REPRESENTABLE"
    | "NON_FINITE_SAMPLE"
    | "ACCURACY_SAMPLES_MISMATCH"
    | "INVALID_ACCURACY_VALUE"
    | "UNKNOWN"
  >
>;
type _SsrOversizedSource = Assert<
  Equal<SsrOversizedCorrection["source"], "rtcmSsr" | "galileoHas" | "igsSsr">
>;
type _SsrCorrectionExceeded = Assert<Equal<SsrCorrectionSize["exceedsLimit"], boolean>>;
type _SppSsrRefusalCarriesSize = Assert<
  Equal<
    NonNullable<
      Extract<SppRejectedSatellite, { reason: "ssrCorrectionExceedsLimit" }>["ssrCorrectionSize"]
    >,
    SsrCorrectionSize
  >
>;
type _MsmSignalOptional = Assert<
  Equal<WebBindings.RtcmMsmSignalInput["finePhaseRange"], number | null | undefined>
>;
type _MsmRoughRangeOptional = Assert<
  Equal<NodeBindings.RtcmMsmSatellite["roughRangeMs"], number | undefined>
>;
void webExactParts;
void nodeExactElapsed;
void webEpochCompare;
void webDecimalOffset;
void nodeEpochElapsed;
void attosecondsPerSecond;
void navicMessage;
void legacyMessage;
void projectionMessage;
void webSsrExactSpp;
void webSsrPppFloat;
void webSsrPppFixed;
void webExactSolve;
void webAccuracySidecars;
void nodeAccuracyFactory;
void webSsrPolicy;

const webTerrainAttested: WebBindings.MmapTerrain = WebBindings.MmapTerrain.fromPathAttested(
  "terrain.tmm",
  0xffff_ffff_ffff_ffffn,
);
const nodeTerrainAttested: NodeBindings.MmapTerrain = NodeBindings.MmapTerrain.fromPathAttested(
  "terrain.tmm",
  0xffff_ffff_ffff_ffffn,
);
const webPreciseAttested: WebBindings.PreciseInterpolantArtifact =
  WebBindings.PreciseInterpolantArtifact.fromPathAttested("precise.spi", 1n);
const nodePreciseAttested: NodeBindings.PreciseInterpolantArtifact =
  NodeBindings.PreciseInterpolantArtifact.fromPathAttested("precise.spi", 1n);
const webTerrainDigestProvenance: "verified" | "attested" = webTerrainAttested.digestProvenance;
const nodeTerrainDigestProvenance: "verified" | "attested" = nodeTerrainAttested.digestProvenance;
const webPreciseDigestProvenance: "verified" | "attested" = webPreciseAttested.digestProvenance;
const nodePreciseDigestProvenance: "verified" | "attested" = nodePreciseAttested.digestProvenance;
void webTerrainDigestProvenance;
void nodeTerrainDigestProvenance;
void webPreciseDigestProvenance;
void nodePreciseDigestProvenance;

type _WebNmeaEpochsAreTyped = Assert<
  Equal<WebBindings.NmeaParseResult["epochs"], WebBindings.NmeaEpochSnapshot[]>
>;
type _NodeNmeaEpochsAreTyped = Assert<
  Equal<NodeBindings.NmeaParseResult["epochs"], NodeBindings.NmeaEpochSnapshot[]>
>;
type _WebTrackEpochsRemainTyped = Assert<
  Equal<WebBindings.TrackRtsHistory["epochs"], WebBindings.TrackRtsEpoch[]>
>;
type _NodeTrackEpochsRemainTyped = Assert<
  Equal<NodeBindings.TrackRtsHistory["epochs"], NodeBindings.TrackRtsEpoch[]>
>;
type _WebSmoothedTrackEpochsRemainTyped = Assert<
  Equal<WebBindings.SmoothedTrack["epochs"], WebBindings.SmoothedTrackEpoch[]>
>;
type _NodeSmoothedTrackEpochsRemainTyped = Assert<
  Equal<NodeBindings.SmoothedTrack["epochs"], NodeBindings.SmoothedTrackEpoch[]>
>;
type _WebTrackStateKeysRemainComplete = Assert<
  Equal<
    keyof WebBindings.TrackState,
    | "frame"
    | "tS"
    | "positionM"
    | "velocityMS"
    | "covariance"
    | "stateVector"
    | "positionCovarianceM2"
    | "dimension"
    | "stateDimension"
  >
>;
type _WebTrackUpdateKeysRemainComplete = Assert<
  Equal<keyof WebBindings.TrackUpdate, "predicted" | "updated" | "innovation" | "kalmanGain">
>;
type _WebTrackRtsEpochKeysRemainComplete = Assert<
  Equal<keyof WebBindings.TrackRtsEpoch, "tS" | "predicted" | "updated" | "transitionFromPrevious">
>;
type _WebSmoothedTrackEpochKeysRemainComplete = Assert<
  Equal<keyof WebBindings.SmoothedTrackEpoch, "tS" | "state" | "rtsGainToNext">
>;
type _WebRejectedTrackGateIsNullable = Assert<
  Equal<WebBindings.TrackGatedUpdate["update"], WebBindings.TrackUpdate | null>
>;
type _WebFinalRtsGainIsNullable = Assert<
  Equal<WebBindings.SmoothedTrackEpoch["rtsGainToNext"], number[][] | null>
>;

type _WebStaticResidualsAreTyped = Assert<
  Equal<WebBindings.StaticSolution["residuals"], WebBindings.StaticSolutionResidual[]>
>;
type _NodeStaticResidualsAreTyped = Assert<
  Equal<NodeBindings.StaticSolution["residuals"], NodeBindings.StaticSolutionResidual[]>
>;
type _WebRtkAmbiguitiesAreTyped = Assert<
  Equal<WebBindings.RtkFloatSolution["ambiguitiesM"], Record<string, number>>
>;
type _NodeRtkAmbiguitiesAreTyped = Assert<
  Equal<NodeBindings.RtkFloatSolution["ambiguitiesM"], Record<string, number>>
>;

type _WebFusionShapesAreClosed = Assert<
  Equal<
    [
      string extends keyof WebBindings.FusionConfig ? true : false,
      string extends keyof WebBindings.FusionTimeSyncConfig ? true : false,
      string extends keyof WebBindings.ImuSampleInput ? true : false,
      string extends keyof WebBindings.FusionLooseMeasurement ? true : false,
      string extends keyof WebBindings.FusionTightEpoch ? true : false,
      string extends keyof WebBindings.FusionUpdate ? true : false,
      string extends keyof WebBindings.FusionState ? true : false,
      string extends keyof WebBindings.FusionTimeSyncStatus ? true : false,
      string extends keyof WebBindings.FusionRtsEpoch ? true : false,
    ],
    [false, false, false, false, false, false, false, false, false]
  >
>;
type _NodeFusionShapesAreClosed = Assert<
  Equal<
    [
      string extends keyof NodeBindings.FusionConfig ? true : false,
      string extends keyof NodeBindings.FusionTimeSyncConfig ? true : false,
      string extends keyof NodeBindings.ImuSampleInput ? true : false,
      string extends keyof NodeBindings.FusionLooseMeasurement ? true : false,
      string extends keyof NodeBindings.FusionTightEpoch ? true : false,
      string extends keyof NodeBindings.FusionUpdate ? true : false,
      string extends keyof NodeBindings.FusionState ? true : false,
      string extends keyof NodeBindings.FusionTimeSyncStatus ? true : false,
      string extends keyof NodeBindings.FusionRtsEpoch ? true : false,
    ],
    [false, false, false, false, false, false, false, false, false]
  >
>;
type _WebFusionConstructorUsesConfig = Assert<
  Equal<ConstructorParameters<typeof WebBindings.GnssInsFilter>[0], WebBindings.FusionConfig>
>;
type _NodeFusionConstructorUsesConfig = Assert<
  Equal<ConstructorParameters<typeof NodeBindings.GnssInsFilter>[0], NodeBindings.FusionConfig>
>;
type _WebFusionUkfOptionsAreTyped = Assert<
  Equal<WebBindings.FusionConfig["ukf"], WebBindings.UkfUpdateOptions | null | undefined>
>;
type _NodeFusionUkfOptionsAreTyped = Assert<
  Equal<NodeBindings.FusionConfig["ukf"], NodeBindings.UkfUpdateOptions | null | undefined>
>;
type _WebFusionStateIsTyped = Assert<
  Equal<ReturnType<WebBindings.GnssInsFilter["state"]>, WebBindings.FusionState>
>;
type _NodeFusionStateIsTyped = Assert<
  Equal<ReturnType<NodeBindings.GnssInsFilter["state"]>, NodeBindings.FusionState>
>;
type _WebFusionEpochsAreTyped = Assert<
  Equal<WebBindings.FusionRtsHistory["epochs"], WebBindings.FusionRtsEpoch[]>
>;
type _NodeFusionEpochsAreTyped = Assert<
  Equal<NodeBindings.FusionRtsHistory["epochs"], NodeBindings.FusionRtsEpoch[]>
>;
type _WebSmoothedFusionEpochsAreTyped = Assert<
  Equal<WebBindings.SmoothedFusionTrajectory["epochs"], WebBindings.SmoothedFusionEpoch[]>
>;
type _NodeSmoothedFusionEpochsAreTyped = Assert<
  Equal<NodeBindings.SmoothedFusionTrajectory["epochs"], NodeBindings.SmoothedFusionEpoch[]>
>;
type _WebPppResidualsRemainTyped = Assert<
  Equal<WebBindings.PppFloatSolution["residuals"], WebBindings.PppResidual[]>
>;
type _NodePppResidualsRemainTyped = Assert<
  Equal<NodeBindings.PppFloatSolution["residuals"], NodeBindings.PppResidual[]>
>;

function compileOnlyConstructorExamples() {
  new WebBindings.NtripClientMachine({ host: "caster.example.test" });
  new NodeBindings.NtripClientMachine({ host: "caster.example.test" });

  const webTrackConfig = {
    frame: "callerDefinedCartesian",
    initialTS: 0,
    initialPositionM: [0],
    initialVelocityMS: [1],
    initialCovariance: [
      [1, 0],
      [0, 1],
    ],
    accelerationVarianceSpectralDensityM2S3: 0.1,
  } satisfies WebBindings.TrackFilterConfigInput;

  const nodeTrackConfig = webTrackConfig satisfies NodeBindings.TrackFilterConfigInput;
  new WebBindings.TrackFilterConfig(webTrackConfig);
  new NodeBindings.TrackFilterConfig(nodeTrackConfig);
}
// --- IONEX -----------------------------------------------------------------
//
// The IONEX declarations live in the `typescript_custom_section` of
// `src/ionex.rs`, so `wasm-pack` writes them into both `sidereon.d.ts` targets
// and the `unchecked_return_type` / `unchecked_param_type` attributes resolve
// against them. `types/sidereon-extra.js` re-exports the browser target's
// copies, which is what the unprefixed names below are.
//
// Nothing here casts: a boundary that came back as `any` would satisfy every
// assignment and fail the `IsAny` assertions instead.

function compileOnlyIonexTypeContracts(
  batchResult: IonexSlantBatchResult,
  warning: IonexWarning,
  decl: IonexMappingDeclaration,
) {
  if (batchResult.isOk) {
    const index: number = batchResult.index;
    const evaluation: IonexSlantDelayEvaluation = batchResult.evaluation;
    const delayM: number = evaluation.delayM;
    const isValid: boolean = evaluation.status.isValid;
    const isNominal: boolean = evaluation.status.isNominal;
    const isHeld: boolean = evaluation.status.isHeld;
    const isDegraded: boolean = evaluation.status.isDegraded;
    const isAssumedMapping: boolean = evaluation.status.isAssumedMapping;
    // The success arm carries no refusal at all.
    const refusal: null = batchResult.refusal;
    void index;
    void delayM;
    void isValid;
    void isNominal;
    void isHeld;
    void isDegraded;
    void isAssumedMapping;
    void refusal;
  } else {
    const refusal: IonexSlantRefusal = batchResult.refusal;
    const evaluation: null = batchResult.evaluation;
    void evaluation;
    if (refusal.kind === "COVERAGE") {
      const coverageError: IonexCoverageError = refusal.coverageError;
      void coverageError;
    } else if (refusal.kind === "MISSING_NODES") {
      const gap: IonexNodeGap = refusal.nodeGap;
      const earlier: IonexMissingNodes | null = gap.earlier;
      const later: IonexMissingNodes | null = gap.later;
      void earlier;
      void later;
    } else if (refusal.kind === "VARYING_HEIGHTS") {
      const mapNumber: number = refusal.mapNumber;
      const latIndex: number = refusal.latIndex;
      const lonIndex: number = refusal.lonIndex;
      void mapNumber;
      void latIndex;
      void lonIndex;
    } else if (refusal.kind === "HEIGHT_NOT_AVAILABLE") {
      const mapNumber: number = refusal.mapNumber;
      void mapNumber;
    } else if (refusal.kind === "MAPPING_FUNCTION") {
      const mappingDeclaration: IonexMappingDeclaration = refusal.mappingDeclaration;
      void mappingDeclaration;
    } else if (refusal.kind === "INVALID_INPUT") {
      const message: string = refusal.message;
      void message;
    } else {
      const message: string = refusal.message;
      void message;
    }
  }

  if (warning.kind === "MISSING_RECORD") {
    const label: string = warning.label;
    void label;
  } else if (warning.kind === "VERSION_RECORD_NOT_FIRST") {
    const line: number = warning.line;
    void line;
  } else if (warning.kind === "EPOCH_MISMATCH") {
    const label: string = warning.label;
    const declaredEpoch: IonexDiagnosticEpoch = warning.declaredEpoch;
    const mapsEpoch: IonexDiagnosticEpoch = warning.mapsEpoch;
    const declaredSeconds: string | null = declaredEpoch.j2000Seconds;
    const declaredNumber: number | null = declaredEpoch.j2000SecondsNumber;
    const declaredF64: number = declaredEpoch.j2000SecondsF64;
    void label;
    void mapsEpoch;
    void declaredSeconds;
    void declaredNumber;
    void declaredF64;
  } else if (warning.kind === "MAP_COUNT_MISMATCH") {
    // The count is an exact decimal string; the `number` beside it is null
    // where the engine's u64 would not survive the conversion.
    const declaredCount: string = warning.declaredCount;
    const declaredCountNumber: number | null = warning.declaredCountNumber;
    const tecMaps: number = warning.tecMaps;
    const allMaps: number = warning.allMaps;
    void declaredCount;
    void declaredCountNumber;
    void tecMaps;
    void allMaps;
  } else if (warning.kind === "NOT_A_NUMBER_VALUE") {
    const dataKind: string = warning.dataKind;
    const latDeg: number = warning.latDeg;
    const lonDeg: number = warning.lonDeg;
    void dataKind;
    void latDeg;
    void lonDeg;
  } else if (warning.kind === "INTERVAL_MISMATCH") {
    const declaredS: number = warning.declaredS;
    const spacingS: string = warning.spacingS;
    const spacingSNumber: number | null = warning.spacingSNumber;
    void declaredS;
    void spacingS;
    void spacingSNumber;
  } else if (warning.kind === "EXPONENT_CARRIED_INTO_MAP") {
    const exponent: number = warning.exponent;
    const setByLine: number = warning.setByLine;
    void exponent;
    void setByLine;
  } else {
    const message: string = warning.message;
    void message;
  }

  if (decl.kind === "DECLARED") {
    const func: IonexMappingFunction = decl.function;
    const code: string = func.code;
    void code;
  }
}

function compileOnlyIonexCallSites(ionex: WebBindings.Ionex, bytes: Uint8Array) {
  // Every policy shape the binding documents, including omitting it entirely.
  const policyObject: IonexSlantPolicyInput = { coverage: "hold", missingNodes: "renormalize" };
  const policyClass: WebBindings.IonexSlantPolicy = WebBindings.IonexSlantPolicy.coverageHold()
    .withMissingRenormalize()
    .withMappingDeclared();
  const policyLike: IonexSlantPolicyLike = policyObject;

  const requests: IonexSlantRequest[] = [
    {
      latDeg: 0,
      lonDeg: 0,
      azimuthDeg: 0,
      elevationDeg: 90,
      epochJ2000S: 0,
      frequencyHz: 1575.42e6,
    },
  ];

  const batch: IonexSlantBatchResult[] = ionex.slantDelaysBatchResults(requests);
  const batchWithPolicy: IonexSlantBatchResult[] = ionex.slantDelaysBatchResults(
    requests,
    policyClass,
  );
  const evaluation: IonexSlantDelayEvaluation = ionex.slantDelayWithPolicy(
    0,
    0,
    0,
    90,
    0,
    1575.42e6,
    policyLike,
  );
  const scalar: number = ionex.slantDelay(0, 0, 0, 90, 0, 1575.42e6);
  const header: IonexHeader = ionex.header;
  const tecMaps: IonexMapCube = ionex.tecMaps;
  const rmsMaps: IonexMapCube | null = ionex.rmsMaps;
  const heightMaps: IonexMapCube | null = ionex.heightMaps;
  const mappingFunction: IonexMappingFunction | null = ionex.mappingFunction;
  const mappingDeclaration: IonexMappingDeclaration = ionex.mappingDeclaration;
  const gridSamples: TecGridSamples = ionex.tecGridSamples();
  const nodeSamples: TecSample[] = ionex.tecSamples();
  const text: string = ionex.toIonexString();
  const parsed: IonexParseResult = WebBindings.loadIonexWithWarnings(bytes);
  const warnings: IonexWarning[] = parsed.warnings;

  const samplesInput: TecGridSamplesInput = {
    mapEpochsJ2000S: gridSamples.mapEpochsJ2000S,
    latNodesDeg: gridSamples.latNodesDeg,
    lonNodesDeg: gridSamples.lonNodesDeg,
    dlatDeg: gridSamples.dlatDeg,
    dlonDeg: gridSamples.dlonDeg,
    shellHeightKm: gridSamples.shellHeightKm,
    baseRadiusKm: gridSamples.baseRadiusKm,
    exponent: gridSamples.exponent,
    tecMaps: gridSamples.tecMaps,
    rmsMaps: gridSamples.rmsMaps,
    heightMaps: gridSamples.heightMaps,
    header: gridSamples.header,
  };
  const rebuilt: WebBindings.Ionex = WebBindings.ionexFromSamples(samplesInput);
  const fromNodes: WebBindings.Ionex = WebBindings.ionexFromNodeSamples(nodeSamples, 450, 6371, 0);

  // The standalone grid: an exact bigint epoch beside f64 coordinate axes.
  const epoch: WebBindings.TecGridEpoch = new WebBindings.TecGridEpoch(0n, 1);
  const unixNanos: bigint = epoch.unixNanos;
  const unixNanosString: string = epoch.unixNanosString;
  const dayOfYear: number = epoch.dayOfYear;
  const grid = new WebBindings.TecGrid([0, 1], [0, 1], [0, 1], [1, null, 1, 1, 1, 1, 1, 1]);
  const gridValues: (number | null)[] = grid.values;
  const vtec: number = grid.vtecAtPiercePoint(epoch, 0.5, 0.5);
  const policyVtec: TecGridEvaluation<number> = grid.vtecAtPiercePointWithPolicy(
    epoch,
    0.5,
    0.5,
    "renormalize",
  );
  const options = WebBindings.TecGridEvalOptions.l1(epoch);
  const convert: EcefToLla = (xyz: number[]) => [xyz[0], xyz[1], xyz[2]];
  const delay: number = WebBindings.ionoDelayXyz(grid, options, [1, 0, 0], [1, 0, 0], convert);
  const tec: Float64Array = WebBindings.tecXyz(grid, options, [1, 0, 0], [1, 0, 0]);
  const tecPolicy: TecGridEvaluation<[number, number]> = WebBindings.tecXyzWithPolicy(
    grid,
    options,
    [1, 0, 0],
    [1, 0, 0],
    "strict",
  );
  const coverage: IonexCoveragePolicy = policyClass.coverage;
  const missingNodes: IonexMissingNodePolicy = policyClass.missingNodes;

  void batch;
  void batchWithPolicy;
  void evaluation;
  void scalar;
  void header;
  void tecMaps;
  void rmsMaps;
  void heightMaps;
  void mappingFunction;
  void mappingDeclaration;
  void text;
  void warnings;
  void rebuilt;
  void fromNodes;
  void unixNanos;
  void unixNanosString;
  void dayOfYear;
  void gridValues;
  void vtec;
  void policyVtec;
  void delay;
  void tec;
  void tecPolicy;
  void coverage;
  void missingNodes;
}

// Nothing on the IONEX boundary may be inferred as `any`.
type _WarningNotAny = Assert<Equal<IsAny<IonexWarning>, false>>;
type _BatchResultNotAny = Assert<Equal<IsAny<IonexSlantBatchResult>, false>>;
type _RefusalNotAny = Assert<Equal<IsAny<IonexSlantRefusal>, false>>;
type _HeaderNotAny = Assert<Equal<IsAny<IonexHeader>, false>>;
type _MappingFunctionNotAny = Assert<Equal<IsAny<IonexMappingFunction>, false>>;
type _MappingDeclarationNotAny = Assert<Equal<IsAny<IonexMappingDeclaration>, false>>;

// The browser declaration target, compared name for name against the types
// `sidereon/types` re-exports.
type _WebHeaderGetter = Assert<Equal<WebBindings.Ionex["header"], IonexHeader>>;
type _WebTecMapsGetter = Assert<Equal<WebBindings.Ionex["tecMaps"], IonexMapCube>>;
type _WebRmsMapsGetter = Assert<Equal<WebBindings.Ionex["rmsMaps"], IonexMapCube | null>>;
type _WebHeightMapsGetter = Assert<Equal<WebBindings.Ionex["heightMaps"], IonexMapCube | null>>;
type _WebMappingFunctionGetter = Assert<
  Equal<WebBindings.Ionex["mappingFunction"], IonexMappingFunction | null>
>;
type _WebMappingDeclarationGetter = Assert<
  Equal<WebBindings.Ionex["mappingDeclaration"], IonexMappingDeclaration>
>;
type _WebSlantWithPolicyReturn = Assert<
  Equal<ReturnType<WebBindings.Ionex["slantDelayWithPolicy"]>, IonexSlantDelayEvaluation>
>;
type _WebBatchReturn = Assert<
  Equal<ReturnType<WebBindings.Ionex["slantDelaysBatchResults"]>, IonexSlantBatchResult[]>
>;
type _WebBatchRequestParam = Assert<
  Equal<Parameters<WebBindings.Ionex["slantDelaysBatchResults"]>[0], IonexSlantRequest[]>
>;
type _WebGridSamplesReturn = Assert<
  Equal<ReturnType<WebBindings.Ionex["tecGridSamples"]>, TecGridSamples>
>;
type _WebTecSamplesReturn = Assert<Equal<ReturnType<WebBindings.Ionex["tecSamples"]>, TecSample[]>>;
type _WebParseWithWarningsReturn = Assert<
  Equal<ReturnType<typeof WebBindings.loadIonexWithWarnings>, IonexParseResult>
>;
type _WebPolicyCoverageGetter = Assert<
  Equal<WebBindings.IonexSlantPolicy["coverage"], IonexCoveragePolicy>
>;
type _WebPolicyMissingGetter = Assert<
  Equal<WebBindings.IonexSlantPolicy["missingNodes"], IonexMissingNodePolicy>
>;
type _WebEpochBigInt = Assert<Equal<WebBindings.TecGridEpoch["unixNanos"], bigint>>;
type _WebGridValues = Assert<Equal<WebBindings.TecGrid["values"], (number | null)[]>>;
// The three axes are `Vec<f64>` in the engine and cross as typed arrays;
// only `values` can hold `null`, which no typed array expresses.
type _WebGridEpochsAxis = Assert<Equal<WebBindings.TecGrid["epochsNs"], Float64Array>>;
type _WebGridLatitudeAxis = Assert<Equal<WebBindings.TecGrid["latitudesDeg"], Float64Array>>;
type _WebGridLongitudeAxis = Assert<Equal<WebBindings.TecGrid["longitudesDeg"], Float64Array>>;
type _WebTecXyzReturn = Assert<Equal<ReturnType<typeof WebBindings.tecXyz>, Float64Array>>;
type _WebTecXyzPolicyReturn = Assert<
  Equal<ReturnType<typeof WebBindings.tecXyzWithPolicy>, TecGridEvaluation<[number, number]>>
>;

// The Node declaration target carries the same generated types.
type _NodeHeaderGetter = Assert<Equal<NodeBindings.Ionex["header"], NodeIonexHeader>>;
type _NodeTecMapsGetter = Assert<Equal<NodeBindings.Ionex["tecMaps"], NodeIonexMapCube>>;
type _NodeRmsMapsGetter = Assert<Equal<NodeBindings.Ionex["rmsMaps"], NodeIonexMapCube | null>>;
type _NodeSlantWithPolicyReturn = Assert<
  Equal<ReturnType<NodeBindings.Ionex["slantDelayWithPolicy"]>, NodeIonexSlantDelayEvaluation>
>;
type _NodeBatchReturn = Assert<
  Equal<ReturnType<NodeBindings.Ionex["slantDelaysBatchResults"]>, NodeIonexSlantBatchResult[]>
>;
type _NodeBatchRequestParam = Assert<
  Equal<Parameters<NodeBindings.Ionex["slantDelaysBatchResults"]>[0], NodeIonexSlantRequest[]>
>;
type _NodeGridSamplesReturn = Assert<
  Equal<ReturnType<NodeBindings.Ionex["tecGridSamples"]>, NodeTecGridSamples>
>;
type _NodeTecSamplesReturn = Assert<
  Equal<ReturnType<NodeBindings.Ionex["tecSamples"]>, NodeTecSample[]>
>;
type _NodeParseWithWarningsReturn = Assert<
  Equal<ReturnType<typeof NodeBindings.loadIonexWithWarnings>, NodeIonexParseResult>
>;
type _NodeEpochBigInt = Assert<Equal<NodeBindings.TecGridEpoch["unixNanos"], bigint>>;
type _NodeGridValues = Assert<Equal<NodeBindings.TecGrid["values"], (number | null)[]>>;
type _NodeGridEpochsAxis = Assert<Equal<NodeBindings.TecGrid["epochsNs"], Float64Array>>;
type _NodeGridLatitudeAxis = Assert<Equal<NodeBindings.TecGrid["latitudesDeg"], Float64Array>>;
type _NodeGridLongitudeAxis = Assert<Equal<NodeBindings.TecGrid["longitudesDeg"], Float64Array>>;
type _NodeTecXyzReturn = Assert<Equal<ReturnType<typeof NodeBindings.tecXyz>, Float64Array>>;
type _NodeTecXyzPolicyReturn = Assert<
  Equal<ReturnType<typeof NodeBindings.tecXyzWithPolicy>, NodeTecGridEvaluation<[number, number]>>
>;
type _NodeHeaderNotAny = Assert<Equal<IsAny<NodeBindings.Ionex["header"]>, false>>;
type _NodeBatchNotAny = Assert<
  Equal<IsAny<ReturnType<NodeBindings.Ionex["slantDelaysBatchResults"]>>, false>
>;
type _NodeParseNotAny = Assert<
  Equal<IsAny<ReturnType<typeof NodeBindings.loadIonexWithWarnings>>, false>
>;

// The discriminated unions narrow to one payload each.
type _EpochMismatchDeclaredEpoch = Assert<
  Equal<Extract<IonexWarning, { kind: "EPOCH_MISMATCH" }>["declaredEpoch"], IonexDiagnosticEpoch>
>;
type _MapCountMismatchDeclaredCount = Assert<
  Equal<Extract<IonexWarning, { kind: "MAP_COUNT_MISMATCH" }>["declaredCount"], string>
>;
type _MapCountMismatchDeclaredNumber = Assert<
  Equal<Extract<IonexWarning, { kind: "MAP_COUNT_MISMATCH" }>["declaredCountNumber"], number | null>
>;
type _IntervalMismatchSpacing = Assert<
  Equal<Extract<IonexWarning, { kind: "INTERVAL_MISMATCH" }>["spacingS"], string>
>;
// The two variants carry disjoint payloads: no property is a diagnostic epoch
// in one and a count in the other.
type _MapCountHasNoEpoch = Assert<
  Equal<
    "declaredEpoch" extends keyof Extract<IonexWarning, { kind: "MAP_COUNT_MISMATCH" }>
      ? true
      : false,
    false
  >
>;
type _EpochHasNoCount = Assert<
  Equal<
    "declaredCount" extends keyof Extract<IonexWarning, { kind: "EPOCH_MISMATCH" }> ? true : false,
    false
  >
>;
type _CoverageRefusalNarrow = Assert<
  Equal<Extract<IonexSlantRefusal, { kind: "COVERAGE" }>["coverageError"], IonexCoverageError>
>;
type _MissingNodesRefusalNarrow = Assert<
  Equal<Extract<IonexSlantRefusal, { kind: "MISSING_NODES" }>["nodeGap"], IonexNodeGap>
>;
type _InvalidInputHasNoNodeGap = Assert<
  Equal<
    "nodeGap" extends keyof Extract<IonexSlantRefusal, { kind: "INVALID_INPUT" }> ? true : false,
    false
  >
>;
type _DeclaredMappingNarrow = Assert<
  Equal<Extract<IonexMappingDeclaration, { kind: "DECLARED" }>["function"], IonexMappingFunction>
>;
type _OtherMappingCode = Assert<
  Equal<Extract<IonexMappingFunction, { kind: "OTHER" }>["code"], string>
>;
type _CoszMappingCode = Assert<
  Equal<Extract<IonexMappingFunction, { kind: "COSZ" }>["code"], "COSZ">
>;
type _NoMappingCode = Assert<
  Equal<Extract<IonexMappingFunction, { kind: "NO_MAPPING" }>["code"], "NONE">
>;
type _QFactorMappingCode = Assert<
  Equal<Extract<IonexMappingFunction, { kind: "Q_FACTOR" }>["code"], "QFAC">
>;

// --- RINEX OBS, TDM, SP3 and ANTEX writers ------------------------------------
//
// These declarations live in the `typescript_custom_section` blocks of
// `src/rinex_obs.rs`, `src/tdm.rs`, `src/sp3.rs` and `src/antex.rs`. The
// aliases below read them through `types/sidereon-extra.js`, the browser
// target's copies, as the IONEX section's imports do.

type CarrierPhaseShift = import("../types/sidereon-extra.js").CarrierPhaseShift;
type CorrectionStatus = import("../types/sidereon-extra.js").CorrectionStatus;
type GlonassCodePhaseBias = import("../types/sidereon-extra.js").GlonassCodePhaseBias;
type ObsDowngradeChange = import("../types/sidereon-extra.js").ObsDowngradeChange;
type ObsGlonassBias = import("../types/sidereon-extra.js").ObsGlonassBias;
type ObsPrnObsCount = import("../types/sidereon-extra.js").ObsPrnObsCount;
type ObsSatelliteValues = import("../types/sidereon-extra.js").ObsSatelliteValues;
type ObsScaleFactor = import("../types/sidereon-extra.js").ObsScaleFactor;
type ObsValue = import("../types/sidereon-extra.js").ObsValue;
type RinexObsDowngrade = import("../types/sidereon-extra.js").RinexObsDowngrade;
type RinexObsWriteErrorDetail = import("../types/sidereon-extra.js").RinexObsWriteErrorDetail;
type Sp3WriteErrorDetail = import("../types/sidereon-extra.js").Sp3WriteErrorDetail;
type Sp3RoundingReport = import("../types/sidereon-extra.js").Sp3RoundingReport;
type Sp3StringWithRounding = import("../types/sidereon-extra.js").Sp3StringWithRounding;
type Sp3AccuracyRoundingPolicy = import("../pkg/sidereon.js").Sp3AccuracyRoundingPolicy;
type Sp3DetailedRoundingReport = import("../types/sidereon-extra.js").Sp3DetailedRoundingReport;
type Sp3StringWithAccuracyRounding =
  import("../types/sidereon-extra.js").Sp3StringWithAccuracyRounding;
type Sp3AccuracyValue = import("../types/sidereon-extra.js").Sp3AccuracyValue;
type Sp3RawRecordAccuracy = import("../types/sidereon-extra.js").Sp3RawRecordAccuracy;
type Sp3RecordAccuracy = import("../types/sidereon-extra.js").Sp3RecordAccuracy;
type Sp3PreciseEphemerisAccuracySample =
  import("../types/sidereon-extra.js").Sp3PreciseEphemerisAccuracySample;
type Sp3PreciseEphemerisSample = import("../types/sidereon-extra.js").Sp3PreciseEphemerisSample;
type PreciseSamplesErrorDetail = import("../types/sidereon-extra.js").PreciseSamplesErrorDetail;
type SsrCorrectionSize = import("../types/sidereon-extra.js").SsrCorrectionSize;
type SsrOversizedCorrection = import("../types/sidereon-extra.js").SsrOversizedCorrection;
type AntexWriteErrorDetail = import("../types/sidereon-extra.js").AntexWriteErrorDetail;
type TdmComment = import("../types/sidereon-extra.js").TdmComment;
type TdmDeparture = import("../types/sidereon-extra.js").TdmDeparture;
type TdmErrorDetail = import("../types/sidereon-extra.js").TdmErrorDetail;
type TdmFieldInput = import("../types/sidereon-extra.js").TdmFieldInput;
type TdmMetadataResult = import("../types/sidereon-extra.js").TdmMetadataResult;
type TdmParseResult = import("../types/sidereon-extra.js").TdmParseResult;
type TdmPolicyLike = import("../types/sidereon-extra.js").TdmPolicyLike;
type TdmWarning = import("../types/sidereon-extra.js").TdmWarning;
type TdmWritePolicyLike = import("../types/sidereon-extra.js").TdmWritePolicyLike;
type TdmWriteResult = import("../types/sidereon-extra.js").TdmWriteResult;
type NodeRinexObsDowngrade = import("../pkg/sidereon.cjs").RinexObsDowngrade;
type NodeTdmComment = import("../pkg/sidereon.cjs").TdmComment;
type NodeTdmParseResult = import("../pkg/sidereon.cjs").TdmParseResult;
type NodeCarrierPhaseShift = import("../pkg/sidereon.cjs").CarrierPhaseShift;

function compileOnlyObservationContracts(
  obs: WebBindings.RinexObs,
  change: ObsDowngradeChange,
  detail: RinexObsWriteErrorDetail,
  shift: CarrierPhaseShift,
  bias: GlonassCodePhaseBias,
) {
  const text: string = obs.toRinexString();
  const downgrade: RinexObsDowngrade = obs.downgradeToRinex2(2.11);
  const downgraded: WebBindings.RinexObs = downgrade.obs;
  const sameProduct: WebBindings.RinexObs = downgrade.value;
  const changes: ObsDowngradeChange[] = downgrade.changes;
  const skipped: number = obs.skippedRecords;
  const epoch: WebBindings.ObsEpoch = obs.epoch(0);
  // An untimed event epoch has no civil time.
  const civil: WebBindings.ObsEpochTime | undefined = epoch.epoch;
  const specialRecords: string[] = epoch.specialRecords;
  const slips: ObsSatelliteValues[] = epoch.cycleSlips;
  const observations: ObsSatelliteValues[] = epoch.observations;
  const firstValue: ObsValue = observations[0].values[0];
  const value: number | null = firstValue.value;
  const lli: number | null = firstValue.lli;
  const picoseconds: number | undefined = epoch.epochPicoseconds;
  const clock: number | undefined = epoch.rcvClockOffsetS;
  const header: WebBindings.ObsHeader = obs.headerAt(0);
  const timeline: WebBindings.ObsHeaderTimeline = obs.headerTimeline();
  const segments: WebBindings.ObsHeaderSegment[] = timeline.segments;
  const firstEpochIndex: number = segments[0].firstEpochIndex;
  const declared: string[] | undefined = header.declaredObsCodes(WebBindings.GnssSystem.Gps);
  const rinex2System: WebBindings.GnssSystem | undefined = header.rinex2System;
  const leap: WebBindings.ObsLeapSeconds | undefined = header.leapSeconds;
  const leapCurrent: bigint | undefined = leap?.current;
  const leapWeek: bigint | undefined = leap?.week;
  const leapSystem: string | undefined = leap?.timeSystem;
  const scaleFactors: ObsScaleFactor[] = header.scaleFactors;
  const prnCounts: ObsPrnObsCount[] = header.prnObsCounts;
  const blankCount: number | null = prnCounts[0].counts[0];
  const biases: ObsGlonassBias[] | null = header.glonassCodPhsBis;
  const phaseShift: WebBindings.ObsPhaseShift = header.phaseShifts[0];
  const shiftCode: string | undefined = phaseShift.code;
  const shiftCorrection: number | undefined = phaseShift.correctionCycles;
  const unrepresentable: string[] = phaseShift.unrepresentableSatellites;
  const coversEvery: boolean = phaseShift.coversEverySatellite;
  const phase: WebBindings.CarrierPhaseSeries = obs.carrierPhaseRows(0);
  const shiftCycles: Float64Array = phase.phaseShiftCycles;
  const shiftAvailable: Uint8Array = phase.phaseShiftAvailable;
  const statuses: CorrectionStatus[] = phase.phaseShiftStatus;
  const corrections: CarrierPhaseShift[] = phase.phaseShiftCorrections;
  const glonassBias: GlonassCodePhaseBias = header.glonassCodePhaseBias("C1C");
  const cycleSlipFlag: number = WebBindings.rinexObsCycleSlipFlag();

  if (change.kind === "IN_EVENT_LISTS") {
    const nested: ObsDowngradeChange = change.change;
    const eventEpoch: number = change.epochIndex;
    void nested;
    void eventEpoch;
  } else if (change.kind === "VALUE_ROUNDED") {
    const from: number = change.from;
    const satellite: string = change.satellite;
    void from;
    void satellite;
  } else if (change.kind === "DEPRECATED_RECORDS_REMOVED") {
    const where: number | null = change.epochIndex;
    void where;
  }

  if (detail.kind === "OBSERVABLE_NOT_REPRESENTABLE") {
    const system: string = detail.system;
    const code: string = detail.code;
    const version: number = detail.version;
    void system;
    void code;
    void version;
  } else if (detail.kind === "VALUE_OUTSIDE_DECLARED_LIST") {
    const code: string | null = detail.code;
    void code;
  } else if (detail.kind === "EVENT_RECORDS_UNREADABLE") {
    const readerError: string = detail.readerError;
    void readerError;
  } else if (detail.kind === "LEAP_SECONDS_TIME_SYSTEM_NOT_IN_VERSION") {
    const timeSystem: string = detail.timeSystem;
    void timeSystem;
  }

  if (shift.status === "ambiguous") {
    const conflicting: (number | null)[] = shift.corrections;
    void conflicting;
  } else if (shift.status === "available") {
    const cycles: number = shift.cycles;
    void cycles;
  }

  if (bias.status === "available") {
    const biasM: number = bias.biasM;
    void biasM;
  } else if (bias.status === "ambiguous") {
    const biasesM: (number | null)[] = bias.biasesM;
    void biasesM;
  }

  void text;
  void downgraded;
  void sameProduct;
  void changes;
  void skipped;
  void civil;
  void specialRecords;
  void slips;
  void value;
  void lli;
  void picoseconds;
  void clock;
  void firstEpochIndex;
  void declared;
  void rinex2System;
  void leapCurrent;
  void leapWeek;
  void leapSystem;
  void scaleFactors;
  void blankCount;
  void biases;
  void shiftCode;
  void shiftCorrection;
  void unrepresentable;
  void coversEvery;
  void shiftCycles;
  void shiftAvailable;
  void statuses;
  void corrections;
  void glonassBias;
  void cycleSlipFlag;
}

function compileOnlyTdmContracts(
  tdm: WebBindings.Tdm,
  metadata: WebBindings.TdmMetadata,
  detail: TdmErrorDetail,
  warning: TdmWarning,
  departure: TdmDeparture,
) {
  const headerComments: TdmComment[] = tdm.comments;
  const beforeRecord: number = headerComments[0].beforeRecord;
  const metadataComments: TdmComment[] = metadata.comments;
  const dataComments: TdmComment[] = tdm.segments[0].data.comments;
  const fields: TdmFieldInput[] = [
    { key: "TIME_SYSTEM", value: "UTC" },
    new WebBindings.TdmField("PARTICIPANT_1", "DSS-25"),
  ];
  const built: WebBindings.TdmMetadata = WebBindings.TdmMetadata.fromRaw(fields, [
    { text: "note", beforeRecord: 0 },
  ]);
  const withoutComments: WebBindings.TdmMetadata = WebBindings.TdmMetadata.fromRaw(fields);
  const readPolicy: TdmPolicyLike = { keywordOrder: "forgive" };
  const writePolicy: TdmWritePolicyLike = { repeatedKeywords: "forgive", keywordOrder: "strict" };
  const result: TdmMetadataResult = WebBindings.TdmMetadata.fromRawWithPolicy(
    fields,
    null,
    writePolicy,
  );
  const resultMetadata: WebBindings.TdmMetadata = result.metadata;
  const resultDepartures: TdmDeparture[] = result.departures;
  metadata.replaceRaw(fields, metadataComments);
  const replaced: TdmDeparture[] = metadata.replaceRawWithPolicy(fields, undefined, "lenient");
  tdm.setSegmentMetadata(0, metadata);
  const parsed: TdmParseResult = WebBindings.parseTdmKvnWithPolicy("", readPolicy);
  const parsedTdm: WebBindings.Tdm = parsed.tdm;
  const warnings: TdmWarning[] = parsed.warnings;
  const written: TdmWriteResult = tdm.toKvnStringWithPolicy(writePolicy);
  const writtenText: string = written.text;
  const strictText: string = tdm.toKvnString();

  if (detail.kind === "CONFLICTING_KEYWORD") {
    const line: number | null = detail.line;
    const first: string = detail.first;
    const second: string = detail.second;
    void line;
    void first;
    void second;
  } else if (detail.kind === "INVALID_FIELD") {
    const inputErrorKind: string = detail.inputErrorKind;
    void inputErrorKind;
  } else if (detail.kind === "MISSING_KEYWORD") {
    const segment: number | null = detail.segment;
    void segment;
  }
  if (warning.kind === "KEYWORD_OUT_OF_ORDER") {
    const line: number = warning.line;
    const section: string = warning.section;
    void line;
    void section;
  }
  if (departure.kind === "KEYWORD_OUT_OF_ORDER") {
    const keyword: string = departure.keyword;
    void keyword;
  }

  void beforeRecord;
  void dataComments;
  void built;
  void withoutComments;
  void resultMetadata;
  void resultDepartures;
  void replaced;
  void parsedTdm;
  void warnings;
  void writtenText;
  void strictText;
}

function compileOnlyWriterContracts(
  sp3: WebBindings.Sp3,
  antex: WebBindings.Antex,
  sp3Detail: Sp3WriteErrorDetail,
  antexDetail: AntexWriteErrorDetail,
  metric: WebBindings.Sp3AgreementMetric,
) {
  const sp3Text: string = sp3.toSp3String();
  const antexText: string = antex.toAntexString();
  // A clock-only merged cell carries no position, so its dispersion is absent.
  const positionRms: number | undefined = metric.positionRmsM;
  const positionMax: number | undefined = metric.positionMaxM;
  if (sp3Detail.kind === "PRECISION_NOT_REPRESENTABLE") {
    const columns: number = sp3Detail.columns;
    const decimals: number = sp3Detail.decimals;
    const value: number = sp3Detail.value;
    void columns;
    void decimals;
    void value;
  } else if (sp3Detail.kind === "EPOCH_NOT_RESTATABLE") {
    const residualS: number | null = sp3Detail.residualS;
    void residualS;
  } else if (sp3Detail.kind === "INTEGER_TOO_WIDE") {
    const exact: string = sp3Detail.value;
    const asNumber: number | null = sp3Detail.valueNumber;
    void exact;
    void asNumber;
  }
  if (antexDetail.kind === "UNWRITABLE") {
    const field: string = antexDetail.field;
    const reason: string = antexDetail.reason;
    void field;
    void reason;
  }
  void sp3Text;
  void antexText;
  void positionRms;
  void positionMax;
}

// Nothing on these boundaries may be inferred as `any`.
type _ObsDowngradeNotAny = Assert<Equal<IsAny<RinexObsDowngrade>, false>>;
type _ObsWriteDetailNotAny = Assert<Equal<IsAny<RinexObsWriteErrorDetail>, false>>;
type _ObsChangeNotAny = Assert<Equal<IsAny<ObsDowngradeChange>, false>>;
type _PhaseShiftNotAny = Assert<Equal<IsAny<CarrierPhaseShift>, false>>;
type _TdmDetailNotAny = Assert<Equal<IsAny<TdmErrorDetail>, false>>;
type _TdmCommentNotAny = Assert<Equal<IsAny<TdmComment>, false>>;
type _Sp3DetailNotAny = Assert<Equal<IsAny<Sp3WriteErrorDetail>, false>>;
type _Sp3AccuracyDetailFields = Assert<
  Equal<
    Extract<Sp3WriteErrorDetail, { kind: "ACCURACY_NOT_REPRESENTABLE" }>,
    {
      kind: "ACCURACY_NOT_REPRESENTABLE";
      satellite: string;
      epochIndex: number;
      component: string;
      exponent: number | null;
      message: string;
    }
  >
>;
type _Sp3AccuracyMismatchEpoch = Assert<
  Equal<Extract<Sp3WriteErrorDetail, { kind: "ACCURACY_RECORD_MISMATCH" }>["epochIndex"], number>
>;
type _Sp3AccuracyBasisEpoch = Assert<
  Equal<Extract<Sp3WriteErrorDetail, { kind: "ACCURACY_BASIS_MISSING" }>["epochIndex"], number>
>;
type _AntexDetailNotAny = Assert<Equal<IsAny<AntexWriteErrorDetail>, false>>;

// The browser declaration target.
type _WebDowngradeReturn = Assert<
  Equal<ReturnType<WebBindings.RinexObs["downgradeToRinex2"]>, RinexObsDowngrade>
>;
type _WebToRinexReturn = Assert<Equal<ReturnType<WebBindings.RinexObs["toRinexString"]>, string>>;
type _WebEpochTime = Assert<
  Equal<WebBindings.ObsEpoch["epoch"], WebBindings.ObsEpochTime | undefined>
>;
type _WebCycleSlips = Assert<Equal<WebBindings.ObsEpoch["cycleSlips"], ObsSatelliteValues[]>>;
type _WebLeapCurrent = Assert<Equal<WebBindings.ObsLeapSeconds["current"], bigint>>;
type _WebLeapTimeSystem = Assert<
  Equal<WebBindings.ObsLeapSeconds["timeSystem"], string | undefined>
>;
type _WebGlonassBiases = Assert<
  Equal<WebBindings.ObsHeader["glonassCodPhsBis"], ObsGlonassBias[] | null>
>;
type _WebPhaseShiftCode = Assert<Equal<WebBindings.ObsPhaseShift["code"], string | undefined>>;
type _WebPhaseShiftCorrection = Assert<
  Equal<WebBindings.ObsPhaseShift["correctionCycles"], number | undefined>
>;
type _WebPhaseStatus = Assert<
  Equal<WebBindings.CarrierPhaseSeries["phaseShiftStatus"], CorrectionStatus[]>
>;
type _WebPhaseCorrections = Assert<
  Equal<WebBindings.CarrierPhaseSeries["phaseShiftCorrections"], CarrierPhaseShift[]>
>;
type _WebPhaseAvailable = Assert<
  Equal<WebBindings.CarrierPhaseSeries["phaseShiftAvailable"], Uint8Array>
>;
type _WebGlonassBias = Assert<
  Equal<ReturnType<WebBindings.ObsHeader["glonassCodePhaseBias"]>, GlonassCodePhaseBias>
>;
type _WebTdmComments = Assert<Equal<WebBindings.Tdm["comments"], TdmComment[]>>;
type _WebTdmMetadataComments = Assert<Equal<WebBindings.TdmMetadata["comments"], TdmComment[]>>;
type _WebTdmDataComments = Assert<Equal<WebBindings.TdmDataSection["comments"], TdmComment[]>>;
type _WebTdmFromRawFields = Assert<
  Equal<Parameters<typeof WebBindings.TdmMetadata.fromRaw>[0], TdmFieldInput[]>
>;
type _WebTdmFromRawWithPolicy = Assert<
  Equal<ReturnType<typeof WebBindings.TdmMetadata.fromRawWithPolicy>, TdmMetadataResult>
>;
type _WebTdmReplaceWithPolicy = Assert<
  Equal<ReturnType<WebBindings.TdmMetadata["replaceRawWithPolicy"]>, TdmDeparture[]>
>;
type _WebTdmParseWithPolicy = Assert<
  Equal<ReturnType<typeof WebBindings.parseTdmKvnWithPolicy>, TdmParseResult>
>;
type _WebTdmWriteWithPolicy = Assert<
  Equal<ReturnType<WebBindings.Tdm["toKvnStringWithPolicy"]>, TdmWriteResult>
>;
type _WebAgreementRms = Assert<
  Equal<WebBindings.Sp3AgreementMetric["positionRmsM"], number | undefined>
>;
type _WebSp3Write = Assert<Equal<ReturnType<WebBindings.Sp3["toSp3String"]>, string>>;
type _WebSp3WriteWithRounding = Assert<
  Equal<ReturnType<WebBindings.Sp3["toSp3StringWithRounding"]>, Sp3StringWithRounding>
>;
type _Sp3RoundingReportField = Assert<Equal<Sp3RoundingReport["clockRateMaxChangeSPerS"], number>>;
type _WebSp3AccuracyWrite = Assert<
  Equal<
    ReturnType<WebBindings.Sp3["toSp3StringWithAccuracyRounding"]>,
    Sp3StringWithAccuracyRounding
  >
>;
type _WebSp3AccuracyPolicy = Assert<
  Equal<
    Parameters<WebBindings.Sp3["toSp3StringWithAccuracyRounding"]>[0],
    Sp3AccuracyRoundingPolicy
  >
>;
type _Sp3AccuracySigmaField = Assert<
  Equal<Sp3DetailedRoundingReport["accuracySigmas"]["clockSigmaMaxChangeM"], number>
>;
const _conservativeSp3AccuracyPolicy: Sp3AccuracyRoundingPolicy =
  WebBindings.Sp3AccuracyRoundingPolicy.Conservative;
type _WebAntexWrite = Assert<Equal<ReturnType<WebBindings.Antex["toAntexString"]>, string>>;

// The Node declaration target carries the same generated types.
type _NodeDowngradeReturn = Assert<
  Equal<ReturnType<NodeBindings.RinexObs["downgradeToRinex2"]>, NodeRinexObsDowngrade>
>;
type _NodeEpochTime = Assert<
  Equal<NodeBindings.ObsEpoch["epoch"], NodeBindings.ObsEpochTime | undefined>
>;
type _NodeSp3WriteWithRounding = Assert<
  Equal<ReturnType<NodeBindings.Sp3["toSp3StringWithRounding"]>, Sp3StringWithRounding>
>;
type _NodeSp3AccuracyWrite = Assert<
  Equal<
    ReturnType<NodeBindings.Sp3["toSp3StringWithAccuracyRounding"]>,
    Sp3StringWithAccuracyRounding
  >
>;
type _NodePhaseCorrections = Assert<
  Equal<NodeBindings.CarrierPhaseSeries["phaseShiftCorrections"], NodeCarrierPhaseShift[]>
>;
type _NodeTdmComments = Assert<Equal<NodeBindings.Tdm["comments"], NodeTdmComment[]>>;
type _NodeTdmParseWithPolicy = Assert<
  Equal<ReturnType<typeof NodeBindings.parseTdmKvnWithPolicy>, NodeTdmParseResult>
>;
type _NodeAgreementRms = Assert<
  Equal<NodeBindings.Sp3AgreementMetric["positionRmsM"], number | undefined>
>;
type _NodeDowngradeNotAny = Assert<
  Equal<IsAny<ReturnType<NodeBindings.RinexObs["downgradeToRinex2"]>>, false>
>;

// The discriminated unions narrow to one payload each.
type _InEventListsNests = Assert<
  Equal<Extract<ObsDowngradeChange, { kind: "IN_EVENT_LISTS" }>["change"], ObsDowngradeChange>
>;
type _ObservableNotRepresentableCode = Assert<
  Equal<Extract<RinexObsWriteErrorDetail, { kind: "OBSERVABLE_NOT_REPRESENTABLE" }>["code"], string>
>;
type _ScaleFactorsHasNoCode = Assert<
  Equal<
    "code" extends keyof Extract<RinexObsWriteErrorDetail, { kind: "SCALE_FACTORS_IN_VERSION_TWO" }>
      ? true
      : false,
    false
  >
>;
type _AmbiguousCorrections = Assert<
  Equal<Extract<CarrierPhaseShift, { status: "ambiguous" }>["corrections"], (number | null)[]>
>;
type _UnknownShiftHasNoCycles = Assert<
  Equal<
    "cycles" extends keyof Extract<CarrierPhaseShift, { status: "unknown" }> ? true : false,
    false
  >
>;
type _TdmConflictingSecond = Assert<
  Equal<Extract<TdmErrorDetail, { kind: "CONFLICTING_KEYWORD" }>["second"], string>
>;
type _Sp3ResidualNullable = Assert<
  Equal<Extract<Sp3WriteErrorDetail, { kind: "EPOCH_NOT_RESTATABLE" }>["residualS"], number | null>
>;
type _Sp3SatelliteNotRepresentablePrn = Assert<
  Equal<Extract<Sp3WriteErrorDetail, { kind: "SATELLITE_NOT_REPRESENTABLE" }>["prn"], number>
>;

// --- RINEX clock, ANTEX, terrain, BLQ, positioning, RTCM and SBAS ---------------
//
// These declarations live in the `typescript_custom_section` blocks of
// `src/rinex_clock.rs`, `src/antex.rs`, `src/terrain.rs`, `src/tides.rs`,
// `src/spp.rs`, `src/rtcm.rs` and `src/sbas.rs`, read here through
// `types/sidereon-extra.js` as the sections above read theirs.

type AntexCalibration = import("../types/sidereon-extra.js").AntexCalibration;
type AntexErrorDetail = import("../types/sidereon-extra.js").AntexErrorDetail;
type AntexFrequency = import("../types/sidereon-extra.js").AntexFrequency;
type AntexFrequencyRms = import("../types/sidereon-extra.js").AntexFrequencyRms;
type AntexHeader = import("../types/sidereon-extra.js").AntexHeader;
type AntexOuterComment = import("../types/sidereon-extra.js").AntexOuterComment;
type AntexPcvSample = import("../types/sidereon-extra.js").AntexPcvSample;
type AntexPcvType = import("../types/sidereon-extra.js").AntexPcvType;
type BlqParseErrorDetail = import("../types/sidereon-extra.js").BlqParseErrorDetail;
type BlqParseReason = import("../types/sidereon-extra.js").BlqParseReason;
type BlqWriteErrorDetail = import("../types/sidereon-extra.js").BlqWriteErrorDetail;
type DtedHorizontalDatum = import("../types/sidereon-extra.js").DtedHorizontalDatum;
type OceanLoadingBlqBlock = import("../types/sidereon-extra.js").OceanLoadingBlqBlock;
type OceanLoadingBlqComment = import("../types/sidereon-extra.js").OceanLoadingBlqComment;
type RinexClockDiagnostic = import("../types/sidereon-extra.js").RinexClockDiagnostic;
type RinexClockErrorDetail = import("../types/sidereon-extra.js").RinexClockErrorDetail;
type RinexClockHeaderField = import("../types/sidereon-extra.js").RinexClockHeaderField;
type RinexClockHeaderRecord = import("../types/sidereon-extra.js").RinexClockHeaderRecord;
type RinexClockInstant = import("../types/sidereon-extra.js").RinexClockInstant;
type RinexClockNotice = import("../types/sidereon-extra.js").RinexClockNotice;
type RinexClockRecord = import("../types/sidereon-extra.js").RinexClockRecord;
type RinexClockRecordReadingDetail =
  import("../types/sidereon-extra.js").RinexClockRecordReadingDetail;
type RinexClockSkip = import("../types/sidereon-extra.js").RinexClockSkip;
type RinexClockTimeSystemStatus = import("../types/sidereon-extra.js").RinexClockTimeSystemStatus;
type RinexClockWriteDeparture = import("../types/sidereon-extra.js").RinexClockWriteDeparture;
type RinexClockWriteResult = import("../types/sidereon-extra.js").RinexClockWriteResult;
type RtcmEncodeErrorDetail = import("../types/sidereon-extra.js").RtcmEncodeErrorDetail;
type SbasUnassignedMaskCorrections =
  import("../types/sidereon-extra.js").SbasUnassignedMaskCorrections;
type SppRejectedSatellite = import("../types/sidereon-extra.js").SppRejectedSatellite;
type SppRejectionReason = import("../types/sidereon-extra.js").SppRejectionReason;
type TerrainHeightBatchEntry = import("../types/sidereon-extra.js").TerrainHeightBatchEntry;
type TerrainLookupErrorDetail = import("../types/sidereon-extra.js").TerrainLookupErrorDetail;
type NodeRinexClockRecord = import("../pkg/sidereon.cjs").RinexClockRecord;

function compileOnlyRinexClockContracts(
  clock: WebBindings.RinexClock,
  detail: RinexClockErrorDetail,
  notice: RinexClockNotice,
  field: RinexClockHeaderField,
  departure: RinexClockWriteDeparture,
) {
  const records: RinexClockRecord[] = clock.records();
  const headers: RinexClockHeaderRecord[] = clock.headerRecords();
  const status: RinexClockTimeSystemStatus = clock.timeSystemStatus;
  const scale: WebBindings.TimeScale | undefined = clock.timeScale;
  const layout: "v300" | "v304" | undefined = clock.layout;
  const version: number | undefined = clock.version;
  const timeSystem: string | undefined = clock.timeSystem;
  const skipped: RinexClockSkip[] = clock.skippedRecords;
  const diagnostics: RinexClockDiagnostic[] = clock.diagnostics;
  const notices: RinexClockNotice[] = clock.notices;
  const sourceLine: string | undefined = clock.sourceLine(1);
  const strict: RinexClockWriteResult = clock.toRinexStringWithPolicy();
  const lenient: RinexClockWriteResult = clock.toRinexStringWithPolicy("lenient");
  const allowed: RinexClockWriteResult = clock.toRinexStringWithPolicy({
    nearestMicrosecondEpochs: "allow",
  });
  clock.setTimeSystem("GLO");
  clock.setRecordValues(0, [1.0e-4, 1.0e-11]);
  clock.insertRecord(clock.recordCount, {
    recordType: "AS",
    name: "G01",
    epoch: new WebBindings.ClockEpoch(2020, 1, 1, 0, 0, 0),
    values: Float64Array.of(1.0e-4),
  });
  const removed: RinexClockRecord = clock.removeRecord(0);
  const removedCount: number = clock.retainRecords((record) => record.recordType === "AS");
  const editedCount: number = clock.editRecords((record) =>
    record.index === 0 ? [record.values[0]] : null,
  );
  const built: WebBindings.RinexClock = WebBindings.RinexClock.fromClockPoints(
    WebBindings.TimeScale.Utc,
    [
      {
        satellite: "G01",
        points: [
          {
            epoch: { year: 2016, month: 12, day: 31, hour: 23, minute: 59, second: 60 },
            biasS: 1.0e-4,
            additionalValues: [1.0e-11],
          },
        ],
      },
    ],
  );
  const fromRows: WebBindings.RinexClock = WebBindings.RinexClock.fromSeriesRows([
    { satellite: "G01", gpsSeconds: [0], biasS: Float64Array.of(1.0e-4) },
  ]);
  const series: WebBindings.ClockSeries | undefined = clock.seriesFor("G01");
  if (series) {
    const epochs: RinexClockInstant[] = series.epochs;
    const hasGps: Uint8Array = series.hasGpsSeconds;
    const gps: Float64Array = series.gpsSeconds;
    const additional: number[][] = series.additionalValues;
    const seriesScale: WebBindings.TimeScale | undefined = series.timeScale;
    const nanos: string | null = epochs[0].nanos;
    void hasGps;
    void gps;
    void additional;
    void seriesScale;
    void nanos;
  }
  const gpsSeconds: number | undefined = new WebBindings.ClockEpoch(2020, 1, 1, 0, 0, 0).gpsSeconds;

  const record = records[0];
  const epoch: RinexClockInstant | null = record.epoch;
  const lines: string[] = record.sourceLines;
  const surplus: { position: number; value: number }[] = record.surplusValues;
  const line: number | null = record.line;
  const readingDetail: RinexClockRecordReadingDetail | null = record.readingDetail;
  const continuationReadingDetail: RinexClockRecordReadingDetail | null =
    record.continuationReadingDetail;

  if (status.kind === "CONFLICTING") {
    const labels: string[] = status.labels;
    void labels;
  }
  if (detail.kind === "BAD_FIELD") {
    const badLine: number = detail.line;
    const value: string = detail.value;
    void badLine;
    void value;
  } else if (detail.kind === "UNSUPPORTED_TIME_SCALE") {
    const unsupported: string = detail.scale;
    void unsupported;
  }
  if (notice.kind === "SURPLUS_VALUES") {
    const firstLine: number = notice.firstLine;
    void firstLine;
  }
  if (field.kind === "SOLUTION_STATION") {
    const exact: [string, string, string] = field.xyzMm;
    const asNumbers: [number | null, number | null, number | null] = field.xyzMmNumber;
    void exact;
    void asNumbers;
  } else if (field.kind === "CLOCK_REF_COUNT") {
    const start = field.start;
    const year: number | undefined = start?.year;
    void year;
  }
  if (departure.kind === "EPOCH_AT_NEAREST_MICROSECOND") {
    const written: string = departure.written;
    const departed: RinexClockInstant | null = departure.epoch;
    void written;
    void departed;
  }
  void headers;
  void scale;
  void layout;
  void version;
  void timeSystem;
  void skipped;
  void diagnostics;
  void notices;
  void sourceLine;
  void strict;
  void lenient;
  void allowed;
  void removed;
  void removedCount;
  void editedCount;
  void built;
  void fromRows;
  void gpsSeconds;
  void epoch;
  void lines;
  void surplus;
  void line;
  void readingDetail;
  void continuationReadingDetail;
}

function compileOnlyAntexContracts(antex: WebBindings.Antex, detail: AntexErrorDetail) {
  const header: AntexHeader = antex.header;
  const pcvType: AntexPcvType | null = header.pcvType;
  const outer: AntexOuterComment[] = antex.outerComments;
  const skipped: number = antex.skippedRecords;
  const blockCount: number = antex.blockCount;
  const blocks: WebBindings.Antenna[] = antex.antennaBlocks();
  const intervals: WebBindings.Antenna[] = antex.antennaIntervals("BLOCK I");
  const epoch = new WebBindings.AntexDateTime(1994, 4, 17, 23, 59, 59, "9999999");
  const at: WebBindings.Antenna | undefined = antex.antennaAt("BLOCK I", epoch);
  const block = blocks[0];
  const dazi: number | undefined = block.daziDeg;
  const zenithStart: number | undefined = block.zenithStartDeg;
  const calibrations: AntexCalibration[] = block.calibrations;
  const leading: string[] = block.leadingComments;
  const sections: AntexFrequency[] = block.frequencySections();
  const section: AntexFrequency = block.frequency("G01");
  const rms: AntexFrequencyRms | null = section.rms;
  const sample: AntexPcvSample = section.pcvSamples[0];
  const azimuth: number | null = sample.azimuthDeg;
  const until: WebBindings.AntexDateTime | undefined = block.validUntil;
  const digits: string | undefined = until?.fractionDigits;
  const nanosecond: number | undefined = epoch.nanosecond;
  if (detail.kind === "AMBIGUOUS_FREQUENCY") {
    const count: number = detail.sections;
    void count;
  } else if (detail.kind === "INVALID_FIELD") {
    const antennaId: string | null = detail.antennaId;
    void antennaId;
  }
  void pcvType;
  void outer;
  void skipped;
  void blockCount;
  void intervals;
  void at;
  void dazi;
  void zenithStart;
  void calibrations;
  void leading;
  void sections;
  void rms;
  void azimuth;
  void digits;
  void nanosecond;
}

function compileOnlyTerrainAndBlqContracts(
  store: WebBindings.MmapTerrain,
  terrain: WebBindings.DtedTerrain,
  lookup: TerrainLookupErrorDetail,
  parseDetail: BlqParseErrorDetail,
  writeDetail: BlqWriteErrorDetail,
) {
  const batch: TerrainHeightBatchEntry[] = store.heightBatch([[-106.5, 36.5]], {});
  const dted: TerrainHeightBatchEntry[] = terrain.heightBatch([[-106.5, 36.5]], {});
  const entry = batch[0];
  if (entry.ok) {
    const height: number = entry.heightM;
    const none: null = entry.detail;
    void height;
    void none;
  } else {
    const refused: TerrainLookupErrorDetail = entry.detail;
    void refused;
  }
  if (lookup.kind === "UNKNOWN_TERRAIN_ELEVATION") {
    const posting: number = lookup.latitudePosting;
    void posting;
  } else if (lookup.kind === "NON_WGS84_TERRAIN_TILE") {
    const datum: DtedHorizontalDatum = lookup.datum;
    void datum;
  }

  const block: OceanLoadingBlqBlock = WebBindings.parseOceanLoadingBlqBlock("");
  const blocks: OceanLoadingBlqBlock[] = WebBindings.parseOceanLoadingBlqBlocks("");
  const text: string = WebBindings.writeOceanLoadingBlqBlock(block);
  const file: string = WebBindings.writeOceanLoadingBlqBlocks([
    block,
    { station: "WTZR", amplitudeM: [[0]], phaseDeg: [Float64Array.of(0)] },
  ]);
  const comment: OceanLoadingBlqComment = block.comments[0];
  if (comment.placement === "beforeRow") {
    const row: number = comment.row;
    void row;
  } else {
    const row: null = comment.row;
    void row;
  }
  const parseLine: number = parseDetail.line;
  if (parseDetail.kind === "MISSING_COEFFICIENT_ROWS") {
    const found: number = parseDetail.found;
    void found;
  }
  const blockIndex: number = writeDetail.block;
  if (writeDetail.kind === "INVALID_HEADER") {
    const headerReason: BlqParseReason = writeDetail.header;
    void headerReason;
  } else if (writeDetail.kind === "NON_FINITE_COEFFICIENT") {
    const constituent: string = writeDetail.constituent;
    void constituent;
  }
  void dted;
  void blocks;
  void text;
  void file;
  void parseLine;
  void blockIndex;
}

function compileOnlyPositioningContracts(
  spp: WebBindings.SppSolution,
  solution: WebBindings.StaticSolution,
  rtcm: RtcmEncodeErrorDetail,
  sbas: WebBindings.SbasCorrectionStore,
) {
  const rejected: SppRejectedSatellite[] = spp.rejectedSats;
  const reason: SppRejectionReason = rejected[0].reason;
  const perEpoch: SppRejectedSatellite[][] = solution.rejectedSats;
  if (rtcm.kind === "INVALID_INPUT") {
    const why: string = rtcm.reason;
    void why;
  }
  const counts: SbasUnassignedMaskCorrections[] | null = sbas.unassignedMaskCorrections("S29");
  if (counts) {
    const count: bigint = counts[0].count;
    const maskNumber: number = counts[0].maskNumber;
    void count;
    void maskNumber;
  }
  void reason;
  void perEpoch;
}

// Nothing on these boundaries may be inferred as `any`.
type _ClockRecordsNotAny = Assert<
  Equal<IsAny<ReturnType<WebBindings.RinexClock["records"]>>, false>
>;
type _NodeClockRecords = Assert<
  Equal<ReturnType<NodeBindings.RinexClock["records"]>, NodeRinexClockRecord[]>
>;
type _ClockLayout = Assert<Equal<WebBindings.RinexClock["layout"], "v300" | "v304" | undefined>>;
type _ClockTimeScale = Assert<
  Equal<WebBindings.RinexClock["timeScale"], WebBindings.TimeScale | undefined>
>;
type _ClockEpochGpsSeconds = Assert<
  Equal<WebBindings.ClockEpoch["gpsSeconds"], number | undefined>
>;
type _ClockWriteResult = Assert<
  Equal<ReturnType<WebBindings.RinexClock["toRinexStringWithPolicy"]>, RinexClockWriteResult>
>;
type _AntexHeader = Assert<Equal<WebBindings.Antex["header"], AntexHeader>>;
type _AntennaDazi = Assert<Equal<WebBindings.Antenna["daziDeg"], number | undefined>>;
type _AntennaSections = Assert<
  Equal<ReturnType<WebBindings.Antenna["frequencySections"]>, AntexFrequency[]>
>;
type _SppRejected = Assert<Equal<WebBindings.SppSolution["rejectedSats"], SppRejectedSatellite[]>>;
type _SppVariances = Assert<Equal<WebBindings.SppSolution["pseudorangeVariancesM2"], Float64Array>>;
type _SppEffectiveWeights = Assert<Equal<WebBindings.SppSolution["weights"], Float64Array>>;
type _SppMetadataSystems = Assert<Equal<WebBindings.SppSolution["metadata"]["systems"], string[]>>;
type _FdeSolutionComplete = Assert<
  Equal<WebBindings.FdeSolution["solution"], WebBindings.SppSolution>
>;
type _FdeAcceptedRaim = Assert<Equal<WebBindings.FdeSolution["raim"], WebBindings.FdeRaimResult>>;
type _FdeRequestWeightsMode = Assert<
  Equal<WebBindings.FdeRequest["weightsMode"], WebBindings.RaimWeightsMode | null | undefined>
>;
type _FdeRequestBudget = Assert<
  Equal<WebBindings.FdeRequest["maxExclusions"], number | null | undefined>
>;
type _FdeRequestCap = Assert<
  Equal<WebBindings.FdeRequest["maxExclusionRmsM"], number | null | undefined>
>;
type _FdeRequestWeightEntries = Assert<
  Equal<
    WebBindings.FdeRequest["weightEntries"],
    Array<{ satelliteId: string; elevationDeg: number; cn0Dbhz?: number | null }> | null | undefined
  >
>;
type _FdeRequestVarianceOptions = Assert<
  Equal<
    WebBindings.FdeRequest["varianceOptions"],
    | {
        aM?: number | null;
        bM?: number | null;
        model?: "elevation" | "elevation_cn0" | null;
        cn0Dbhz?: number | null;
        cn0ScaleM2?: number | null;
      }
    | null
    | undefined
  >
>;
type _FdeRequestRejectsOldBudget = Assert<
  Equal<"maxIterations" extends keyof WebBindings.FdeRequest ? true : false, false>
>;
type _RaimVariances = Assert<
  Equal<WebBindings.RaimInput["variancesM2"], number[] | Float64Array | null | undefined>
>;
type _RaimWeightModes = Assert<
  Equal<WebBindings.RaimOptions["weightsMode"], WebBindings.RaimWeightsMode | null | undefined>
>;
type _RaimTestable = Assert<Equal<WebBindings.RaimResult["testable"], boolean>>;
type _RangeFdeCap = Assert<
  Equal<WebBindings.RangeFdeOptions["maxExclusionRmsM"], number | null | undefined>
>;
type _QualityErrorKind = Assert<
  Equal<WebBindings.QualityError["detail"]["kind"], WebBindings.QualityErrorKind>
>;
type _UnresolvedSystems = Assert<Equal<WebBindings.FdeUnresolvedSolution["systems"], string[]>>;
type _UnresolvedUsedCount = Assert<Equal<WebBindings.FdeUnresolvedSolution["usedCount"], number>>;
type _StaticRejected = Assert<
  Equal<WebBindings.StaticSolution["rejectedSats"], SppRejectedSatellite[][]>
>;
type _StoreBatch = Assert<
  Equal<ReturnType<WebBindings.MmapTerrain["heightBatch"]>, TerrainHeightBatchEntry[]>
>;
type _DtedBatch = Assert<
  Equal<ReturnType<WebBindings.DtedTerrain["heightBatch"]>, TerrainHeightBatchEntry[]>
>;
type _SbasUnassigned = Assert<
  Equal<
    ReturnType<WebBindings.SbasCorrectionStore["unassignedMaskCorrections"]>,
    SbasUnassignedMaskCorrections[] | null
  >
>;
type _BlqParse = Assert<
  Equal<ReturnType<typeof WebBindings.parseOceanLoadingBlqBlock>, OceanLoadingBlqBlock>
>;
type _RtcmDetailNotAny = Assert<Equal<IsAny<RtcmEncodeErrorDetail>, false>>;
type _AntexDetailFullNotAny = Assert<Equal<IsAny<AntexErrorDetail>, false>>;
type _BlqWriteHeaderReason = Assert<
  Equal<Extract<BlqWriteErrorDetail, { kind: "INVALID_HEADER" }>["header"], BlqParseReason>
>;
type _BlqWriteHasBlock = Assert<
  Equal<Extract<BlqWriteErrorDetail, { kind: "EMPTY_STATION" }>["block"], number>
>;
type _ClockBadFieldLine = Assert<
  Equal<Extract<RinexClockErrorDetail, { kind: "BAD_FIELD" }>["line"], number>
>;
type _ClockInvalidInputHasNoLine = Assert<
  Equal<
    "line" extends keyof Extract<RinexClockErrorDetail, { kind: "INVALID_INPUT" }> ? true : false,
    false
  >
>;

// --- Engine-update surfaces -------------------------------------------------
//
// Results, policies and errors the engine update added. Each is declared by an
// `unchecked_*_type` attribute or the typed overlay, so a boundary that fell
// back to `any` or to a bare `string` fails here in both targets.

type _WebPppFloatUnplaced = Assert<
  Equal<WebBindings.PppFloatSolution["unplacedObservations"], WebBindings.PppUnplacedObservation[]>
>;
type _NodePppFloatUnplaced = Assert<
  Equal<
    NodeBindings.PppFloatSolution["unplacedObservations"],
    NodeBindings.PppUnplacedObservation[]
  >
>;
type _WebPppFixedUnplaced = Assert<
  Equal<WebBindings.PppFixedSolution["unplacedObservations"], WebBindings.PppUnplacedObservation[]>
>;
type _NodePppFixedUnplaced = Assert<
  Equal<
    NodeBindings.PppFixedSolution["unplacedObservations"],
    NodeBindings.PppUnplacedObservation[]
  >
>;
type _WebPppUnplacedShape = Assert<
  Equal<
    WebBindings.PppUnplacedObservation,
    {
      epochIndex: number;
      satelliteId: string;
      ambiguityId: string;
      reason: "codeNotPositive" | "ssrCorrectionExceedsLimit" | (string & {});
      ssrCorrectionSize?: WebBindings.SsrCorrectionSize;
    }
  >
>;
type _WebPppScreenRemovals = Assert<
  Equal<WebBindings.PppFloatSolution["residualScreenRemovals"], WebBindings.PppObservationRef[]>
>;
type _NodePppScreenRemovals = Assert<
  Equal<NodeBindings.PppFloatSolution["residualScreenRemovals"], NodeBindings.PppObservationRef[]>
>;

type ExpectedUt1Degraded = "beforeCoverage" | "afterCoverage" | undefined;
type _WebInstantUt1 = Assert<Equal<WebBindings.Instant["ut1Degraded"], ExpectedUt1Degraded>>;
type _NodeInstantUt1 = Assert<Equal<NodeBindings.Instant["ut1Degraded"], ExpectedUt1Degraded>>;
type _WebSppUt1 = Assert<Equal<WebBindings.SppSolution["ut1Degraded"], ExpectedUt1Degraded>>;
type _NodeSppUt1 = Assert<Equal<NodeBindings.SppSolution["ut1Degraded"], ExpectedUt1Degraded>>;
type _WebCoverageUt1 = Assert<Equal<WebBindings.CoverageGrid["ut1Degraded"], ExpectedUt1Degraded>>;
type _NodeCoverageUt1 = Assert<
  Equal<NodeBindings.CoverageGrid["ut1Degraded"], ExpectedUt1Degraded>
>;
type _WebCoverageCellError = Assert<
  Equal<
    ReturnType<WebBindings.CoverageGrid["cellError"]>,
    (Error & { detail: WebBindings.LookAngleErrorDetail }) | undefined
  >
>;
type _NodeCoverageCellError = Assert<
  Equal<
    ReturnType<NodeBindings.CoverageGrid["cellError"]>,
    (Error & { detail: NodeBindings.LookAngleErrorDetail }) | undefined
  >
>;
type _WebUt1ValidatedShape = Assert<
  Equal<
    WebBindings.Ut1Validated<number>,
    { value: number; ut1Degraded: "beforeCoverage" | "afterCoverage" | null }
  >
>;
type _WebGmstValidity = Assert<
  Equal<
    ReturnType<WebBindings.Instant["gmstRadiansWithValidity"]>,
    WebBindings.Ut1Validated<number>
  >
>;
type _NodeGmstValidity = Assert<
  Equal<
    ReturnType<NodeBindings.Instant["gmstRadiansWithValidity"]>,
    NodeBindings.Ut1Validated<number>
  >
>;
type _WebSunValidity = Assert<
  Equal<
    ReturnType<typeof WebBindings.sunAzElWithValidity>,
    WebBindings.Ut1Validated<WebBindings.BodyAzEl>
  >
>;
type _NodeSunValidity = Assert<
  Equal<
    ReturnType<typeof NodeBindings.sunAzElWithValidity>,
    NodeBindings.Ut1Validated<NodeBindings.BodyAzEl>
  >
>;
type _WebLookValidity = Assert<
  Equal<
    ReturnType<WebBindings.Tle["lookAnglesWithValidity"]>,
    WebBindings.Ut1Validated<WebBindings.LookAngles>
  >
>;

type _WebBiasLookup = Assert<
  Equal<ReturnType<WebBindings.BiasSet["codeOsbSeconds"]>, WebBindings.BiasLookup>
>;
type _NodeBiasLookup = Assert<
  Equal<ReturnType<NodeBindings.BiasSet["codeOsbSeconds"]>, NodeBindings.BiasLookup>
>;
type _WebBiasLineCounts = Assert<
  Equal<WebBindings.BiasSet["lineCounts"], WebBindings.BiasLineCounts>
>;
type _NodeBiasLineCounts = Assert<
  Equal<NodeBindings.BiasSet["lineCounts"], NodeBindings.BiasLineCounts>
>;

type _WebApHistory = Assert<
  Equal<ReturnType<WebBindings.SpaceWeatherTable["apHistoryAt"]>, WebBindings.SpaceWeatherApHistory>
>;
type _NodeApHistory = Assert<
  Equal<
    ReturnType<NodeBindings.SpaceWeatherTable["apHistoryAt"]>,
    NodeBindings.SpaceWeatherApHistory
  >
>;
type _WebApHistoryParameters = Assert<
  Equal<
    Parameters<WebBindings.SpaceWeatherTable["apHistoryAt"]>,
    [epoch_j2000_s: number, policy?: WebBindings.SpaceWeatherPolicyInput | undefined]
  >
>;
type _WebSampleAtParameters = Assert<
  Equal<
    Parameters<WebBindings.SpaceWeatherTable["sampleAt"]>,
    [epoch_j2000_s: number, policy?: WebBindings.SpaceWeatherPolicyInput | undefined]
  >
>;

type _WebSbasEmsLogParameters = Assert<
  Equal<
    Parameters<typeof WebBindings.parseSbasEmsLog>,
    [text: string, options?: WebBindings.SbasLogOptions | undefined]
  >
>;
type _NodeSbasRtklibLogParameters = Assert<
  Equal<
    Parameters<typeof NodeBindings.parseSbasRtklibLog>,
    [text: string, options?: NodeBindings.SbasLogOptions | undefined]
  >
>;

type _WebOmmArray = Assert<
  Equal<ReturnType<typeof WebBindings.parseOmmJsonArray>, WebBindings.OmmArray>
>;
type _NodeOmmArray = Assert<
  Equal<ReturnType<typeof NodeBindings.parseOmmCsvArray>, NodeBindings.OmmArray>
>;
type _WebSgp4FromOmm = Assert<
  Equal<ReturnType<typeof WebBindings.Sgp4Satellite.fromOmm>, WebBindings.Sgp4Satellite>
>;
type _NodeSgp4FromOmm = Assert<
  Equal<ReturnType<typeof NodeBindings.Sgp4Satellite.fromOmm>, NodeBindings.Sgp4Satellite>
>;
type _WebSgp4OmmPropagation = Assert<
  Equal<ReturnType<WebBindings.Sgp4Satellite["propagate"]>, WebBindings.TlePropagation>
>;
type _NodeSgp4OmmPropagation = Assert<
  Equal<ReturnType<NodeBindings.Sgp4Satellite["propagate"]>, NodeBindings.TlePropagation>
>;
type _WebTleRejected = Assert<
  Equal<WebBindings.ParsedTleFile["rejected"], WebBindings.RejectedTleRecord[]>
>;
type _WebSppRejected = Assert<
  Equal<WebBindings.SppSolution["rejectedSats"], WebBindings.SppRejectedSatellite[]>
>;
type _WebOemSkippedStates = Assert<
  Equal<WebBindings.Oem["skippedStates"], WebBindings.OemSkippedState[]>
>;
type _WebSpkKernelsState = Assert<
  Equal<ReturnType<WebBindings.SpkKernels["stateInFrame"]>, WebBindings.SpkState>
>;
type _WebCdmCovarianceRtn = Assert<
  Equal<ReturnType<WebBindings.CdmObject["toCovarianceRtn"]>, number[][]>
>;

type _WebObserve = Assert<Equal<ReturnType<typeof WebBindings.observe>, WebBindings.ObserveResult>>;
type _NodeObserveSpkBody = Assert<
  Equal<ReturnType<typeof NodeBindings.observeSpkBody>, NodeBindings.ObserveResult>
>;
type _WebObserveValidity = Assert<
  Equal<
    ReturnType<typeof WebBindings.observeWithValidity>,
    WebBindings.Ut1Validated<WebBindings.ObserveResult>
  >
>;
type _NodeObserveSpkValidity = Assert<
  Equal<
    ReturnType<typeof NodeBindings.observeSpkBodyWithValidity>,
    NodeBindings.Ut1Validated<NodeBindings.ObserveResult>
  >
>;
type _WebObserveParameters = Assert<
  Equal<
    Parameters<typeof WebBindings.observe>,
    [
      station: WebBindings.ObserveStation,
      epoch: WebBindings.EpochInput,
      target: string,
      options?: WebBindings.ObserveOptions | null | undefined,
    ]
  >
>;
type _WebMeridianTransits = Assert<
  Equal<ReturnType<typeof WebBindings.meridianTransits>, WebBindings.MeridianTransitEvent[]>
>;
type _NodeMeridianTransitsSpk = Assert<
  Equal<ReturnType<typeof NodeBindings.meridianTransitsSpk>, NodeBindings.MeridianTransitEvent[]>
>;
type _WebMeridianValidity = Assert<
  Equal<
    ReturnType<typeof WebBindings.meridianTransitsWithValidity>,
    WebBindings.Ut1Validated<WebBindings.MeridianTransitEvent[]>
  >
>;
type _NodeMeridianSpkValidity = Assert<
  Equal<
    ReturnType<typeof NodeBindings.meridianTransitsSpkWithValidity>,
    NodeBindings.Ut1Validated<NodeBindings.MeridianTransitEvent[]>
  >
>;
type _WebMeridianTransitShape = Assert<
  Equal<
    WebBindings.MeridianTransitEvent,
    { timeUnixUs: number; kind: "upper" | "lower" | (string & {}); altitudeDeg: number }
  >
>;
// A kind or reason a later engine adds crosses under its own name, so the
// declared unions stay open while still offering the named literals.
type _WebUnplacedReasonOpen = Assert<
  Equal<
    WebBindings.PppUnplacedObservation["reason"],
    "codeNotPositive" | "ssrCorrectionExceedsLimit" | (string & {})
  >
>;
type _WebPppSolveOptions = Assert<
  Equal<WebBindings.PppFloatSolution["solveOptions"], WebBindings.PppAppliedSolveOptions>
>;
type _NodePppSolveOptions = Assert<
  Equal<NodeBindings.PppFloatSolution["solveOptions"], NodeBindings.PppAppliedSolveOptions>
>;

type ExpectedSolveStatus =
  | "GradientTolerance"
  | "CostTolerance"
  | "StepTolerance"
  | "MaxEvaluations"
  | "SelectionSettled"
  | "OuterBudgetExhausted"
  | "OuterOscillation";
type _WebSolveStatus = Assert<Equal<WebBindings.SolveStatus, ExpectedSolveStatus>>;
type _WebSppMetadata = Assert<
  Equal<WebBindings.SppSolution["metadata"], WebBindings.SppSolveMetadata>
>;
type _NodeSppMetadata = Assert<
  Equal<NodeBindings.SppSolution["metadata"], NodeBindings.SppSolveMetadata>
>;
type _WebStaticMetadata = Assert<
  Equal<WebBindings.StaticSolution["metadata"], WebBindings.StaticSolveMetadata>
>;
type _WebSppMetadataStatus = Assert<
  Equal<WebBindings.SppSolveMetadata["status"], ExpectedSolveStatus>
>;

type ExpectedTroposphereFrameValueErrorDetail = {
  readonly family: "FrameValueError";
  readonly kind: "FRAME_VALUE_INVALID_INPUT";
  readonly message: string;
  readonly field: string;
  readonly reason: string;
};
type ExpectedTroposphereTimeModelErrorDetail = {
  readonly family: "TimeModelError";
  readonly kind: "TIME_MODEL_INVALID_INPUT";
  readonly message: string;
  readonly field: string;
  readonly reason: string;
};
type _TroposphereErrorDetail = Assert<
  Equal<
    WebBindings.TroposphereCoreError["detail"],
    | WebBindings.CoreErrorDetail
    | ExpectedTroposphereFrameValueErrorDetail
    | ExpectedTroposphereTimeModelErrorDetail
  >
>;

const selectorRequest: WebBindings.SppRequest = {
  observations: [{ satelliteId: "J01", pseudorangeM: 22_000_000 }],
  tRxJ2000S: 0,
  tRxSecondOfDayS: 0,
  dayOfYear: 1,
  qzssClock: "separate",
  troposphereModel: "saastamoinenNiell",
};
const rinexSelectors: WebBindings.RinexSppOptions = {
  qzssClock: "gps",
  troposphereModel: "rtklib",
};
const staticSelectors: WebBindings.StaticSolveOptions = {
  qzssClock: "separate",
  troposphereModel: "rtklib",
};
const pppTideConstants: WebBindings.PppCorrectionOptions = {
  stationTideConstants: StationTideConstants.IersRoutine,
  ut1Validity: "permissive",
};
void [selectorRequest, rinexSelectors, staticSelectors, pppTideConstants];

// Positioning failures: one detail union across every SPP-family solve.
type _WebBatchErrorDetail = Assert<
  Equal<
    ReturnType<WebBindings.SppBatchSolution["error"]>,
    WebBindings.PositioningErrorDetail | undefined
  >
>;
type _NodeRinexBatchErrorDetail = Assert<
  Equal<
    ReturnType<NodeBindings.RinexSppSolutionBatch["error"]>,
    NodeBindings.PositioningErrorDetail | undefined
  >
>;
type _WebSsrSelectedPositionClock = Assert<
  Equal<
    ReturnType<WebBindings.SsrCorrectedEphemeris["selectedPositionClockAtQueries"]>,
    WebBindings.Ut1Validated<WebBindings.SelectedPositionClock> | null
  >
>;
type _NodeSsrTransmitEpochClock = Assert<
  Equal<
    ReturnType<NodeBindings.SsrCorrectedEphemeris["transmitEpochClockAtQueries"]>,
    NodeBindings.Ut1Validated<number> | null
  >
>;
type _WebSsrClockRelativity = Assert<
  Equal<
    ReturnType<WebBindings.SsrCorrectedEphemeris["clockRelativityAtQuery"]>,
    WebBindings.ClockRelativity
  >
>;
type _WebPositioningErrorKinds = Assert<
  Equal<
    WebBindings.PositioningErrorDetail["kind"],
    | "INVALID_INPUT"
    | "TOO_FEW_SATELLITES"
    | "TOO_FEW_MEASUREMENTS"
    | "SINGULAR"
    | "DUPLICATE_OBSERVATION"
    | "EPHEMERIS_LOST"
    | "SELECTION_UNSETTLED"
    | "UT1_OUTSIDE_COVERAGE"
    | "SOLUTION_REJECTED"
    | "NO_COARSE_SOLUTION"
    | "EMPTY_EPOCHS"
    | "EPOCH_INPUT"
    | "PRECISE_SOLVE_FAILED"
    | "BROADCAST_SOLVE_FAILED"
    | "FAULT_UNRESOLVED"
    | "RAIM_CONFIGURATION"
    | "OBSERVATION"
    | "MISSING_APPROX_POSITION"
    | "UNDEFINED_RECEIVE_TIME"
    | "DGNSS_INVALID_INPUT"
    | "RTK_FLOAT"
    | "RTK_FIXED"
    | "OTHER"
  >
>;
type SelectionUnsettledDetail = Extract<
  WebBindings.PositioningErrorDetail,
  { kind: "SELECTION_UNSETTLED" }
>;
type _WebSelectionUnsettledPasses = Assert<Equal<SelectionUnsettledDetail["passes"], number>>;
type EpochInputDetail = Extract<WebBindings.PositioningErrorDetail, { kind: "EPOCH_INPUT" }>;
type _WebEpochInputCause = Assert<
  Equal<EpochInputDetail["cause"], WebBindings.PositioningErrorDetail>
>;
type _WebPositioningErrorShape = Assert<
  Equal<WebBindings.PositioningError["detail"], WebBindings.PositioningErrorDetail>
>;
type FaultUnresolvedDetail = Extract<
  WebBindings.PositioningErrorDetail,
  { kind: "FAULT_UNRESOLVED" }
>;
type _WebFaultUnresolvedGeometryQuality = Assert<
  Equal<FaultUnresolvedDetail["solution"]["geometryQuality"], WebBindings.FdeGeometryQuality>
>;
type ObservationDetail = Extract<WebBindings.PositioningErrorDetail, { kind: "OBSERVATION" }>;
type _WebObservationCause = Assert<Equal<ObservationDetail["cause"], WebBindings.CoreErrorDetail>>;
type RtkFixedDetail = Extract<WebBindings.PositioningErrorDetail, { kind: "RTK_FIXED" }>;
type _WebRtkFixedCause = Assert<
  Equal<RtkFixedDetail["cause"], WebBindings.ValidatedFixedSolveErrorDetail>
>;
type RtkResidualDetail = Extract<
  WebBindings.ValidatedFixedSolveErrorDetail,
  { kind: "RESIDUAL_VALIDATION_FAILED" }
>;
type _WebRtkResidualPayload = Assert<
  Equal<RtkResidualDetail["outlier"], WebBindings.ResidualValidationOutlierDetail>
>;
type RtkFloatDetail = Extract<WebBindings.PositioningErrorDetail, { kind: "RTK_FLOAT" }>;
type _WebRtkFloatCause = Assert<Equal<RtkFloatDetail["cause"], WebBindings.FloatSolveErrorDetail>>;
type RtkFloatInvalidInput = Extract<WebBindings.FloatSolveErrorDetail, { kind: "INVALID_INPUT" }>;
type _WebRtkInputKind = Assert<
  Equal<
    RtkFloatInvalidInput["inputKind"],
    | "non_finite"
    | "not_positive"
    | "negative"
    | "out_of_range"
    | "missing"
    | "float_parse"
    | "int_parse"
    | "invalid_civil_date"
    | "invalid_civil_time"
  >
>;

function compileOnlyCoreErrorCauseContracts(detail: WebBindings.CoreErrorDetail) {
  if (detail.kind === "SP3_EPOCH_INTERVAL") {
    const decimal: string = detail.value.decimal;
    const bits: string = detail.value.bitsHex;
    // @ts-expect-error ExactFloat is an object, not a lossy number/string slot.
    const roundedValue: string = detail.value;
    void decimal;
    void bits;
    void roundedValue;
  }

  if (detail.kind === "TERRAIN_TILE") {
    const dted: CoreDtedTileErrorDetail = detail.cause;
    if (dted.kind === "outside") {
      const exact: CoreErrorExactFloat = dted.longitude;
      const bits: string = exact.bitsHex;
      // @ts-expect-error Outside carries exact floats, not a posting index.
      const absentIndex: number = dted.longitudeIndex;
      void bits;
      void absentIndex;
    }
    if (dted.kind === "negativePostingIndex") {
      const index: string = dted.index;
      // @ts-expect-error The signed index is decimal text to retain i64 exactly.
      const roundedIndex: number = dted.index;
      void index;
      void roundedIndex;
    }
  }

  if (detail.kind === "IONEX_OUT_OF_COVERAGE") {
    const coverage: IonexCoverageError = detail.cause;
    const coverageKind: IonexCoverageError["kind"] = coverage.kind;
    // @ts-expect-error Coverage errors do not carry a missing-node gap.
    const absentGap: IonexNodeGap = detail.cause.earlier;
    void coverageKind;
    void absentGap;
  }

  if (detail.kind === "IONEX_NODES_NOT_AVAILABLE") {
    const gap: IonexNodeGap = detail.cause;
    const earlier: IonexNodeGap["earlier"] = gap.earlier;
    // @ts-expect-error Node gaps do not have a top-level refusal kind.
    const absentKind: string = gap.kind;
    void earlier;
    void absentKind;
  }

  if (detail.kind === "IONEX_SLANT_UNAVAILABLE") {
    const refusal: IonexSlantRefusal = detail.cause;
    const refusalMessage: string = refusal.message;
    void refusalMessage;
  }

  if (detail.kind === "IONEX_EPOCH") {
    const epoch: CoreIonexEpochErrorDetail = detail.cause;
    if (epoch.kind === "yearOutOfField") {
      const seconds: string = epoch.utcJ2000S;
      // @ts-expect-error The i64 value is not a JavaScript number.
      const roundedSeconds: number = epoch.utcJ2000S;
      void seconds;
      void roundedSeconds;
    }
  }

  if (detail.kind === "SBAS_ENCODE") {
    const sbas: CoreSbasEncodeCause = detail.cause;
    if (sbas.kind === "fieldOutOfRange") {
      const value: string = sbas.value;
      const width: number = sbas.width;
      void value;
      void width;
    }
  }

  if (detail.kind === "RTCM_ENCODE") {
    const rtcm: CoreRtcmEncodeCause = detail.cause;
    if (rtcm.kind === "negativeZeroWithValue") {
      const value: string = rtcm.value;
      // @ts-expect-error The source i64 is preserved as decimal text.
      const roundedValue: number = rtcm.value;
      void value;
      void roundedValue;
    }
    if (rtcm.kind === "strictDeparture") {
      const departure: CoreRtcmDepartureDetail = rtcm.departure;
      const message: string = departure.message;
      void message;
    }
    if (rtcm.kind === "msmOptional") {
      const problem: CoreRtcmMsmOptionalProblem = rtcm.problem;
      if (problem.kind === "invalidValue") {
        const value: string = problem.value;
        void value;
      }
    }
  }

  if (detail.kind === "RTCM_CONVERSION") {
    const conversion: CoreRtcmConversionCause = detail.cause;
    if (conversion.kind === "fitInterval") {
      const record: CoreRtcmLnavRecordError = conversion.error;
      if (record.kind === "weekMismatch") {
        const fullWeek: number = record.fullWeek;
        const decodedWeek: string = record.decodedWeek;
        void fullWeek;
        void decodedWeek;
      }
    }
  }
}

type _DomainErrorFamilies = Assert<
  Equal<
    DomainErrorDetail["family"],
    | "anomaly"
    | "elements"
    | "equinoctial"
    | "propagation"
    | "frameTransform"
    | "scenario"
    | "exactCache"
  >
>;
type _AnomalyExactFloat = Assert<
  Equal<Extract<AnomalyErrorDetail["cause"], { kind: "beyondAsymptote" }>["nu"], ExactFloatDetail>
>;
type _ElementErrors = Assert<Equal<ElementsErrorDetail["family"], "elements">>;
type _EquinoctialNestedCause = Assert<
  Equal<
    Extract<EquinoctialErrorDetail["cause"], { kind: "elements" }>["cause"]["kind"],
    ElementsErrorDetail["cause"]["kind"]
  >
>;
type _PropagationReasons = Assert<
  Equal<
    Extract<PropagationErrorDetail["cause"], { kind: "ut1OutsideCoverage" }>["reason"],
    "beforeCoverage" | "afterCoverage"
  >
>;
type _FrameTransformFamily = Assert<Equal<FrameDomainErrorDetail["family"], "frameTransform">>;
type _ScenarioFamily = Assert<Equal<ScenarioErrorDetail["family"], "scenario">>;
type _CatalogDetailsAreTyped = Assert<
  Equal<Extract<DataCatalogErrorDetail, { kind: "invalidCoordinate" }>["latitudeBitsHex"], string>
>;
type _ExactCacheFamily = Assert<Equal<ExactCacheErrorDetail["family"], "exactCache">>;

type _WebObservablesErrorKinds = Assert<
  Equal<
    WebBindings.ObservablesErrorDetail["kind"],
    "INVALID_INPUT" | "NO_EPHEMERIS" | "EPHEMERIS" | "MEDIA"
  >
>;
type _WebVelocityErrorKinds = Assert<
  Equal<
    WebBindings.VelocityErrorDetail["kind"],
    | "NO_OBSERVATIONS"
    | "TOO_FEW_SATELLITES"
    | "SINGULAR_GEOMETRY"
    | "DUPLICATE_OBSERVATION"
    | "INVALID_CARRIER"
    | "INVALID_INPUT"
    | "INVALID_OBSERVATION"
    | "INVALID_RECEIVER_STATE"
  >
>;

// A near-real-time product of Wuhan University is an exact identity like any other.
const _nearRealTimeIdentity: WebBindings.ExactProductIdentityInput = {
  family: "sp3",
  analysisCenter: "wum_nrt",
  publisher: "WUM",
  solutionClass: "near_real_time",
  campaign: "MGX",
  filenameVersion: 0,
  year: 2026,
  month: 6,
  day: 25,
  issue: "1200",
  span: "02D",
  sample: "05M",
  officialFilename: "WUM0MGXNRT_20261761200_02D_05M_ORB.SP3",
  format: "SP3",
};
const _unknownPublisher: WebBindings.ExactProductIdentityInput = {
  ..._nearRealTimeIdentity,
  // @ts-expect-error The publisher is one of the tokens of the catalog.
  publisher: "WHU",
};
type _NodePublishers = Assert<
  Equal<NodeBindings.ExactProductIdentityInput["publisher"], "IGS" | "COD" | "ESA" | "GFZ" | "WUM">
>;
type _NodeSolutionClasses = Assert<
  Equal<
    NodeBindings.ExactProductIdentityInput["solutionClass"],
    "final" | "rapid" | "ultra_rapid" | "predicted" | "near_real_time" | "broadcast"
  >
>;
type _ContinuityDefectKinds = Assert<
  Equal<
    WebBindings.ContinuityDefect["kind"],
    | "duplicate_epoch"
    | "single_sample_series"
    | "unusable_sample"
    | "speed_bound"
    | "hold_out_residual"
  >
>;
type _DeErrorKinds = Assert<
  Equal<
    WebBindings.DeErrorDetail["kind"],
    "invalidFile" | "nonFiniteEpoch" | "outsideCoverage" | "nonFiniteState" | "unknown"
  >
>;

// RTCM: the decoded message IR, stream diagnostics and departures are typed.
type _WebDecodeRtcm = Assert<
  Equal<ReturnType<typeof WebBindings.decodeRtcm>, WebBindings.RtcmMessage[]>
>;
type _WebDecodeRtcmStream = Assert<
  Equal<ReturnType<typeof WebBindings.decodeRtcmStream>, WebBindings.RtcmStream>
>;
type _NodeDecodeRtcmFrame = Assert<
  Equal<ReturnType<typeof NodeBindings.decodeRtcmFrame>, NodeBindings.RtcmFrame>
>;
type _WebStreamDepartures = Assert<
  Equal<WebBindings.RtcmStream["diagnostics"]["departures"], WebBindings.RtcmDeparture[]>
>;
type _WebRtcmMessageTypes = Assert<
  Equal<
    WebBindings.RtcmMessage["type"],
    | "msm"
    | "legacyObservations"
    | "networkAuxiliaryStation"
    | "networkCorrectionDifferences"
    | "networkResiduals"
    | "physicalReferenceStation"
    | "fkpGradients"
    | "stationCoordinates"
    | "antennaDescriptor"
    | "systemParameters"
    | "text"
    | "glonassCodePhaseBiases"
    | "gpsEphemeris"
    | "glonassEphemeris"
    | "beidouEphemeris"
    | "navicEphemeris"
    | "qzssEphemeris"
    | "galileoFnavEphemeris"
    | "galileoInavEphemeris"
    | "ssr"
    | "ssrVtec"
    | "helmertTransformation"
    | "residualGrid"
    | "projection"
    | "unsupported"
  >
>;
type GpsEph = Extract<WebBindings.RtcmMessage, { type: "gpsEphemeris" }>;
type _WebGpsEphRawBits = Assert<Equal<GpsEph["sqrtA"], bigint>>;
type _WebEncodeRtcmInput = Assert<
  Equal<Parameters<typeof WebBindings.encodeRtcm>[0], WebBindings.RtcmMessageInput>
>;
type _WebRtcmSatelliteInput = Assert<
  Equal<Parameters<typeof WebBindings.rtcmEphemerisSatellite>[0], WebBindings.RtcmMessage>
>;
type _WebRtcmSatelliteResult = Assert<
  Equal<ReturnType<typeof WebBindings.rtcmEphemerisSatellite>, string>
>;
type _WebRtcmBroadcastRecord = Assert<
  Equal<
    ReturnType<typeof WebBindings.rtcmEphemerisToBroadcastRecord>,
    WebBindings.BroadcastRecordJs
  >
>;
type _WebRtcmVtecEvaluation = Assert<
  Equal<ReturnType<typeof WebBindings.evaluateRtcmSsrVtec>, WebBindings.RtcmSsrVtecEvaluation>
>;
type _WebRtcmConversionError = Assert<
  Equal<WebBindings.RtcmConversionErrorDetail["core"], WebBindings.RtcmConversionCoreDetail>
>;
type RtcmEncodeConversionCause = Extract<
  NodeBindings.RtcmEncodeErrorDetail,
  { kind: "RTCM_CONVERSION" }
>["core"];
type _RtcmEncodeConversionCause = Assert<
  Equal<RtcmEncodeConversionCause, WebBindings.RtcmConversionCoreDetail>
>;
type _CoreRtcmConversionKinds = Assert<
  Equal<CoreRtcmConversionCause["kind"], RtcmEncodeConversionCause["kind"]>
>;
const rtcmConversionErrorNames: Record<RtcmEncodeConversionCause["kind"], string> = {
  satelliteIdOutOfRange: "satellite ID out of range",
  invalidSatellite: "invalid satellite",
  sbasPrnOutsideWindow: "SBAS PRN outside window",
  noLnavRecord: "missing LNAV record",
  weekMismatch: "week mismatch",
  navicWeekMismatch: "NavIC week mismatch",
  timeNotRepresentable: "time not representable",
  galileoWeekOverflow: "Galileo week overflow",
  sisaNoPrediction: "missing SISA prediction",
  sisaSpare: "spare SISA index",
  uraOutOfRange: "URA out of range",
  uraNoPrediction: "missing URA prediction",
  fitInterval: "invalid fit interval",
  vtecEvaluation: "VTEC evaluation",
  unrecognizedRtcmConversionError: "unrecognized RTCM conversion error",
};
void rtcmConversionErrorNames;
type _RtcmGlonassConversionKinds = Assert<
  Equal<
    Exclude<RtcmGlonassConversionErrorDetail["core"]["kind"], RtcmEncodeConversionCause["kind"]>,
    | "glonassFrequencyChannelOutOfRange"
    | "glonassStatusOutOfRange"
    | "glonassUnsignedOutOfRange"
    | "glonassSignMagnitudeOutOfRange"
  >
>;
type _NodeRtcmGlonassConversionDetail = Assert<
  Equal<NodeBindings.RtcmGlonassConversionErrorDetail, RtcmGlonassConversionErrorDetail>
>;

// Every decoded message is an acceptable encoder input.
type _WebDecodedIsInput = Assert<
  WebBindings.RtcmMessage extends WebBindings.RtcmMessageInput ? true : false
>;

// RINEX lint: every finding carries a typed detail.
type _WebLintReport = Assert<
  Equal<ReturnType<typeof WebBindings.lintRinexObs>, WebBindings.RinexLintReport>
>;
type _WebBiasNoticeDetails = Assert<
  Equal<NodeBindings.BiasSet["noticeDetails"], BiasNoticeDetail[]>
>;
type _WebBiasSinexTextWriter = Assert<
  Equal<ReturnType<NodeBindings.BiasSet["toBiasSinexText"]>, string>
>;
type _WebBiasSinexBytesWriter = Assert<
  Equal<ReturnType<NodeBindings.BiasSet["toBiasSinexBytes"]>, Uint8Array>
>;
type _WebCodeDcbTextWriter = Assert<
  Equal<ReturnType<NodeBindings.BiasSet["toCodeDcbText"]>, string>
>;
type _WebCodeDcbBytesWriter = Assert<
  Equal<ReturnType<NodeBindings.BiasSet["toCodeDcbBytes"]>, Uint8Array>
>;
type _WebChi2InverseCdf = Assert<Equal<ReturnType<typeof WebBindings.chi2Inv>, number>>;
type _NodeChi2InverseCdf = Assert<Equal<ReturnType<typeof NodeBindings.chi2Inv>, number>>;
type _WebBiasErrorDetail = Assert<Equal<BiasError["detail"], NodeBindings.BiasErrorDetail>>;
type _WebRtkPredictionEpoch = Assert<
  Equal<NodeBindings.RtkArcEpoch["predictionEpoch"], NodeBindings.ExactEpoch | null | undefined>
>;
type _WebRtkDualGapEpoch = Assert<
  Equal<
    NodeBindings.RtkDualFrequencyArcEpoch["gapEpoch"],
    NodeBindings.ExactEpoch | null | undefined
  >
>;
type LintGap = Extract<WebBindings.RinexLintFindingDetail, { kind: "OBS_EPOCH_GAP" }>;
type _WebLintGapFields = Assert<Equal<LintGap["gapS"] | LintGap["intervalS"], number>>;

type _RejectedTleTypedIssue = Assert<
  Equal<NodeBindings.RejectedTleRecord["detail"], NodeBindings.TleRecordIssueDetail>
>;
type _ResonanceBudgetIsExact = Assert<
  Equal<
    Extract<NodeBindings.Sgp4ErrorDetail["cause"], { kind: "resonanceStepBudget" }>["budget"],
    string
  >
>;
type _Sgp4InputErrorKinds = Assert<
  Equal<
    NodeBindings.Sgp4InputErrorKind,
    | "nonFinite"
    | "notPositive"
    | "negative"
    | "outOfRange"
    | "missing"
    | "floatParse"
    | "intParse"
    | "invalidCivilDate"
    | "invalidCivilTime"
  >
>;
type _Sgp4ErrorFamilies = Assert<
  Equal<
    NodeBindings.Sgp4OperationErrorDetail["family"],
    "sgp4" | "tle" | "lookAngle" | "pass" | "tleFit" | "sgp4Batch" | "passBatch"
  >
>;
type _Sgp4FamilyPayloads = Assert<
  Equal<
    Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "sgp4" }>,
    NodeBindings.Sgp4ErrorDetail
  >
> &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "tle" }>,
      NodeBindings.TleErrorDetail
    >
  > &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "lookAngle" }>,
      NodeBindings.LookAngleErrorDetail
    >
  > &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "pass" }>,
      NodeBindings.PassErrorDetail
    >
  > &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "tleFit" }>,
      NodeBindings.TleFitErrorDetail
    >
  > &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "sgp4Batch" }>,
      NodeBindings.Sgp4BatchErrorDetail
    >
  > &
  Assert<
    Equal<
      Extract<NodeBindings.Sgp4OperationErrorDetail, { family: "passBatch" }>,
      NodeBindings.PassBatchErrorDetail
    >
  > &
  Assert<Equal<NodeBindings.PassBatchErrorDetail["cause"]["cause"], NodeBindings.PassErrorCause>>;
type _Sgp4FamilyCauses = Assert<
  Equal<NodeBindings.Sgp4ErrorDetail["cause"], NodeBindings.Sgp4ErrorCause>
> &
  Assert<Equal<NodeBindings.TleErrorDetail["cause"], NodeBindings.TleErrorCause>> &
  Assert<Equal<NodeBindings.LookAngleErrorDetail["cause"], NodeBindings.LookAngleErrorCause>> &
  Assert<Equal<NodeBindings.PassErrorDetail["cause"], NodeBindings.PassErrorCause>> &
  Assert<Equal<NodeBindings.TleFitErrorDetail["cause"], NodeBindings.TleFitErrorCause>> &
  Assert<Equal<NodeBindings.Sgp4BatchErrorDetail["cause"], NodeBindings.Sgp4BatchErrorCause>>;
type _DecayLatchPropagationErrors = Assert<
  Equal<
    NodeBindings.DecayLatchPropagation["errors"],
    Array<{ message: string; cause: NodeBindings.DecayLatchedErrorCause } | null>
  >
>;
type _Sgp4FitBestEffortRetained = Assert<
  Equal<
    Extract<NodeBindings.TleFitErrorCause, { kind: "didNotConverge" }>["bestEffortFit"],
    NodeBindings.Sgp4BestEffortFit
  >
>;
type _Sgp4FitAxesAreThreeExactValues = Assert<
  Equal<
    NodeBindings.Sgp4FitStatistics["rms_position_axes_km"],
    [NodeBindings.Sgp4ExactFloat, NodeBindings.Sgp4ExactFloat, NodeBindings.Sgp4ExactFloat]
  >
>;
type _Sgp4OperationErrorDetail = Assert<
  Equal<NodeBindings.Sgp4OperationError["detail"], NodeBindings.Sgp4OperationErrorDetail>
>;

type _NmeaSkipReasonKinds = Assert<
  Equal<
    NodeBindings.NmeaSkipReason["reasonKind"],
    | "unrepresentableSatellite"
    | "unsupportedRecordType"
    | "malformedField"
    | "outOfRangeEpoch"
    | "truncated"
    | "unsupportedUnit"
    | "unknownBlock"
    | "inconsistentRecord"
  >
>;
type _NmeaFieldErrorKinds = Assert<
  Equal<
    NodeBindings.NmeaFieldError["kind"],
    | "missing"
    | "nonFinite"
    | "notPositive"
    | "negative"
    | "outOfRange"
    | "floatParse"
    | "intParse"
    | "invalidCivilDate"
    | "invalidCivilTime"
  >
>;
type _NmeaWarningKinds = Assert<
  Equal<
    NodeBindings.NmeaWarningKind,
    "checksum" | "clamped" | "degraded" | "mismatch" | "overlap" | "missingMetadata"
  >
>;
type _NmeaSkipFieldCause = Assert<
  Equal<
    Extract<NodeBindings.NmeaSkipDiagnostic, { reasonKind: "malformedField" }>["cause"],
    NodeBindings.NmeaFieldError
  >
>;
type _NmeaDiagnosticPositions = Assert<
  Equal<NodeBindings.NmeaSkipDiagnostic["at"], NodeBindings.NmeaRecordRef>
>;
type _NmeaRecordRefOptionsAreExplicit = Assert<
  Equal<
    NodeBindings.NmeaRecordRef,
    {
      line: number | null | undefined;
      recordIndex: number | null | undefined;
      satellite: string | null | undefined;
    }
  >
>;
type _NmeaDiagnosticsGetter = Assert<
  Equal<NodeBindings.NmeaParseResult["diagnostics"], NodeBindings.NmeaDiagnostics>
>;
type _NmeaAccumulatorDiagnostics = Assert<
  Equal<NodeBindings.NmeaAccumulatorOutput["diagnostics"], NodeBindings.NmeaDiagnostics>
>;
type _NmeaCivilDateI64ValuesAreLossless = Assert<
  Equal<
    Extract<NodeBindings.NmeaFieldError, { kind: "invalidCivilDate" }>,
    { kind: "invalidCivilDate"; field: string; year: string; month: string; day: string }
  >
>;
type _NmeaCivilTimeI64ValuesAreLossless = Assert<
  Equal<
    Extract<NodeBindings.NmeaFieldError, { kind: "invalidCivilTime" }>,
    {
      kind: "invalidCivilTime";
      field: string;
      hour: string;
      minute: string;
      second: number;
    }
  >
>;

const astroError: AstroErrorDetail = {
  family: "spk",
  cause: { kind: "unknownBody", body: 10 },
};
const observeCause: WebBindings.ObserveCause = {
  kind: "frameTransform",
  message: "frame transform failed",
  cause: { kind: "invalidInput", field: "latitude_deg", reason: "must be in [-90, 90]" },
};
type _ObservationErrorDetail = Assert<
  Equal<Extract<AstroErrorDetail, { family: "observation" }>["cause"], WebBindings.ObserveCause>
>;
void observeCause;

void astroError;

type _NodeIodErrorKind = Assert<
  Equal<
    NodeBindings.IodErrorKind,
    | "determinant_too_small"
    | "orbit_not_possible"
    | "zero_vector"
    | "collinear_vectors"
    | "not_coplanar"
    | "invalid_time_geometry"
    | "no_positive_root"
    | "root_solve_failed"
    | "non_finite_value"
  >
>;
type _WebIodErrorKind = Assert<Equal<NodeBindings.IodErrorKind, WebBindings.IodErrorKind>>;
type _NodeIodErrorDetail = Assert<
  Equal<NodeBindings.IodErrorDetail, { family: "IodError"; kind: NodeBindings.IodErrorKind }>
>;

type _FleetLookAngleOutcomeIsTyped = Assert<
  Equal<IsAny<ReturnType<WebBindings.Constellation["lookAngleArcOutcomes"]>>, false>
>;
type _FleetGroundTrackOutcomeIsTyped = Assert<
  Equal<IsAny<ReturnType<WebBindings.Constellation["groundTrackOutcomes"]>>, false>
>;
type _FleetPassOutcomeIsTyped = Assert<
  Equal<ReturnType<WebBindings.Constellation["passOutcomes"]>, WebBindings.FleetPassOutcome[]>
>;
const exactFleetPassOutcome: WebBindings.FleetPassOutcome = {
  satelliteIndex: 0,
  value: [
    {
      aosUnixUs: 1_000_000n,
      losUnixUs: 2_000_000n,
      maxElevationDeg: 30,
      culminationUnixUs: 1_500_000n,
    },
  ],
  error: null,
};
void exactFleetPassOutcome;

// PPP correction declarations remain exact alongside the previously added
// SP3 writer contracts in this file.
const pppEpoch: WebBindings.PppCorrectionEpoch = {
  year: 2020,
  month: 6,
  day: 24,
  hour: 12,
  minute: 0,
  second: 0,
  tRxJ2000S: 0,
  observations: [{ satelliteId: "G01", freq1Hz: 1.57542e9, freq2Hz: 1.2276e9 }],
};
const pppResult: WebBindings.PppCorrections = {
  tide: [],
  poleTide: [],
  oceanLoading: [],
  windupM: [],
  satPcoEcef: [],
  satPcvM: [],
  codeBiasM: [],
  ut1Degraded: null,
  warnings: [],
  diagnostics: { skipCount: 0, warningCount: 0, skips: [], warnings: [] },
};
const codeBiasOptions: WebBindings.CodeBiasOptions = {
  usedObservablesPerSat: [{ sat: "G01", obs1: "C1C", obs2: "C2W" }],
};
type _PppDetailedErrorFamily = Assert<
  Equal<WebBindings.PppCorrectionsErrorDetail["family"], "PppCorrectionsError">
>;
type _PppDetailedErrorKinds = Assert<
  Equal<
    WebBindings.PppCorrectionsErrorDetail["kind"],
    | "INVALID_INPUT"
    | "EPOCH"
    | "TIDE"
    | "POLE_TIDE"
    | "OCEAN_LOADING"
    | "WINDUP_FREQUENCY"
    | "SATELLITE_ANTENNA_FREQUENCY"
    | "BIAS"
    | "CODE_BIAS_OBSERVABLE"
  >
>;
type _PppCorrectionsReturn = Assert<
  Equal<ReturnType<typeof WebBindings.pppCorrections>, WebBindings.PppCorrections>
>;
void [pppEpoch, pppResult, codeBiasOptions];

// TCA's serde-backed JS values must retain their public structure instead of
// collapsing to `any` in either generated declaration target.
type _WebTcaCandidatesNotAny = Assert<
  Equal<IsAny<ReturnType<typeof WebBindings.findTcaCandidates>>, false>
>;
type _WebTcaCandidatesReturn = Assert<
  Equal<ReturnType<typeof WebBindings.findTcaCandidates>, WebBindings.TcaCandidate[]>
>;
type _NodeTcaConjunctionsReturn = Assert<
  Equal<ReturnType<typeof NodeBindings.findTcaConjunctions>, NodeBindings.TcaConjunction[]>
>;
type _WebTcaScreenReturn = Assert<
  Equal<ReturnType<typeof WebBindings.screenTcaCandidates>, WebBindings.TcaScreeningHit[]>
>;
type _NodeTcaScreenConjunctionReturn = Assert<
  Equal<
    ReturnType<typeof NodeBindings.screenTcaConjunctions>,
    NodeBindings.TcaScreeningConjunctionHit[]
  >
>;
type _WebTcaCatalog = Assert<
  Equal<
    Parameters<typeof WebBindings.screenTcaCandidates>[1],
    readonly WebBindings.TcaSatelliteInput[]
  >
>;
type _NodeTcaPcOptions = Assert<
  Equal<Parameters<typeof NodeBindings.findTcaConjunctions>[4], NodeBindings.TcaPcOptions>
>;
type _WebTcaFinderOptions = Assert<
  Equal<
    Parameters<typeof WebBindings.findTcaCandidates>[4],
    WebBindings.TcaFinderOptions | null | undefined
  >
>;

// Static RTK uses nested fixed-solve options and returns nine named fields.
// Keep both generated declaration targets aligned with the serde boundary.
type _WebStaticRtkOptions = Assert<
  Equal<
    WebBindings.RtkStaticArcConfig["opts"],
    WebBindings.RtkValidatedFixedOptions | null | undefined
  >
>;
type _NodeStaticRtkOptions = Assert<
  Equal<
    NodeBindings.RtkStaticArcConfig["opts"],
    NodeBindings.RtkValidatedFixedOptions | null | undefined
  >
>;
type ExpectedStaticRtkSolutionKeys =
  | "geometryQuality"
  | "references"
  | "ambiguityIds"
  | "ambiguitySatellites"
  | "floatSolution"
  | "fixedSolution"
  | "droppedSats"
  | "splitCycleSlipArcs"
  | "elevationMaskedSats"
  | "elevationMaskConverged";
type _WebStaticRtkSolutionKeys = Assert<
  Equal<keyof WebBindings.RtkStaticArcSolution, ExpectedStaticRtkSolutionKeys>
>;
type _NodeStaticRtkSolutionKeys = Assert<
  Equal<keyof NodeBindings.RtkStaticArcSolution, ExpectedStaticRtkSolutionKeys>
>;
type _WebStaticRtkReturn = Assert<
  Equal<ReturnType<typeof WebBindings.solveStaticRtkArc>, WebBindings.RtkStaticArcSolution>
>;
type _NodeStaticRtkReturn = Assert<
  Equal<ReturnType<typeof NodeBindings.solveStaticRtkArc>, NodeBindings.RtkStaticArcSolution>
>;
type _WebStaticRtkFloatSolution = Assert<
  Equal<WebBindings.RtkStaticArcSolution["floatSolution"], WebBindings.RtkFloatArcSolution>
>;
type _NodeStaticRtkSplitArcs = Assert<
  Equal<
    NodeBindings.RtkStaticArcSolution["splitCycleSlipArcs"],
    NodeBindings.RtkCycleSlipSplitArc[]
  >
>;

const staticRtkConfig: WebBindings.RtkStaticArcConfig = {
  arc: {
    baseM: [3512900, 780500, 5248700],
    model: { codeSigmaM: 1, phaseSigmaM: 0.01 },
    baselinePriorSigmaM: 100,
    ambiguityPriorSigmaM: 1000,
  },
  opts: {
    float: { positionTolM: 1e-4, ambiguityTolM: 1e-4, maxIterations: 8 },
    fixed: { ratioThreshold: 3, partialAmbiguityResolution: true },
    residual: { thresholdSigma: 4, maxExclusions: 1 },
  },
};
void staticRtkConfig;

type _GpQueryValue = Assert<
  Equal<Extract<WebBindings.CelestrakGpQuery, { kind: "catalogNumber" }>["value"], number>
>;
type _GpRaw = Assert<Equal<WebBindings.CelestrakGpRecord["raw"], Uint8Array>>;
type _GpSpans = Assert<Equal<WebBindings.OmmArray["spans"][number]["byteStart"], number>>;
type _GpFitHeader = Assert<
  Equal<NonNullable<WebBindings.TleFitConfig["ommHeader"]>["originator"], string>
>;
type _GpCatalogError = Assert<
  Equal<
    Extract<WebBindings.DataCatalogErrorDetail, { kind: "invalidCelestrakGpSelector" }>["value"],
    string
  >
>;

type _GpPayload = Assert<
  Equal<WebBindings.CelestrakGpRecord["payload"], WebBindings.CelestrakTleRecord | WebBindings.Omm>
>;
type _GpReason = Assert<
  Equal<WebBindings.CelestrakGpRejectedRecord["reason"], WebBindings.CelestrakGpRejectionReason>
>;
type _GpTleConversion = Assert<
  Equal<Parameters<typeof WebBindings.Omm.fromTle>[0], WebBindings.TleElements>
>;

// @ts-expect-error Both CCSDS header values must be strings.
WebBindings.fitTle([], { ommHeader: { creationDate: "2026-06-17T05:00:00", originator: 42 } });

type _PppRaimFdeStatusUntested = Assert<
  Equal<Extract<NodeBindings.PppRaimFdeStatus, "untested">, "untested">
>;
type _PppVarianceEstimated = Assert<
  Equal<NodeBindings.PppFloatSolution["posteriorVarianceFactorEstimated"], boolean>
>;
type _RtkHoldReleaseReasons = Assert<
  Equal<
    NodeBindings.RtkArcEpochSolution["releasedHolds"][number]["reason"],
    "unheldReference" | "incompatibleWavelengths"
  >
>;
type _JointGateProbability = Assert<
  Equal<NodeBindings.UkfUpdateOptions["jointInnovationGateProbability"], number | null | undefined>
>;

type ExpectedCombinedMetadata = {
  integerMethod: "wideLaneNarrowLaneLambda";
  wideLaneFixed: boolean;
  wideLaneAmbiguitiesCycles: Record<string, number>;
  droppedCycleSlipSats: string[];
  splitCycleSlipArcs: NodeBindings.RtkCycleSlipSplitArc[];
};
type _CombinedMetadata = Assert<
  Equal<NodeBindings.RtkWideLaneCombinedResult["metadata"], ExpectedCombinedMetadata>
>;
type _CombinedUpdateDynamics = Assert<
  Equal<
    NonNullable<NodeBindings.RtkWideLaneCombinedConfig["updateOpts"]>["dynamicsModel"],
    "constantPosition" | "velocityPropagated" | null | undefined
  >
>;
type _CombinedUpdateFloatSystems = Assert<
  Equal<
    NonNullable<NodeBindings.RtkWideLaneCombinedConfig["updateOpts"]>["floatOnlySystems"],
    string[] | null | undefined
  >
>;
type _FdeHasGdop = Assert<Equal<NodeBindings.FdeRequest["maxGdop"], number | null | undefined>>;
type _BatchEpochHasNoGdop = Assert<
  Equal<"maxGdop" extends keyof NodeBindings.SppInputRequest ? true : false, false>
>;

type _WebCombinedMetadata = Assert<
  Equal<WebBindings.RtkWideLaneCombinedResult["metadata"], ExpectedCombinedMetadata>
>;
type _WebCombinedDynamics = Assert<
  Equal<
    NonNullable<WebBindings.RtkWideLaneCombinedConfig["updateOpts"]>["dynamicsModel"],
    "constantPosition" | "velocityPropagated" | null | undefined
  >
>;
type _WebCombinedFloatSystems = Assert<
  Equal<
    NonNullable<WebBindings.RtkWideLaneCombinedConfig["updateOpts"]>["floatOnlySystems"],
    string[] | null | undefined
  >
>;

type _WideLaneDoesNotInheritUpdateOpts = Assert<
  Equal<"updateOpts" extends keyof NodeBindings.RtkWideLaneArcConfig ? true : false, false>
>;
type _IonoFreeDoesNotInheritUpdateOpts = Assert<
  Equal<"updateOpts" extends keyof NodeBindings.RtkIonosphereFreeArcConfig ? true : false, false>
>;
type _FdeHasCoarseSearch = Assert<
  Equal<NodeBindings.FdeRequest["coarseSearchSeeds"], number | null | undefined>
>;

type ExpectedRtkUpdateOptions<Antenna> = {
  holdSigmaM?: number | null;
  positionTolM?: number | null;
  ambiguityTolM?: number | null;
  maxIterations?: number | null;
  processNoiseBaselineSigmaM?: number | null;
  dynamicsModel?: "constantPosition" | "velocityPropagated" | null;
  floatOnlySystems?: string[] | null;
  reportResiduals?: boolean | null;
  receiverAntennaCorrections?: Antenna | null;
  arArmingSigmaM?: number | null;
  ratioThreshold?: number | null;
};
type _NodeCombinedUpdateOptions = Assert<
  Equal<
    NonNullable<NodeBindings.RtkWideLaneCombinedConfig["updateOpts"]>,
    ExpectedRtkUpdateOptions<NodeBindings.RtkReceiverAntennaCorrections>
  >
>;
type _WebCombinedUpdateOptions = Assert<
  Equal<
    NonNullable<WebBindings.RtkWideLaneCombinedConfig["updateOpts"]>,
    ExpectedRtkUpdateOptions<WebBindings.RtkReceiverAntennaCorrections>
  >
>;

type _CombinedIntegerRatio = Assert<
  Equal<NodeBindings.RtkWideLaneCombinedResult["integerRatio"], number | undefined>
>;

function astrodynamicsContracts(
  position: Float64Array,
  state: NodeBindings.CartesianState,
  context: NodeBindings.PropagationContext,
  sp3: NodeBindings.Sp3,
  trajectory: NodeBindings.OrbitTrajectory,
  webProduct: WebBindings.Sp3,
  webTrajectory: WebBindings.OrbitTrajectory,
) {
  const coeff = NodeBindings.Ecom2D2b1Coefficients.fromArray(new Float64Array(7));
  const ecom = NodeBindings.Ecom2SolarRadiationPressure.d2b1(coeff);
  const acceleration: Float64Array = ecom.acceleration(state, context);
  const parameters: NodeBindings.ForceParameter[] = ecom.parameters();
  const partials: NodeBindings.AccelerationPartials = ecom.accelerationPartials(
    new Float64Array(7),
    state,
    context,
  );
  const force = ecom.asForceModel();
  const equations = new NodeBindings.VariationalEquations(
    force,
    new Float64Array(7),
    new Float64Array([0]),
  );
  const propagation: NodeBindings.VariationalState[] = NodeBindings.propagateVariational(
    state,
    [new NodeBindings.VariationalEpoch(0, 0)],
    equations,
    "dp54",
    { maxSteps: 1000 },
    context,
  );
  const request: NodeBindings.PropagateStateRequest = {
    epochS: 0,
    positionKm: position,
    velocityKmS: position,
    timesS: [0],
    forceModel: "two_body",
    additionalForces: [force],
    context,
  };
  const ephemeris: NodeBindings.Ephemeris = NodeBindings.propagateState(request);
  const options = new NodeBindings.OrbitScoreOptions(new Float64Array([0, 600]));
  const score: NodeBindings.OrbitScoreReport = NodeBindings.scoreOrbit(
    trajectory,
    sp3,
    ["G02"],
    options,
  );
  const webOptions = new WebBindings.OrbitScoreOptions(new Float64Array([0, 600]));
  const webScore: WebBindings.OrbitScoreReport = WebBindings.scoreOrbit(
    webTrajectory,
    webProduct,
    ["G02"],
    webOptions,
  );
  const gravity = NodeBindings.IcgemGravityField.fromBytes(new Uint8Array());
  const term: NodeBindings.IcgemTimeVariableTerm | undefined = gravity.timeVariableTerms()[0];
  const ephemerisConstants: Map<string, number> = NodeBindings.DeEphemeris.fromBytes(
    new Uint8Array(),
  ).constants();
  const fitOptions = new NodeBindings.OrbitParameterFitOptions({ additionalForces: [force] });
  const fitForce: NodeBindings.ForceModel = fitOptions.forceModel;
  const model = new NodeBindings.StatePropagator(state, { integratorOptions: { maxSteps: 1000 } });
  const dense: NodeBindings.DenseOutput | undefined = model.propagateToWithContext(60, context, {
    additionalForces: [fitForce],
    denseOutput: true,
  }).dense;
  NodeBindings.propagateState({
    ...request,
    drag: { bcFactorM2Kg: 0.02, spaceWeather: { ap: 12 } },
  });
  // @ts-expect-error Sampled propagation returns no dense output.
  NodeBindings.propagateState({ ...request, denseOutput: true });
  NodeBindings.propagateState({
    ...request,
    // @ts-expect-error Unknown names in drag are refused.
    drag: { bcFactorM2Kg: 0.02, extraDragKey: true },
  });
  const weather = NodeBindings.parseSpaceWeather(new Uint8Array());
  // @ts-expect-error Table-driven sampled propagation rejects unknown keys.
  NodeBindings.propagateStateWithSpaceWeather({ ...request, denseOutput: true }, weather, context);
  // @ts-expect-error Fit integration options do not include dense output.
  new NodeBindings.OrbitParameterFitOptions({ integratorOptions: { denseOutput: true } });
  const releasedFitOptions: NodeBindings.OrbitFitOptions = {
    integratorOptions: { initialStepS: 60 },
  };
  // @ts-expect-error Unknown names in the integration options are refused.
  releasedFitOptions.integratorOptions = { initialStepS: 60, extraNumericOption: 1 };
  // @ts-expect-error An orbit fit returns no dense output.
  releasedFitOptions.integratorOptions = { initialStepS: 60, denseOutput: 1 };
  void releasedFitOptions;
  // @ts-expect-error The force list takes shared force handles.
  NodeBindings.propagateState({ ...request, additionalForces: [ecom] });
  void dense;
  const epoch = NodeBindings.ClockInstant.fromNanos(NodeBindings.TimeScale.Tt, 10n);
  const samples = [new NodeBindings.InertialPositionSample(epoch, position)];
  const fit: NodeBindings.OrbitParameterFit = NodeBindings.fitInertialOrbitParameters(
    samples,
    "G02",
    undefined,
    fitOptions,
  );
  // @ts-expect-error The geometry requires a known Earth shadow model.
  NodeBindings.shadowFractionWithModelAndMoon(position, position, position, "sphere");
  // @ts-expect-error A DE file is binary.
  NodeBindings.DeEphemeris.fromBytes("DE440");
  return {
    acceleration,
    parameters,
    partials,
    propagation,
    ephemeris,
    score,
    webScore,
    term,
    ephemerisConstants,
    fit,
  };
}
void astrodynamicsContracts;

export function orbitAttitudeDeclarations(
  nav: NodeBindings.BroadcastEphemeris,
  precise: NodeBindings.Sp3,
  source: NodeBindings.OrbitSource | NodeBindings.OrbitTrajectory,
  orientation: NodeBindings.Iers2010EarthOrientationProvider,
  ecksteinHechler: NodeBindings.EcksteinHechlerPropagator,
  brouwerLyddane: NodeBindings.BrouwerLyddanePropagator,
  ephemeris: NodeBindings.DeEphemeris,
  propagator: NodeBindings.StatePropagator,
  context: NodeBindings.PropagationContext,
  law: NodeBindings.GnssAttitudeLaw,
) {
  using sp3 = NodeBindings.OrbitAttitudeTrajectory.fromSp3(precise, "G03", orientation);
  using broadcast = NodeBindings.OrbitAttitudeTrajectory.fromBroadcast(nav, "G03");
  using fromSource = NodeBindings.OrbitAttitudeTrajectory.fromOrbitSource(source, "G03");
  using eh = NodeBindings.OrbitAttitudeTrajectory.fromEcksteinHechler(ecksteinHechler);
  using bl = NodeBindings.OrbitAttitudeTrajectory.fromBrouwerLyddane(brouwerLyddane);
  using withStep = sp3.withVelocityHalfStepS(0.5);
  using withDe = withStep.withDeEphemeris(ephemeris);
  using result: NodeBindings.PropagationResult = propagator.propagateTo(300);
  using withContext: NodeBindings.PropagationResult = propagator.propagateToWithContext(
    300,
    context,
  );
  using finalState: NodeBindings.CartesianState = result.finalState;
  using dense: NodeBindings.DenseOutput | undefined = withContext.dense;
  if (dense) {
    const coverage: Float64Array | undefined = dense.coverageTdbSeconds();
    using trajectory = NodeBindings.OrbitAttitudeTrajectory.fromDenseOutput(dense);
    using sample: NodeBindings.AttitudeSample | undefined = trajectory.sample(123);
    using attitude: NodeBindings.GnssAttitude = NodeBindings.gnssAttitude(law, trajectory, 123);
  }
  // @ts-expect-error A numeric epoch is required.
  NodeBindings.gnssAttitude(law, withDe, "123");
  // @ts-expect-error Only an IERS 2010 provider is accepted here.
  NodeBindings.OrbitAttitudeTrajectory.fromSp3(precise, "G03", context);
  // @ts-expect-error A parsed SP3 product requires fromSp3.
  NodeBindings.OrbitAttitudeTrajectory.fromOrbitSource(precise, "G03");
  // @ts-expect-error An interpolant is required.
  NodeBindings.OrbitAttitudeTrajectory.fromDenseOutput(result);
}

export function referenceModelContracts(
  nav: NodeBindings.BroadcastEphemeris,
  precise: NodeBindings.Sp3,
  orientation: NodeBindings.Iers2010EarthOrientationProvider,
  earthOrientation: NodeBindings.EarthOrientation,
  eopSample: NodeBindings.Iers2010EopSample,
  instant: NodeBindings.Instant,
  trajectory: NodeBindings.OrbitAttitudeTrajectory,
  initial: NodeBindings.CartesianState,
  mean: NodeBindings.KeplerianElements,
  gravity: NodeBindings.ZonalHarmonics,
  meanOptions: NodeBindings.MeanConversionOptions,
  harmonicGravity: NodeBindings.SphericalHarmonicGravity,
  scoreOptions: NodeBindings.OrbitScoreOptions,
  reducedOrbit: NodeBindings.ReducedOrbit,
  reducedSample: NodeBindings.GcrsPositionSample,
  inertialSample: NodeBindings.InertialPositionSample,
  araimGeometry: NodeBindings.AraimGeometry,
  araimIsm: NodeBindings.AraimIsm,
  araimAllocation: NodeBindings.AraimAllocation,
) {
  const vec3 = new Float64Array([1, 2, 3]);
  const modVec: Float64Array = NodeBindings.gcrsToMeanOfDateVector(vec3, instant);
  const gcrsVec: Float64Array = NodeBindings.meanOfDateToGcrsVector(vec3, instant);
  // @ts-expect-error the station height has no default
  const topoSkyfield: Float64Array = NodeBindings.itrsToTopocentricSkyfield(vec3, 40, -105);
  const topoSkyfieldAlt: Float64Array = NodeBindings.itrsToTopocentricSkyfield(vec3, 40, -105, 1.5);
  const gcrfPos: Float64Array = earthOrientation.itrfToGcrfPositionM(vec3);

  using epoch = new NodeBindings.RtklibEpoch(100n, 0.25);
  using epochZero = new NodeBindings.RtklibEpoch(100n, 0);
  // @ts-expect-error The fractional second is required.
  new NodeBindings.RtklibEpoch(100n);
  // @ts-expect-error The fractional second must be numeric.
  new NodeBindings.RtklibEpoch(100n, null);
  using epochCivil = NodeBindings.RtklibEpoch.fromCivil(2025, 1, 1, 12, 0, 0.5);
  const epochParts: [bigint, number] = epoch.parts();
  using epochPlus = epoch.checkedAddSeconds(1.5);
  const epochDiff: number = epochPlus.secondsSince(epochZero);
  const epochEq: boolean = epoch.equals(epochCivil);

  using iau = new NodeBindings.Iau2006Rotation(
    new Float64Array([2451545, 0.5]),
    new Float64Array([2451545, 0.5]),
    new Float64Array([0, 0]),
  );
  using iauUtc = NodeBindings.Iau2006Rotation.fromUtc(
    new Float64Array([2451545, 0.5]),
    eopSample,
    eopSample,
  );
  const m1: Float64Array = iau.gcrsToCirsMatrix();
  const m2: Float64Array = iau.cirsToItrsMatrix();
  const vItrs: Float64Array = iau.toItrs(vec3);
  const vGcrs: Float64Array = iauUtc.toGcrs(vec3);

  using sp3Rtk = precise.positionRtklib("G01", epoch);
  const sp3Tx: NodeBindings.RtklibTransmitState = precise.transmitStateRtklib("G01", epoch, 2e7);
  const sp3TxEpoch: NodeBindings.RtklibEpoch = sp3Tx.transmitEpoch;
  const sp3TxState: NodeBindings.Sp3State = sp3Tx.state;

  using rtkOptsDefault = NodeBindings.RtklibSppOptions.default();
  using rtkOptsEmpty = new NodeBindings.RtklibSppOptions();
  using rtkOptsCustom = new NodeBindings.RtklibSppOptions(
    0.1,
    NodeBindings.RtklibFaultExclusion.OnFailure,
  );
  const rtkMask: number = rtkOptsDefault.elevationMaskRad;
  const rtkExcl: NodeBindings.RtklibFaultExclusion = rtkOptsCustom.faultExclusion;
  const rtkReq: NodeBindings.RtklibSppRequest = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2e7 }],
    initialPositionM: [0, 0, 0],
    corrections: { ionosphere: true, troposphere: true },
    pseudorangeCode: "singleFrequency",
  };
  using rtkSol: NodeBindings.RtklibSppSolution = NodeBindings.solveRtklib(
    nav,
    rtkReq,
    epoch,
    rtkOptsEmpty,
  );
  const rtkPos: Float64Array = rtkSol.positionM;
  const rtkClk: number = rtkSol.gpsClockS;
  const rtkIsc: Float64Array = rtkSol.interSystemClockS;
  const rtkIter: number = rtkSol.iterations;
  const rtkChi2: number = rtkSol.chiSquare;
  const rtkSats: string[] = rtkSol.usedSatellites;
  const rtkRes: Float64Array = rtkSol.residualsM;
  const rtkVar: Float64Array = rtkSol.variancesM2;
  const rtkExcluded: string | undefined = rtkSol.excluded;
  using rtkDop: NodeBindings.Dop = rtkSol.dop;
  const rtkErrObject: NodeBindings.RtklibSppError = {
    message: "GDOP exceeds the limit",
    name: "RtklibSppError",
    kind: "gdop",
    detail: { kind: "gdop" },
  };
  const rtkErrName: "RtklibSppError" = rtkErrObject.name;
  const rtkErrKind: NodeBindings.RtklibSppErrorDetail["kind"] = rtkErrObject.kind;
  const rtkErr: NodeBindings.RtklibSppErrorDetail = rtkErrObject.detail;
  // @ts-expect-error The error detail is required.
  const incompleteRtkError: NodeBindings.RtklibSppError = {
    message: "GDOP exceeds the limit",
    name: "RtklibSppError",
    kind: "gdop",
  };
  void incompleteRtkError;

  using dopRtk: NodeBindings.Dop = NodeBindings.dopRtklib(new Float64Array([0, 0.5]), 0.1);
  const azElRtk: Float64Array = NodeBindings.azimuthElevationRtklib(vec3, vec3);
  const checkedAzElRtk: Float64Array = NodeBindings.tryAzimuthElevationRtklib(vec3, vec3);
  const otlRtk: Float64Array = NodeBindings.oceanTideLoadingRtklib(
    vec3,
    2025,
    1,
    1,
    0,
    new Float64Array(33),
    new Float64Array(33),
  );

  const algDefault: NodeBindings.AraimAlgorithm = NodeBindings.araimAlgorithmDefault();
  const araimRes: NodeBindings.AraimResult = NodeBindings.araimWithAlgorithm(
    araimGeometry,
    araimIsm,
    araimAllocation,
    NodeBindings.AraimAlgorithm.MaastAutomatic,
  );
  const araimDet: NodeBindings.AraimDetailedResult = NodeBindings.araimDetailed(
    araimGeometry,
    araimIsm,
    null,
    algDefault,
  );
  const modeStatuses: NodeBindings.FaultModeStatus[] = araimDet.modeStatuses;

  const c1: number = NodeBindings.chi2InvAccurate(0.95, 3);
  const c2: number = NodeBindings.chi2IsfAccurate(0.05, 3);
  const c3: number = NodeBindings.chi2InvCephes(0.95, 3);
  const c4: number = NodeBindings.chi2IsfCephes(0.05, 3);

  const timingDefault: NodeBindings.TurnTiming = NodeBindings.turnTimingDefault();
  using iovLaw: NodeBindings.GnssAttitudeLaw =
    NodeBindings.GnssAttitudeLaw.galileoIovYawRate(0.002);
  using attEval: NodeBindings.GnssAttitudeEvaluation = NodeBindings.gnssAttitudeWithTurnTiming(
    iovLaw,
    trajectory,
    0,
    timingDefault,
  );
  const attEq: boolean = attEval.equals(attEval);
  const attMode: NodeBindings.AttitudeMode = attEval.mode;
  const attYaw: number = attEval.yawRad;
  const attNom: number | undefined = attEval.nominalYawRad;
  const attBeta: number = attEval.betaRad;
  const attMu: number | undefined = attEval.orbitAngleRad;
  const attDyb: NodeBindings.DybAxes | undefined = attEval.dyb;
  using provider = new NodeBindings.OrekitGnssAttitudeProvider(iovLaw);
  using provEval: NodeBindings.GnssAttitudeEvaluation = provider.attitude(trajectory, 0);

  const l1: number = NodeBindings.orekitEarthLightingRatioM(
    vec3,
    vec3,
    NodeBindings.EarthShadowModel.Spherical,
  );
  const l2: number = NodeBindings.orekitMoonLightingRatioM(vec3, vec3, vec3);
  const l3: number = NodeBindings.orekitEarthMoonLightingRatioM(
    vec3,
    vec3,
    vec3,
    NodeBindings.EarthShadowModel.Wgs84Oblate,
  );
  const l4: number = NodeBindings.orekitEarthMoonShadowFractionM(
    vec3,
    vec3,
    vec3,
    NodeBindings.EarthShadowModel.Wgs84Oblate,
  );
  using srp = NodeBindings.SolarRadiationPressure.withPressureAndSpacecraft(
    1.2,
    20,
    1500,
    4.56e-6,
    1.495978707e11,
  );
  const srpAcc: Float64Array = srp.accelerationWithOrekitEclipseM(vec3, vec3, vec3);

  using blProp1 = NodeBindings.BrouwerLyddanePropagator.newWithOrekitTerms(
    initial,
    gravity,
    0,
    meanOptions,
  );
  using blProp2 = NodeBindings.BrouwerLyddanePropagator.fromMeanElementsWithOrekitTerms(
    0,
    mean,
    gravity,
    0,
  );
  using blMean: NodeBindings.MeanElements = NodeBindings.brouwerLyddaneMeanElementsWithOrekitTerms(
    initial,
    gravity,
    meanOptions,
  );
  using blOsc: NodeBindings.KeplerianElements =
    NodeBindings.brouwerLyddaneOsculatingElementsWithOrekitTerms(mean, gravity);

  const pert: NodeBindings.BodyFixedPerturbationSi = harmonicGravity.bodyFixedPerturbationAtSi(
    vec3,
    0,
  );
  const pertPot: number = pert.potentialM2S2;
  const pertAcc: Float64Array = pert.accelerationMS2;

  const tnw: Float64Array = NodeBindings.tnwComponents(vec3, vec3, vec3);
  const orbitTrajectory = new NodeBindings.OrbitTrajectory(
    "IGb20",
    NodeBindings.ClockInstant.fromNanos(NodeBindings.TimeScale.Gpst, 0n),
    [],
  );
  using orientationScore = NodeBindings.scoreOrbitWithEarthOrientation(
    orbitTrajectory,
    precise,
    ["G01"],
    scoreOptions,
    orientation,
  );
  // @ts-expect-error Earth orientation scoring requires a provider.
  NodeBindings.scoreOrbitWithEarthOrientation(orbitTrajectory, precise, ["G01"], scoreOptions);
  using hermiteScore: NodeBindings.OrbitScoreReport = NodeBindings.scoreOrbitWithHermiteReference(
    orbitTrajectory,
    precise,
    ["G01"],
    scoreOptions,
    orientation,
  );
  using hermiteScoreNoEop: NodeBindings.OrbitScoreReport =
    NodeBindings.scoreOrbitWithHermiteReference(
      orbitTrajectory,
      precise,
      ["G01"],
      scoreOptions,
      null,
    );
  const scoreEopErr: NodeBindings.OrbitScoreErrorDetail = {
    kind: "earthOrientation",
    error: { kind: "invalidInput", field: "tt", reason: "non-finite" },
  };

  using qrOpts = new NodeBindings.NormalizedQrOptions({ maxEvaluations: 25 });
  using qrOptsDef = NodeBindings.NormalizedQrOptions.default();
  const qrEq: boolean = qrOpts.equals(qrOptsDef);
  const qrPositionScale: number = qrOpts.positionScaleM;
  const qrPositionTolerance: number | undefined = qrOpts.positionToleranceM;
  const qrThreshold: number = qrOpts.qrThreshold;
  const qrCovarianceThreshold: number = qrOpts.covarianceThreshold;
  const qrMaxEvaluations: number = qrOpts.maxEvaluations;
  const qrParameterScales: Record<string, number> = qrOpts.forceParameterScales;
  using estCol = NodeBindings.OrbitParameterEstimator.columnScaled();
  using estQr = NodeBindings.OrbitParameterEstimator.normalizedQr(qrOpts);
  using estDef = NodeBindings.OrbitParameterEstimator.default();
  const estEq: boolean = estCol.equals(estDef);
  const estKind: "columnScaled" | "normalizedQr" = estQr.kind;
  using estimatorQrOptions: NodeBindings.NormalizedQrOptions | undefined =
    estQr.normalizedQrOptions;
  using fitOpts = new NodeBindings.OrbitParameterFitOptions({
    integratorOptions: { method: NodeBindings.IntegrationMethod.DormandPrince853 },
    estimator: estQr,
  });
  fitOpts.setEstimator(estCol);
  const fitEst: NodeBindings.OrbitParameterEstimator = fitOpts.estimator;
  const fitMethod: NodeBindings.IntegrationMethod | null = fitOpts.integratorOptions.method;

  using formalInertial: NodeBindings.FormalOrbitParameterFit =
    NodeBindings.fitInertialOrbitParametersWithFormalCovariance(
      [inertialSample],
      "G01",
      initial,
      fitOpts,
    );
  const formalInertialVal: NodeBindings.Ut1Validated<NodeBindings.FormalOrbitParameterFit> =
    NodeBindings.fitInertialOrbitParametersWithFormalCovarianceAndValidity(
      [inertialSample],
      "G01",
      null,
      fitOpts,
      "strict",
    );
  using formalSp3: NodeBindings.FormalOrbitParameterFit =
    NodeBindings.fitSp3EcefOrbitParametersWithFormalCovariance(
      precise,
      "G01",
      orientation,
      null,
      fitOpts,
    );
  const formalSp3Val: NodeBindings.Ut1Validated<NodeBindings.FormalOrbitParameterFit> =
    NodeBindings.fitSp3EcefOrbitParametersWithFormalCovarianceAndValidity(
      precise,
      "G01",
      orientation,
      initial,
      fitOpts,
      "permissive",
    );
  const formalEq: boolean = formalInertial.equals(formalSp3);
  const formalEvaluations: number | undefined = formalInertial.evaluations;
  const formalSigma: number | undefined = formalInertial.sigma("x_m");
  const formalCorr: number | undefined = formalInertial.correlation("x_m", "y_m");
  using formalCov: NodeBindings.FormalOrbitParameterCovariance | undefined =
    formalInertial.formalCovariance;
  if (formalCov !== undefined) {
    const matrix: Float64Array = formalCov.matrix;
    const correlation: Float64Array = formalCov.correlation;
    const varianceFactor: number | undefined = formalCov.varianceFactor;
    const degreesOfFreedom: number = formalCov.degreesOfFreedom;
    void [matrix, correlation, varianceFactor, degreesOfFreedom];
  }

  const roElementsInput: NodeBindings.ReducedOrbitElementsInput = {
    model: "eccentric_secular",
    epoch: { year: 2026, month: 4, day: 30, hour: 10, minute: 0, second: 0 },
    aM: 26560000,
    e: 0.01,
    iRad: 0.96,
    raanRad: 0.1,
    raanRateRadS: 0,
    raanRateJ2RadS: 0,
    argLatRad: 0.3,
    meanMotionRadS: 1.45e-4,
    h: 0.006,
    k: 0.008,
    argPerigeeRad: 0.2,
  };
  const { e, raanRateJ2RadS, h, k, argPerigeeRad, ...baseElements } = roElementsInput;
  // @ts-expect-error Eccentricity is required.
  new NodeBindings.ReducedOrbitElements({ ...baseElements, raanRateJ2RadS, h, k, argPerigeeRad });
  // @ts-expect-error The J2 nodal regression rate is required.
  new NodeBindings.ReducedOrbitElements({ ...baseElements, e, h, k, argPerigeeRad });
  // @ts-expect-error The eccentricity vector component h is required.
  new NodeBindings.ReducedOrbitElements({ ...baseElements, e, raanRateJ2RadS, k, argPerigeeRad });
  // @ts-expect-error The eccentricity vector component k is required.
  new NodeBindings.ReducedOrbitElements({ ...baseElements, e, raanRateJ2RadS, h, argPerigeeRad });
  // @ts-expect-error The argument of perigee is required.
  new NodeBindings.ReducedOrbitElements({ ...baseElements, e, raanRateJ2RadS, h, k });
  using roEl = new NodeBindings.ReducedOrbitElements(roElementsInput);
  using roElFromOrbit: NodeBindings.ReducedOrbitElements = reducedOrbit.orbitElements;
  const roElEq: boolean = roEl.equals(roElFromOrbit);
  const roModel: "circular_secular" | "eccentric_secular" = roEl.model;
  const roEpoch: NodeBindings.ReducedOrbitCalendarEpoch = roEl.epoch;
  const roAxis: number = roEl.aM;
  const roEccentricity: number = roEl.e;
  const roInclination: number = roEl.iRad;
  const roRaan: number = roEl.raanRad;
  const roRaanRate: number = roEl.raanRateRadS;
  const roRaanRateJ2: number = roEl.raanRateJ2RadS;
  const roArgLat: number = roEl.argLatRad;
  const roMeanMotion: number = roEl.meanMotionRadS;
  const roH: number = roEl.h;
  const roK: number = roEl.k;
  const roArgPerigee: number = roEl.argPerigeeRad;
  const roErrorDetail: NodeBindings.ReducedOrbitErrorDetail = {
    kind: "singular",
    source: { kind: "invalidInput", field: "max_nfev", reason: "not positive" },
  };
  using trfOrbit: NodeBindings.ReducedOrbit = NodeBindings.fitGcrsTrustRegion(
    [reducedSample],
    roEl,
    NodeBindings.TimeScale.Gpst,
    new Float64Array(8),
    { xtol: 1e-10, ftol: 1e-10, gtol: 1e-10, maxNfev: 100 },
  );
  const roState: NodeBindings.ReducedOrbitState = NodeBindings.positionVelocityGcrsAtOffset(
    roEl,
    300,
    NodeBindings.TimeScale.Tt,
  );

  // WebBindings signature agreement on key functions
  type _WebSolveRtklib = Assert<
    Equal<ReturnType<typeof WebBindings.solveRtklib>, WebBindings.RtklibSppSolution>
  >;
  type _WebAraimDetailed = Assert<
    Equal<ReturnType<typeof WebBindings.araimDetailed>, WebBindings.AraimDetailedResult>
  >;
  type _WebAraimAutomatic = Assert<
    Equal<
      typeof WebBindings.AraimAlgorithm.MaastAutomatic,
      WebBindings.AraimAlgorithm.MaastAutomatic
    >
  >;
  type _WebCheckedAzEl = Assert<
    Equal<ReturnType<typeof WebBindings.tryAzimuthElevationRtklib>, Float64Array>
  >;
  type _WebFormalEvaluations = Assert<
    Equal<WebBindings.FormalOrbitParameterFit["evaluations"], number | undefined>
  >;
  type _WebFormalFit = Assert<
    Equal<
      ReturnType<typeof WebBindings.fitInertialOrbitParametersWithFormalCovariance>,
      WebBindings.FormalOrbitParameterFit
    >
  >;
  type _WebOrientationScore = Assert<
    Equal<
      ReturnType<typeof WebBindings.scoreOrbitWithEarthOrientation>,
      WebBindings.OrbitScoreReport
    >
  >;
  type _WebHermiteScore = Assert<
    Equal<
      ReturnType<typeof WebBindings.scoreOrbitWithHermiteReference>,
      WebBindings.OrbitScoreReport
    >
  >;
  type _WebFitTrf = Assert<
    Equal<ReturnType<typeof WebBindings.fitGcrsTrustRegion>, WebBindings.ReducedOrbit>
  >;

  // @ts-expect-error RtklibSppRequest does not accept unsupported policy fields.
  const badRtkReq: NodeBindings.RtklibSppRequest = { observations: [], maxPdop: 10 };
  void badRtkReq;

  return {
    modVec,
    gcrsVec,
    topoSkyfield,
    topoSkyfieldAlt,
    gcrfPos,
    epochParts,
    epochDiff,
    epochEq,
    m1,
    m2,
    vItrs,
    vGcrs,
    sp3Rtk,
    sp3TxEpoch,
    sp3TxState,
    rtkMask,
    rtkExcl,
    rtkPos,
    rtkClk,
    rtkIsc,
    rtkIter,
    rtkChi2,
    rtkSats,
    rtkRes,
    rtkVar,
    rtkExcluded,
    rtkDop,
    rtkErrName,
    rtkErrKind,
    rtkErr,
    dopRtk,
    azElRtk,
    checkedAzElRtk,
    otlRtk,
    araimRes,
    modeStatuses,
    c1,
    c2,
    c3,
    c4,
    attEq,
    attMode,
    attYaw,
    attNom,
    attBeta,
    attMu,
    attDyb,
    provEval,
    l1,
    l2,
    l3,
    l4,
    srpAcc,
    blProp1,
    blProp2,
    blMean,
    blOsc,
    pertPot,
    pertAcc,
    tnw,
    orientationScore,
    hermiteScore,
    hermiteScoreNoEop,
    scoreEopErr,
    qrPositionScale,
    qrPositionTolerance,
    qrThreshold,
    qrCovarianceThreshold,
    qrMaxEvaluations,
    qrParameterScales,
    estimatorQrOptions,
    qrEq,
    estEq,
    estKind,
    fitEst,
    fitMethod,
    formalInertialVal,
    formalSp3Val,
    formalEq,
    formalEvaluations,
    formalSigma,
    formalCorr,
    formalCov,
    roModel,
    roEpoch,
    roAxis,
    roEccentricity,
    roInclination,
    roRaan,
    roRaanRate,
    roRaanRateJ2,
    roArgLat,
    roMeanMotion,
    roH,
    roK,
    roArgPerigee,
    roErrorDetail,
    roElEq,
    trfOrbit,
    roState,
  };
}
void referenceModelContracts;

function checkRelpos(epoch: WebBindings.RelposEpoch, model: NodeBindings.GalileoIonosphereModel) {
  const options: NodeBindings.RelposOptions = {
    ...NodeBindings.RtklibRelpos.defaultOptions(),
    dynamics: false,
    glonassAmbiguityMode: "off",
  };
  using filter = new NodeBindings.RtklibRelpos(options);
  const accepted: boolean = filter.update(epoch);
  const status: NodeBindings.RelposStatus = filter.status;
  const count: bigint = filter.relativeEpochs;
  const rinex: WebBindings.RinexSppOptions = { galileoIonosphere: model };
  return { accepted, status, count, rinex };
}
void checkRelpos;

function checkRinexInputs(nav: NodeBindings.BroadcastEphemeris, obs: NodeBindings.RinexObs) {
  const legacy: WebBindings.RinexSppEpochInputs = {
    epochIndex: 0,
    epoch: { year: 2020, month: 6, day: 25, hour: 0, minute: 0, second: 0 },
    observations: [],
    tRxJ2000S: 646315200,
    tRxSecondOfDayS: 0,
    dayOfYear: 177,
    initialGuess: [0, 0, 0, 0],
    corrections: { ionosphere: true, troposphere: true },
    glonassChannels: [],
    qzssClock: "gps",
    troposphereModel: "rtklib",
  };
  const [row] = NodeBindings.sppInputsFromRinexObs(nav, obs);
  const coefficients: [number, number, number] | "gpsKlobuchar" | null = row.galileoNequick;
  const plain = { ...legacy, galileoNequick: coefficients };
  const browserRequest: WebBindings.SppRequest = plain;
  const request: NodeBindings.SppRequest = plain;
  // @ts-expect-error A browser request may contain a browser SBAS grid.
  nav.solveBroadcast(browserRequest);
  nav.solveBroadcast(plain);
  return [nav.solveBroadcast(legacy), nav.solveBroadcast(row), nav.solveBroadcast(request)];
}
void checkRinexInputs;

const geodesic: WebBindings.GeodesicDirectResult = NodeBindings.geodesicDirectDetailed(0, 0, 0, 1);
const automatic: WebBindings.IntegratorOptions = {
  integrationSelector: NodeBindings.IntegrationSelector.Automatic,
};
const explicit: WebBindings.IntegratorOptions = {
  method: NodeBindings.IntegrationMethod.DormandPrince54,
};
const atomicDate: Float64Array = NodeBindings.utcToTaiJd(2457754.5, 0);
void [geodesic, automatic, explicit, atomicDate];

const integrationMethodNames: Record<WebBindings.IntegrationMethod, string> = {
  [WebBindings.IntegrationMethod.RungeKutta4]: "rk4",
  [WebBindings.IntegrationMethod.DormandPrince54]: "dp54",
  [WebBindings.IntegrationMethod.DormandPrince853]: "dp853",
};

function readIntegrationMethod(
  options: WebBindings.IntegratorOptions,
): NodeBindings.IntegrationMethod | null | undefined {
  return options.method;
}
void readIntegrationMethod;

const positioningErrorNames: Record<NodeBindings.PositioningErrorDetail["kind"], string> = {
  INVALID_INPUT: "invalid input",
  TOO_FEW_SATELLITES: "too few satellites",
  TOO_FEW_MEASUREMENTS: "too few measurements",
  SINGULAR: "singular",
  DUPLICATE_OBSERVATION: "duplicate observation",
  EPHEMERIS_LOST: "ephemeris lost",
  SELECTION_UNSETTLED: "selection unsettled",
  UT1_OUTSIDE_COVERAGE: "UT1 outside coverage",
  SOLUTION_REJECTED: "solution rejected",
  NO_COARSE_SOLUTION: "no coarse solution",
  EMPTY_EPOCHS: "empty epochs",
  EPOCH_INPUT: "epoch input",
  PRECISE_SOLVE_FAILED: "precise solve failed",
  BROADCAST_SOLVE_FAILED: "broadcast solve failed",
  FAULT_UNRESOLVED: "fault unresolved",
  RAIM_CONFIGURATION: "RAIM configuration",
  OBSERVATION: "observation",
  MISSING_APPROX_POSITION: "missing approximate position",
  UNDEFINED_RECEIVE_TIME: "undefined receive time",
  DGNSS_INVALID_INPUT: "invalid DGNSS input",
  RTK_FLOAT: "RTK float",
  RTK_FIXED: "RTK fixed",
  OTHER: "other",
};
void positioningErrorNames;

function integrationMethodName(method: NodeBindings.IntegrationMethod): string {
  switch (method) {
    case NodeBindings.IntegrationMethod.RungeKutta4:
    case NodeBindings.IntegrationMethod.DormandPrince54:
    case NodeBindings.IntegrationMethod.DormandPrince853:
      return integrationMethodNames[method];
  }
}
void integrationMethodName;

type _FilterError = Assert<
  Equal<
    NodeBindings.PppFilterError["detail"]["kind"],
    | "DIMENSIONS"
    | "NON_FINITE_INPUT"
    | "SINGULAR_INNOVATION"
    | "NON_FINITE_RESULT"
    | "NEGATIVE_POSTERIOR_VARIANCE"
  >
>;

function posteriorVarianceStateIndex({ detail }: WebBindings.PppFilterError): number | undefined {
  if (detail.kind === "NEGATIVE_POSTERIOR_VARIANCE") return detail.stateIndex;
  return undefined;
}
void posteriorVarianceStateIndex;

type _TimeError = Assert<
  Equal<WebBindings.CoverageError["detail"]["kind"], "INVALID_INPUT" | "OUTSIDE_COVERAGE">
>;
type _RelposError = Assert<
  Equal<NodeBindings.RelposError["detail"], WebBindings.RelposErrorDetail>
>;

function assembleMsm(
  source: NodeBindings.BroadcastEphemeris,
  observations: NodeBindings.RtcmMsmMessage[],
  resolve: WebBindings.RtcmSppEpochMapper,
) {
  const rows: NodeBindings.RtcmSppEpochInputs[] = NodeBindings.sppInputsFromRtcmMsm(
    source,
    observations,
    resolve,
    { galileoIonosphere: "nequickG", nequickGArithmetic: "fast" },
  );
  const coefficients: [number, number, number] | "gpsKlobuchar" | null = rows[0].galileoNequick;
  return [coefficients, source.solveBroadcast(rows[0])];
}
void assembleMsm;

function release450Contracts(
  sp3: NodeBindings.Sp3,
  artifact: NodeBindings.PreciseInterpolantArtifact,
  samples: NodeBindings.PreciseEphemerisSampleSource,
  interpolant: NodeBindings.PreciseEphemerisInterpolant,
  nav: NodeBindings.BroadcastEphemeris,
  ssr: NodeBindings.SsrCorrectedEphemeris,
  ssrStore: NodeBindings.SsrCorrectionStore,
  sbasStore: NodeBindings.SbasCorrectionStore,
  selection: NodeBindings.Sp3Selection,
  query: NodeBindings.ExactEpochQuery,
  law: NodeBindings.GnssAttitudeLaw,
  trajectory: NodeBindings.OrbitAttitudeTrajectory,
  epochs: Float64Array,
) {
  const scales: Array<NodeBindings.TimeScale | undefined> = [
    sp3.queryTimeScale,
    sp3.rinexSppReceiveTimeScale,
    artifact.queryTimeScale,
    samples.queryTimeScale,
    interpolant.queryTimeScale,
    nav.queryTimeScale,
    nav.rinexSppReceiveTimeScale,
    ssr.queryTimeScale,
    nav.ssrQueryTimeScale(ssrStore, true, null, null),
    nav.sbasQueryTimeScale(sbasStore, "S20", null),
    selection.queryTimeScale,
  ];
  const velocities: Float64Array[] = [
    sp3.velocitySelectedAtExactQuery("G01", query, 0),
    artifact.velocitySelectedAtExactQuery("G01", query, 0),
    samples.velocitySelectedAtExactQuery("G01", query, 0),
    interpolant.velocitySelectedAtExactQuery("G01", query, 0),
    nav.velocitySelectedAtExactQuery("G01", query, 0),
    ssr.velocitySelectedAtExactQuery("G01", query, 0),
    nav.ssrVelocitySelectedAtExactQuery(ssrStore, "G01", query, 0, true, null, null),
    nav.sbasVelocitySelectedAtExactQuery(sbasStore, "S20", "G01", query, 0, null),
    nav.recordVelocityAtExactQueries("G01", null, query, query),
    nav.recordVelocityAtExactQueries("G01", 12, query, query),
  ];

  using provider = new NodeBindings.GnssAttitudeProvider(law);
  using configuredLaw: NodeBindings.GnssAttitudeLaw = provider.law;
  provider.clearCache();
  using oneAtt: NodeBindings.GnssAttitude = provider.attitude(trajectory, 0);
  using oneEval: NodeBindings.GnssAttitudeEvaluation = provider.evaluation(trajectory, 0);
  const batchAtt: NodeBindings.GnssAttitude[] = provider.attitudeBatch(trajectory, epochs);
  const batchEval: NodeBindings.GnssAttitudeEvaluation[] = provider.evaluationBatch(
    trajectory,
    epochs,
  );
  const fnBatch: NodeBindings.GnssAttitude[] = NodeBindings.gnssAttitudeBatch(
    law,
    trajectory,
    epochs,
  );
  const fnTimingBatch: NodeBindings.GnssAttitudeEvaluation[] =
    NodeBindings.gnssAttitudeBatchWithTurnTiming(
      law,
      trajectory,
      epochs,
      NodeBindings.TurnTiming.Geometric,
    );
  using orekit = new NodeBindings.OrekitGnssAttitudeProvider(law);
  const orekitBatch: NodeBindings.GnssAttitudeEvaluation[] = orekit.attitudeBatch(
    trajectory,
    epochs,
  );

  const trustRegionDefault: NodeBindings.OrbitFitOptions =
    NodeBindings.orbitFitOptionsTrustRegion();
  const trustRegionLu: NodeBindings.OrbitFitOptions =
    NodeBindings.orbitFitOptionsTrustRegion("nalgebraLu");
  const webTrustRegion: WebBindings.OrbitFitOptions =
    WebBindings.orbitFitOptionsTrustRegion("ownedGaussianFirstTie");
  const qrFit: NodeBindings.OrbitFitReport = NodeBindings.fitSp3EcefPreciseOrbit(sp3, "G02", {
    estimator: NodeBindings.OrbitFitEstimator.NormalizedQr,
    forceModel: "two_body",
  });
  const trFit: NodeBindings.OrbitFitReport = NodeBindings.fitSp3EcefPreciseOrbit(
    sp3,
    "G02",
    trustRegionDefault,
  );

  const undefCheck = (detail: WebBindings.PositioningErrorDetail): number | undefined => {
    if (detail.kind === "UNDEFINED_RECEIVE_TIME") {
      const obsScale: string = detail.observationScale;
      const targetScale: string = detail.targetScale;
      void obsScale;
      void targetScale;
      return detail.epochIndex;
    }
    return undefined;
  };

  return {
    scales,
    velocities,
    configuredLaw,
    oneAtt,
    oneEval,
    batchAtt,
    batchEval,
    fnBatch,
    fnTimingBatch,
    orekitBatch,
    trustRegionLu,
    webTrustRegion,
    qrFit,
    trFit,
    undefCheck,
  };
}
void release450Contracts;

function release460Contracts(
  sp3: NodeBindings.Sp3,
  artifact: NodeBindings.PreciseInterpolantArtifact,
  samples: NodeBindings.PreciseEphemerisSampleSource,
  interpolant: NodeBindings.PreciseEphemerisInterpolant,
  nav: NodeBindings.BroadcastEphemeris,
  ssr: NodeBindings.SsrCorrectedEphemeris,
  sbas: NodeBindings.SbasCorrectedEphemeris,
  selection: NodeBindings.Sp3Selection,
  ssrStore: NodeBindings.SsrCorrectionStore,
  obs: NodeBindings.RinexObs,
  law: NodeBindings.GnssAttitudeLaw,
  trajectory: NodeBindings.OrbitAttitudeTrajectory,
  attitudeSample: NodeBindings.AttitudeSample,
  orientedSamples: NodeBindings.OrientedPreciseEphemerisStateSample[],
  pppEpochs: NodeBindings.PppEpoch[],
  pppRc: NodeBindings.PppRangeCorrections,
  dualEpochs: NodeBindings.RtkDualFrequencyArcEpoch[],
  webSp3: WebBindings.Sp3,
  webNav: WebBindings.BroadcastEphemeris,
  webObs: WebBindings.RinexObs,
) {
  // Optional-clock reads across all ephemeris sources
  const optReads: Array<NodeBindings.Ut1Validated<NodeBindings.SelectedPositionOptionalClock> | null> =
    [
      sp3.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      artifact.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      samples.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      interpolant.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      selection.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      nav.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      ssr.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
      sbas.positionOptionalClockSelectedAtJ2000S("G01", 0, 0),
    ];

  // Tolerances
  const tols: number[] = [
    NodeBindings.PIVOT_EPSILON(),
    NodeBindings.FREQUENCY_MATCH_EPS_HZ(),
    NodeBindings.FREQUENCY_DENOMINATOR_EPS_HZ(),
    NodeBindings.WHOLE_SECOND_EPS_S(),
    NodeBindings.ECCENTRICITY_ZERO_EPS(),
    NodeBindings.VECTOR_NORM_ZERO_EPS(),
    NodeBindings.YAW_SINGULARITY_EPS_RAD(),
    NodeBindings.GLONASS_TIME_EPS_S(),
    NodeBindings.DOPPLER_GRID_EDGE_EPS_HZ(),
    NodeBindings.SBAS_IGP_COORD_EPS_DEG(),
    NodeBindings.PPP_FREQUENCY_REL_EPS(),
    NodeBindings.PPP_FREQUENCY_ABS_EPS_HZ(),
    NodeBindings.LAMBDA_REDUCTION_EPS(),
    NodeBindings.REDUCED_ORBIT_SOLVER_TOL(),
    NodeBindings.REDUCED_ORBIT_KEPLER_STEP_EPS_RAD(),
  ];

  // Frame additions
  const posArr = new Float64Array([6378137, 0, 0]);
  const up: Float64Array = NodeBindings.geocentricUp(posArr);
  const east: Float64Array = NodeBindings.geocentricEast(up);
  const neu: NodeBindings.GeocentricNeuBasis = NodeBindings.geocentricNeuBasis(posArr);
  using itrfPos = new NodeBindings.ItrfPositionM(6378137, 0, 0);
  using itrfVel = new NodeBindings.ItrfVelocityMS(0, 0, 0);
  const geo: NodeBindings.Wgs84Geodetic = NodeBindings.itrfToGeodetic(itrfPos);
  using roundTripPos: NodeBindings.ItrfPositionM = NodeBindings.geodeticToItrf(geo);

  // Integrity additions
  const cov2 = new Float64Array([4, 1, 1, 2]);
  const gainA = new Float64Array([1, 0]);
  const gainB = new Float64Array([0, 1]);
  const sigmas = new Float64Array([2, 3]);
  using ell95: NodeBindings.ErrorEllipse2 = NodeBindings.errorEllipse2x2(cov2, 0.95);
  using ell1: NodeBindings.ErrorEllipse2 = NodeBindings.errorEllipse2x2Unit(cov2);
  const sig: number = NodeBindings.metricSigma(gainA, sigmas);
  const crs: number = NodeBindings.metricCross(gainA, gainB, sigmas);
  const ei: number | undefined = NodeBindings.erfcInv(0.5);
  const nq: number = NodeBindings.normalQ(1.96);
  const nqi: number | undefined = NodeBindings.normalQInv(0.025);

  // HAS module
  const hasSentinels: number[] = [
    NodeBindings.HAS_ORBIT_RADIAL_INVALID(),
    NodeBindings.HAS_ORBIT_ALONG_CROSS_INVALID(),
    NodeBindings.HAS_CLOCK_INVALID(),
    NodeBindings.HAS_CLOCK_DO_NOT_USE(),
    NodeBindings.HAS_CODE_BIAS_INVALID(),
    NodeBindings.HAS_PHASE_BIAS_INVALID(),
  ];
  using gst = new NodeBindings.GnssWeekTow(NodeBindings.TimeScale.Gst, 2300, 1200);
  const mult: number = NodeBindings.dcmMultiplier(1);
  const validS: number | undefined = NodeBindings.hasValidityIntervalS(5);
  const refS: number = NodeBindings.hasMt1ReferenceJ2000S(gst, 0);
  using decodedHas: NodeBindings.HasMt1DecodeResult = NodeBindings.decodeHasMt1WithContext(
    new Uint8Array(0),
    null,
  );
  const encodedHas: Uint8Array = NodeBindings.encodeHasMt1WithContext(
    decodedHas.message,
    decodedHas.context,
  );
  const conv: NodeBindings.HasPhaseBiasConversion = NodeBindings.hasPhaseBiasConversion({
    sat: "E01",
    signalId: 0,
    biasCycles: 1.0,
    discontinuityIndicator: 0,
  });
  const hasIngestReport: NodeBindings.HasIngestionReport = ssrStore.ingestHasMt1WithReport(
    decodedHas.message,
    gst,
  );

  // Orbit determination additions
  const odOpts: NodeBindings.OrbitFitOptions = {
    forceModel: "earthPhaseA",
    geometryThresholds: { condCutoff: 1e6, gdopCutoff: 8 },
  };
  const odVal: NodeBindings.Ut1Validated<NodeBindings.OrbitFitReport> =
    NodeBindings.fitSp3PreciseOrbitWithValidity(sp3, "G01", odOpts, "permissive");
  const odEcefVal: NodeBindings.Ut1Validated<NodeBindings.OrbitFitReport> =
    NodeBindings.fitSp3EcefPreciseOrbitWithValidity(sp3, "G01", odOpts, "permissive");
  const odState: NodeBindings.OrbitFitReport = NodeBindings.fitPreciseEphemerisStateSampleOrbit(
    orientedSamples,
    "G01",
    odOpts,
  );
  const odAll: NodeBindings.OrbitFitReport = NodeBindings.fitAllSp3PreciseOrbits(sp3, odOpts);

  // sat_metadata & constellation
  using svn = NodeBindings.Svn.parse("G049");
  using ep = NodeBindings.MetadataEpoch.fromCalendar(2024, 1, 1, 0);
  const techCode: string = NodeBindings.techniqueCode(NodeBindings.Technique.Gnss);
  using meta: NodeBindings.SatelliteMetadata = NodeBindings.parseSatMetadata("");
  const datedCatalog: NodeBindings.DatedCatalog = NodeBindings.fromSatMetadataAt("G", meta, ep);
  const plainRecords: NodeBindings.ConstellationRecord[] = NodeBindings.datedRecords(
    datedCatalog.records,
  );
  const overlaid: NodeBindings.DatedRecord[] = NodeBindings.mergeSatMetadataAt(
    plainRecords,
    meta,
    ep,
  );

  // broadcast_fit
  const cnavConsts: [number, number] = [
    NodeBindings.GPS_CNAV_A_REF_M(),
    NodeBindings.GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S(),
  ];
  const bfOpts: NodeBindings.BroadcastFitOptions = NodeBindings.broadcastFitOptionsForMessage(
    NodeBindings.BroadcastFitMessage.GpsLnav,
  );
  using toe = new NodeBindings.GnssWeekTow(NodeBindings.TimeScale.Gpst, 2111, 0);
  using bf: NodeBindings.BroadcastFit = NodeBindings.fitBroadcastEphemeris(
    interpolant,
    "G01",
    toe,
    bfOpts,
  );
  const bfAcc: NodeBindings.BroadcastFitAccuracy = NodeBindings.broadcastRecordFitAccuracy(
    sp3,
    bf.float.record,
    bfOpts,
  );
  using bfQuant: NodeBindings.BroadcastRecordJs = NodeBindings.quantizeBroadcastRecord(
    bf.float.record,
  );

  // eclipse_season
  const betaLim: number = NodeBindings.yawRateBetaLimitRad(1e-4, 1e-3);
  const turnLimits: NodeBindings.GnssTurnLimits = NodeBindings.gnssTurnLimits(law);
  const sGeom: NodeBindings.SeasonGeometry = NodeBindings.seasonGeometry(attitudeSample);
  const eSeasons: NodeBindings.EclipseSeason[] = NodeBindings.eclipseSeasons(trajectory, 0, 86400);
  const tSeasons: NodeBindings.GnssTurnSeasons = NodeBindings.gnssTurnSeasons(
    law,
    trajectory,
    0,
    86400,
  );
  const cSeasonsArr: NodeBindings.SatelliteSeasonsResult[] =
    NodeBindings.constellationSeasonsSerial([law, null], [trajectory, trajectory], 0, 86400);
  const cSeasonsFn: NodeBindings.SatelliteSeasonsResult[] = NodeBindings.constellationSeasonsSerial(
    [law],
    () => trajectory,
    0,
    86400,
  );

  // prediction_quality
  const pqConsts: number[] = [
    NodeBindings.MAX_SPAN_EPOCHS(),
    NodeBindings.DEFAULT_GRID_LATITUDE_BANDS(),
    NodeBindings.DEFAULT_GRID_LONGITUDES(),
    NodeBindings.MAX_GRID_RECEIVERS(),
  ];
  const srcStr: string = NodeBindings.comparedSourceToString(NodeBindings.ComparedSource.Predicted);
  using span = new NodeBindings.PredictionSpan(0, 3600, 900);
  using grid = NodeBindings.ReceiverGrid.equalArea(6, 12);
  using sisreW = new NodeBindings.SisreWeights(0.99, 0.02);
  using sisreSel = NodeBindings.SisreWeightSelection.fixed(sisreW);
  using pqReport: NodeBindings.PredictionQualityReport = NodeBindings.assessPrediction(
    sp3,
    nav,
    ["G01"],
    span,
    { grid, sisreWeights: sisreW },
  );
  const epSeries: NodeBindings.PredictionEpochSeries | undefined = pqReport.epochSeries("G01");
  using contReport: NodeBindings.PredictionContinuityReport = NodeBindings.predictionContinuity(
    sp3,
    interpolant,
    ["G01"],
    span,
    { grid, sisreWeights: sisreSel },
  );

  // satellite_events
  using seClockSample = new NodeBindings.ClockSample(0, 1e-4);
  using seOrbitRep: NodeBindings.SatelliteEventReport = NodeBindings.sp3OrbitEvents([sp3], {
    satellites: { kind: "system", system: NodeBindings.GnssSystem.Gps },
    productDisagreementBoundM: 10.0,
    orbitResidualTolerance: { baseM: 0.2 },
    gapFit: {
      sideS: 21600,
      minSideSamples: 9,
      maxGapS: 172800,
      boundM: 500,
      validity: "permissive",
    },
  });
  using seClockRep: NodeBindings.SatelliteEventReport = NodeBindings.sp3ClockEvents([sp3], {
    satellites: ["G03"],
    thresholdSigmas: 5.0,
    minStepS: 1e-12,
    minDifferences: 10,
    gapFactor: 1.5,
  });
  using seSeriesTl: NodeBindings.SatelliteTimeline = NodeBindings.clockSeriesJumps("G03", [
    seClockSample,
    { epochJ2000S: 30, clockS: 1e-4 },
  ]);
  using seSeriesPacked: NodeBindings.SatelliteTimeline = NodeBindings.clockSeriesJumps("G03", {
    epochsJ2000S: new Float64Array([0, 30]),
    clocksS: new Float64Array([1e-4, 1e-4]),
  });
  using seBrdcRep: NodeBindings.SatelliteEventReport = NodeBindings.broadcastEvents(nav, {
    satellites: "all",
    orbitStepBoundM: 300,
    clockStepBoundS: 1e-6,
    maxExtrapolationS: 3600,
  });
  using seWebBrdcRep: WebBindings.SatelliteEventReport = WebBindings.broadcastEvents(webNav);
  using seCombined: NodeBindings.SatelliteEventReport = seOrbitRep.combine(seBrdcRep);
  const seScale: NodeBindings.TimeScale = seCombined.timeScale;
  const seSats: string[] = seCombined.satellites;
  const seAllEvents: NodeBindings.SatelliteEvent[] = seCombined.events();
  const seOrbitArcs: NodeBindings.EventFreeArc[] = seCombined.eventFreeArcs(
    NodeBindings.FitTarget.Orbit,
  );
  const seTl: NodeBindings.SatelliteTimeline | undefined = seCombined.timeline("G03");
  const seUntested: NodeBindings.UntestedInterval[] = seSeriesTl.untested;
  const seCleanHist: number | undefined = seSeriesTl.cleanHistoryAfterS(0);
  const seManeuvers: NodeBindings.SatelliteEvent[] = seSeriesTl.eventsOf(
    NodeBindings.SatelliteEventKind.Maneuver,
  );
  const seEv0: NodeBindings.SatelliteEvent = seAllEvents[0];
  const seEvEnd: number | undefined = seEv0.endJ2000S;
  const seEvEvidence: NodeBindings.EventEvidence[] = seEv0.evidence;
  const seEvSize: NodeBindings.EventSize | null = seEv0.size;
  using seSeed: NodeBindings.PostEventSeed = NodeBindings.postEventBroadcastSeed(nav, seEv0);
  const seSeedPos: Float64Array = seSeed.positionEcefM;
  const seSeedVel: Float64Array = seSeed.velocityEcefMS;
  const seSeedIssue: NodeBindings.BroadcastIssue | null = seSeed.issueOfData;
  const seSeedAcc: number | undefined = seSeed.svAccuracyM;
  const seSeedHist: number = seSeed.historySAt(0);
  const seUntestedReason: NodeBindings.UntestedReason = NodeBindings.UntestedReason.RunEnd;

  // Closed gaps: geometry_quality_labels, broadcast_fde, rinex_obs_spp_convenience,
  // ppp_auto_init_float/fixed, rtk_arc_sequential/static, wide_lane_rtk
  using gqThresh = new NodeBindings.GeometryQualityThresholds(100, 5);
  using gqHandleRes: NodeBindings.GeometryQuality = NodeBindings.classifyGeometryQuality(
    4,
    4,
    2,
    50,
    2,
    false,
    gqThresh,
  );
  using gqObjRes: NodeBindings.GeometryQuality = NodeBindings.classifyGeometryQuality(
    4,
    4,
    2,
    50,
    2,
    false,
    { condCutoff: 100, gdopCutoff: 5 },
  );

  const fdeReq: NodeBindings.FdeRequest = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    sbasIono: { iodi: 1, igps: [{ latDeg: 50, lonDeg: 10, verticalDelayM: 2.0, t0J2000S: 0 }] },
    minPlausibleRadiusM: 6.3e6,
    maxPlausibleRadiusM: 6.5e6,
    maxConvergedResidualRmsM: 500,
    validation: { maxPdop: 10, maxGdop: 12 },
  };
  const fdeRes: NodeBindings.FdeSolution = nav.fde(fdeReq);

  using rinexSrc = NodeBindings.RinexSppSource.withBroadcastContext(sp3, nav);
  using webRinexSrc = new WebBindings.RinexSppSource(webSp3, webNav);
  const rinexSp3Inputs: NodeBindings.AssembledSppEpochInputs[] = NodeBindings.sppInputsFromRinexObs(
    sp3,
    obs,
  );
  const rinexSrcBatch: NodeBindings.RinexSppSolutionBatch = NodeBindings.solveSppFromRinexObs(
    rinexSrc,
    obs,
  );
  const webRinexBatch: WebBindings.RinexSppSolutionBatch = WebBindings.solveSppFromRinexObs(
    webRinexSrc,
    webObs,
  );

  const pppFloatRes: NodeBindings.PppFloatSolution = NodeBindings.solvePppAutoInitFloat(
    interpolant,
    pppEpochs,
    undefined,
    { rangeCorrections: pppRc },
  );
  const pppFixedRes: NodeBindings.PppFixedSolution = NodeBindings.solvePppAutoInitFixedWithStrategy(
    artifact,
    pppEpochs,
    undefined,
    { rangeCorrections: pppRc },
    { ambiguity: { wavelengthsM: {}, offsetsM: {} }, rangeCorrections: pppRc },
    "canonical",
  );

  const rtkAntenna: NodeBindings.RtkReceiverAntennaCorrections = {
    base: { pcoNeuM: [0, 0, 0.1], noaziPcvM: [[0, 0]] },
    rover: {
      pcoNeuM: [0, 0, 0.1],
      noaziPcvM: [{ zenithDeg: 0, valueM: 0 }],
      aziPcvM: [{ azimuthDeg: 0, zenithDeg: 0, valueM: 0 }],
    },
  };
  const wlSeqRes: NodeBindings.RtkWideLaneFixedSequentialArcResult =
    NodeBindings.solveWideLaneFixedRtkArc(dualEpochs, {
      wideLane: {
        baseM: [0, 0, 0],
        options: { minEpochs: 2, toleranceCycles: 0.5, skipShortFragments: false },
      },
      ionosphereFree: { baseM: [0, 0, 0] },
      solve: {
        mode: "sequential",
        config: {
          baseM: [0, 0, 0],
          model: { codeSigmaM: 0.5, phaseSigmaM: 0.005 },
          baselinePriorSigmaM: 100,
          ambiguityPriorSigmaM: 1000,
          updateOpts: { receiverAntennaCorrections: rtkAntenna },
        },
      },
    });
  const wlStaticRes: NodeBindings.RtkWideLaneCombinedResult = NodeBindings.solveWideLaneFixedRtkArc(
    dualEpochs,
    {
      wideLane: {
        baseM: [0, 0, 0],
        options: { minEpochs: 2, toleranceCycles: 0.5, skipShortFragments: false },
      },
      ionosphereFree: { baseM: [0, 0, 0] },
      solve: {
        mode: "static",
        config: {
          arc: {
            baseM: [0, 0, 0],
            model: { codeSigmaM: 0.5, phaseSigmaM: 0.005 },
            baselinePriorSigmaM: 100,
            ambiguityPriorSigmaM: 1000,
            updateOpts: { receiverAntennaCorrections: rtkAntenna },
          },
        },
      },
    },
  );
  const seqMethod: "wideLaneNarrowLaneSequential" = wlSeqRes.metadata.integerMethod;
  const staticMethod: "wideLaneNarrowLaneLambda" = wlStaticRes.metadata.integerMethod;

  return {
    optReads,
    tols,
    east,
    neu,
    itrfVel,
    roundTripPos,
    ell95,
    ell1,
    sig,
    crs,
    ei,
    nq,
    nqi,
    hasSentinels,
    mult,
    validS,
    refS,
    encodedHas,
    conv,
    hasIngestReport,
    odVal,
    odEcefVal,
    odState,
    odAll,
    svn,
    techCode,
    overlaid,
    cnavConsts,
    bfAcc,
    bfQuant,
    betaLim,
    turnLimits,
    sGeom,
    eSeasons,
    tSeasons,
    cSeasonsArr,
    cSeasonsFn,
    pqConsts,
    srcStr,
    epSeries,
    contReport,
    seClockRep,
    seSeriesPacked,
    seWebBrdcRep,
    seScale,
    seSats,
    seOrbitArcs,
    seTl,
    seUntested,
    seCleanHist,
    seManeuvers,
    seEvEnd,
    seEvEvidence,
    seEvSize,
    seSeedPos,
    seSeedVel,
    seSeedIssue,
    seSeedAcc,
    seSeedHist,
    seUntestedReason,
    gqHandleRes,
    gqObjRes,
    fdeRes,
    rinexSp3Inputs,
    rinexSrcBatch,
    webRinexBatch,
    pppFloatRes,
    pppFixedRes,
    seqMethod,
    staticMethod,
  };
}
void release460Contracts;

function release470Contracts(
  bytes: Uint8Array,
  ionex: NodeBindings.Ionex,
  terrain: NodeBindings.MmapTerrain,
  webTerrain: WebBindings.MmapTerrain,
  spk: NodeBindings.Spk,
  webSpk: WebBindings.Spk,
  tle: NodeBindings.Tle,
  webTle: WebBindings.Tle,
  sat: NodeBindings.Sgp4Satellite,
  webSat: WebBindings.Sgp4Satellite,
  nav: NodeBindings.BroadcastEphemeris,
  navFile: NodeBindings.RinexNavFile,
  sp3: NodeBindings.Sp3,
  ephSource: NodeBindings.EphemerisSource,
  sbasStore: NodeBindings.SbasCorrectionStore,
  rxGeo: NodeBindings.Wgs84Geodetic,
  instant: NodeBindings.Instant,
  webInstant: WebBindings.Instant,
  ehState: NodeBindings.CartesianState,
  ehHarmonics: NodeBindings.ZonalHarmonics,
  ehMeanOpts: NodeBindings.MeanConversionOptions,
  ehCirc: NodeBindings.CircularElements,
) {
  // Defect 3: optional receiver heightM in IONEX slant-delay batches
  const ionexReqWithHeight: NodeBindings.IonexSlantRequest = {
    latDeg: 47.0,
    lonDeg: 11.0,
    heightM: 424.0,
    azimuthDeg: 120.0,
    elevationDeg: 6.5,
    epochJ2000S: 0,
    frequencyHz: 1_575_420_000,
  };
  const ionexReqDefaultHeight: WebBindings.IonexSlantRequest = {
    latDeg: 47.0,
    lonDeg: 11.0,
    azimuthDeg: 120.0,
    elevationDeg: 6.5,
    epochJ2000S: 0,
    frequencyHz: 1_575_420_000,
  };
  const ionexBatch: NodeBindings.IonexSlantBatchResult[] = ionex.slantDelaysBatchResults([
    ionexReqWithHeight,
    ionexReqDefaultHeight,
  ]);
  const ionexBatchFn: NodeBindings.IonexSlantBatchResult[] = NodeBindings.ionexSlantDelayResults(
    ionex,
    [ionexReqWithHeight, ionexReqDefaultHeight],
  );

  // 1. terrain_horizon
  using hGrid = NodeBindings.egm96Grid();
  using hModel = NodeBindings.HorizonEarthModel.wgs84GeoidGrid(hGrid);
  using hStation = NodeBindings.HorizonStation.terrainSurfaceDeg(47.0, 11.0);
  using hMask: NodeBindings.HorizonMask = NodeBindings.horizonMask(terrain, hStation, {
    azimuthStepDeg: 5,
    coverage: NodeBindings.HorizonCoveragePolicy.AllowPartial,
    earthModel: hModel,
  });
  using webHMask: WebBindings.HorizonMask = WebBindings.HorizonMask.compute(
    webTerrain,
    { kind: "terrainSurfaceDeg", latDeg: 47.0, lonDeg: 11.0 },
    { coverage: WebBindings.HorizonCoveragePolicy.RequireComplete },
  );
  const hAz: Float64Array = hMask.azimuthsDeg;
  const hEl: Float64Array = hMask.elevationsRad;
  const hSectors: NodeBindings.HorizonSector[] = hMask.sectors;
  const hVerdict: NodeBindings.HorizonVerdict = hMask.verdictDeg(90, 5);

  // 2. geoid
  const nodataVals: [number, number, number] = [
    NodeBindings.projGtxNodata(),
    NodeBindings.ngsBinNodata(),
    NodeBindings.ngsBinNodataNeg(),
  ];
  using gtxGrid: NodeBindings.GeoidGrid = NodeBindings.GeoidGrid.fromProjGtx(bytes);
  using binGrid: NodeBindings.GeoidGrid = NodeBindings.GeoidGrid.fromNgsBin(bytes);
  using isgGrid: NodeBindings.GeoidGrid = NodeBindings.GeoidGrid.fromIsg(bytes);
  using customGrid: WebBindings.GeoidGrid = WebBindings.GeoidGrid.fromSamples(
    {
      latMinDeg: 0,
      lonMinDeg: 0,
      dlatDeg: 1,
      dlonDeg: 1,
      nLat: 2,
      nLon: 2,
      registration: WebBindings.GridRegistration.NodeCentered,
      rowOrder: WebBindings.GridRowOrder.SouthToNorth,
    },
    new Float64Array([0, 1, 2, 3]),
  );
  const undulChecked: number = gtxGrid.undulationCheckedDeg(
    45,
    10,
    NodeBindings.GeoidInterpolation.NgsBiquadratic,
  );
  const undulOrGap: number | undefined = binGrid.undulationOrGapDeg(
    45,
    10,
    NodeBindings.GeoidInterpolation.NgsIntgSpline,
  );
  const orthoChecked: number = isgGrid.orthometricHeightCheckedDeg(
    100,
    45,
    10,
    "wgs84",
    NodeBindings.GeoidInterpolation.Bilinear,
  );
  using geoidRef: NodeBindings.GeoidReference = NodeBindings.GeoidReference.egm2008();

  // 3. geodesic
  using ellGrs80: NodeBindings.GeodesicEllipsoid = NodeBindings.GeodesicEllipsoid.grs80();
  using ellSphere: WebBindings.GeodesicEllipsoid = WebBindings.GeodesicEllipsoid.sphere(6_371_000);
  const ellDir: NodeBindings.GeodesicDirectResult = ellGrs80.direct(0, 0, 90, 1000);
  const ellInv: NodeBindings.GeodesicInverseResult = ellGrs80.inverse(0, 0, 1, 1);
  const verts = new Float64Array([0, 0, 0, 1, 1, 1, 1, 0]);
  const polyRes: NodeBindings.GeodesicPolygonResult =
    NodeBindings.geodesicPolygonAreaPerimeter(verts);
  const polyHolesRes: NodeBindings.GeodesicPolygonWithHolesResult =
    ellGrs80.polygonWithHolesAreaPerimeter(verts, [
      new Float64Array([0.2, 0.2, 0.2, 0.4, 0.4, 0.2]),
    ]);
  const polylineRes: NodeBindings.GeodesicPolygonResult =
    NodeBindings.geodesicPolylineLength(verts);
  using polyAcc: NodeBindings.GeodesicPolygon = ellGrs80.polygon();
  polyAcc.addPoint(0, 0);
  const polyTest: NodeBindings.GeodesicPolygonResult = polyAcc.testPoint(1, 1);

  // 4. frame_catalog (PMM)
  const pmmPoles: NodeBindings.PlateRotationPole[] = NodeBindings.plateMotionPoles(
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
  );
  const pmmBias: NodeBindings.OriginRateBias | null = NodeBindings.plateMotionOriginRateBias(
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
  );
  const wtzrPos = new Float64Array([4_075_580, 931_854, 4_801_568]);
  const pmmVel: Float64Array = NodeBindings.plateVelocity(
    wtzrPos,
    NodeBindings.TectonicPlate.Eurasia,
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
  );
  const pmmEnu: NodeBindings.PlateVelocityEnu = NodeBindings.plateVelocityEnu(
    wtzrPos,
    NodeBindings.TectonicPlate.Eurasia,
    NodeBindings.PlateMotionModel.Itrf2014Pmm,
  );
  const pmmDisp: NodeBindings.TerrestrialDisplacementM = NodeBindings.plateDisplacement(
    wtzrPos,
    NodeBindings.TectonicPlate.Eurasia,
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
    2015,
    2025,
  );
  const pmmProp: Float64Array = NodeBindings.propagatePositionOnPlate(
    wtzrPos,
    NodeBindings.TectonicPlate.Eurasia,
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
    2015,
    2025,
  );
  const pmmXform: NodeBindings.TerrestrialState = NodeBindings.transformBetweenEpochs(
    wtzrPos,
    NodeBindings.TerrestrialFrame.Itrf2014,
    2010,
    NodeBindings.TerrestrialFrame.Itrf2020,
    2025,
    NodeBindings.TectonicPlate.Eurasia,
    NodeBindings.PlateMotionModel.Itrf2020Pmm,
  );

  // 5. nmea
  using nmeaParsed: NodeBindings.NmeaMessageParseResult = NodeBindings.parseNmeaMessages(bytes);
  const nmeaMsgs: NodeBindings.NmeaMessage[] = nmeaParsed.messages;
  const gnsLine: string = NodeBindings.nmeaWriteGns({ talker: "GN", modeIndicator: "AAAA" });
  const hdtLine: string = NodeBindings.nmeaWriteHdt({ talker: "GP", headingTrueDeg: 180.0 });
  const thsLine: string = NodeBindings.nmeaWriteThs({
    talker: "GN",
    headingTrueDeg: 180.0,
    mode: "A",
  });
  const rotLine: string = NodeBindings.nmeaWriteRot({
    talker: "GP",
    rateOfTurnDegMin: 1.5,
    status: "A",
  });
  const vtgLine: string = NodeBindings.nmeaWriteVtg({ talker: "GP", courseTrueDeg: 90.0 });
  const gstLine: string = NodeBindings.nmeaWriteGst({ talker: "GN", rmsRangeResidualM: 1.2 });
  const propLine: string = NodeBindings.nmeaWriteProprietary({
    talker: "PUBX",
    fields: ["00"],
  });

  // 6. gnss_almanac & igs_erp
  using semAlm: NodeBindings.GnssAlmanac = NodeBindings.GnssAlmanac.parseSem("", {
    year: 2026,
    month: 6,
    day: 1,
    hour: 0,
    minute: 0,
    second: 0,
  });
  using yumaAlm: WebBindings.GnssAlmanac = WebBindings.GnssAlmanac.parseYuma("", {
    year: 2026,
    month: 6,
    day: 1,
    hour: 0,
    minute: 0,
    second: 0,
  });
  const semText: string = semAlm.toSem("CURRENT.AL3");
  const yumaText: string = yumaAlm.toYuma();
  using erp: NodeBindings.IgsErpFile = NodeBindings.IgsErpFile.parse("");
  const erpVal: NodeBindings.ErpValue = erp.evaluateAtUtcMjd(60344.25, {
    zonalTidePolicy: NodeBindings.ErpZonalTidePolicy.RestoreIers2010,
    outOfRangePolicy: NodeBindings.ErpOutOfRangePolicy.ExtrapolateRtklib,
  });
  const fargs: Float64Array = NodeBindings.lunisolarFundamentalArguments(0.24);
  const ut1r: NodeBindings.ZonalTideCorrection = NodeBindings.zonalTideUt1rCorrection(0.24);
  const ut1s: NodeBindings.ZonalTideCorrection = NodeBindings.zonalTideUt1sCorrection(0.24);
  using pmSample: NodeBindings.PolarMotionSample = NodeBindings.PolarMotionSample.fromArcseconds(
    0,
    0.1,
    0.2,
  );

  // 7. eop, TimeTables in time/frames, and data catalog
  using finals: NodeBindings.FinalsTable = NodeBindings.parseFinals2000a(bytes);
  using c04: NodeBindings.C04Table = NodeBindings.parseEop20C04(bytes);
  using leaps: NodeBindings.LeapSecondFile = NodeBindings.parseLeapSecondsList(bytes);
  using tables: NodeBindings.TimeTables = NodeBindings.TimeTables.fromFinalsAndLeaps(finals, leaps);
  using webTables: WebBindings.TimeTables = WebBindings.TimeTables.embedded();
  using tsFromTables: NodeBindings.TimeScales = instant.timeScalesWithTables(tables);
  using webTsFromTables: WebBindings.TimeScales = webInstant.timeScalesWithTables(webTables);
  const gcrsToItrsPos: NodeBindings.Ut1Validated<Float64Array> = NodeBindings.gcrsToItrsWithTables(
    new Float64Array([7000, 0, 0]),
    new BigInt64Array([0n]),
    tables,
    true,
  );
  const itrsToGcrsPos: NodeBindings.Ut1Validated<Float64Array> = NodeBindings.itrsToGcrsWithTables(
    new Float64Array([7000, 0, 0]),
    new BigInt64Array([0n]),
    tables,
    "strict",
  );
  const temeStates: NodeBindings.Ut1Validated<NodeBindings.FrameStates> =
    NodeBindings.temeToGcrsWithTables(
      new Float64Array([7000, 0, 0]),
      new Float64Array([0, 7.5, 0]),
      new BigInt64Array([0n]),
      tables,
      true,
    );
  using _temeStatesVal: NodeBindings.FrameStates = temeStates.value;
  using pmProv: NodeBindings.PolarMotionSeriesEarthOrientationProvider =
    finals.toPolarMotionProvider(leaps);
  using propCtx: NodeBindings.PropagationContext =
    new NodeBindings.PropagationContext().withPolarMotionSeriesProvider(pmProv);
  const eopFilename: string = NodeBindings.earthOrientationFilename(
    NodeBindings.EarthOrientationProduct.Finals2000AAll,
  );
  const eopUrl: string = WebBindings.earthOrientationArchiveUrl(
    WebBindings.EarthOrientationProduct.Eop20C04,
  );
  const eopRelpath: string = NodeBindings.earthOrientationCacheRelpath(
    NodeBindings.EarthOrientationProduct.IersLeapSecondsList,
  );

  // 8. almanac split-JD
  const seasonsEvents: NodeBindings.SeasonEventJd[] = NodeBindings.seasonsJd(
    NodeBindings.AlmanacTimeScale.Tt,
    [2460676.5, 0],
    [2461041.5, 0],
    86400,
    1.0,
  );
  const seasonsSpkEvents: WebBindings.SeasonEventJd[] = WebBindings.seasonsSpkJd(
    webSpk,
    WebBindings.AlmanacTimeScale.Tdb,
    { jdWhole: 2460676.5, fraction: 0 },
    { jdWhole: 2461041.5, fraction: 0 },
    86400,
    1.0,
  );
  const moonEvents: NodeBindings.MoonPhaseEventJd[] = NodeBindings.moonPhasesJd(
    NodeBindings.AlmanacTimeScale.Tt,
    [2460676.5, 0],
    [2460706.5, 0],
    43200,
    1.0,
  );
  const moonAngle: number = NodeBindings.moonPhaseDegSpkJd(
    spk,
    NodeBindings.AlmanacTimeScale.Tdb,
    [2460676.5, 0],
  );
  const eclipseEvents: NodeBindings.EclipseEventJd[] = NodeBindings.lunarSolarEclipsesJd(
    NodeBindings.AlmanacTimeScale.Tt,
    [2460740.5, 0],
    [2460775.5, 0],
    3600,
    1.0,
  );

  // 9. tca catalog screening + SGP4 getters
  const gridMem: number = NodeBindings.defaultCatalogGridMemoryBytes();
  const tleOps: NodeBindings.OpsMode = tle.opsmode;
  const webTleOps: WebBindings.OpsMode = webTle.opsmode;
  const tleEpochJd: Float64Array = tle.epochJd;
  const satOps: NodeBindings.OpsMode = sat.opsmode;
  const webSatOps: WebBindings.OpsMode = webSat.opsmode;
  const satEpochJd: Float64Array = sat.epochJd;
  const tcaReport: NodeBindings.TcaCatalogScreeningReport = NodeBindings.screenTcaCatalog(
    [{ name: "ISS", tle }],
    { startUnixUs: 0n, endUnixUs: 3_600_000_000n },
    50,
    { maxGridMemoryBytes: gridMem },
  );

  // 10. Navigation records, SPP options, DopplerEarthRotation, SbasIonoVarianceModel
  nav.setSelectionPolicy(NodeBindings.BroadcastSelectionPolicy.RtklibNearestReference);
  nav.setBeidouSppSignals(NodeBindings.BeidouSppSignal.B1i, NodeBindings.BeidouSppSignal.B2i);
  const bdsFreq: number = NodeBindings.beidouSppSignalFrequencyHz(NodeBindings.BeidouSppSignal.B1i);
  using bdsEpoch = new NodeBindings.RtklibEpoch(0n, 0);
  const bdsIfCode: number | undefined = nav.beidouIonosphereFreeCodeAt("C06", bdsEpoch, 2e7, 2e7);
  const sbasRecs: NodeBindings.SbasRecordJs[] = NodeBindings.parseRinexSbasRecords(bytes);
  const navSto: NodeBindings.RinexSystemTimeOffset[] = navFile.systemTimeOffsets;
  const navEop: NodeBindings.RinexEarthOrientation[] = navFile.earthOrientations;
  const sppReq: NodeBindings.SppRequest = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    sbasIono: {
      iodi: 1,
      varianceModel: NodeBindings.SbasIonoVarianceModel.Do229,
      igps: [{ latDeg: 45, lonDeg: 6, verticalDelayM: 1.5, giveVarianceM2: 0.3, t0J2000S: -60 }],
    },
  };
  using solPlaced: NodeBindings.SppSolution = NodeBindings.solveSppWithPlacementPseudoranges(
    ephSource,
    sppReq,
    { pseudorangesM: { G01: 2e7 }, beidouIfBiasCorrected: false },
  );
  using solDopOpts: NodeBindings.SppDopplerSolution =
    NodeBindings.solveSppWithDopplerVelocityWithOptions(
      ephSource,
      sppReq,
      [{ satelliteId: "G01", dopplerHz: 0, carrierHz: 1_575_420_000 }],
      { earthRotation: NodeBindings.DopplerEarthRotation.RangeDerivative },
    );
  using sp3Placed: NodeBindings.SppSolution = sp3.solveSppWithPlacementPseudoranges(sppReq, {
    pseudorangesM: { G01: 2e7 },
  });
  using sbasGrid = new NodeBindings.SbasIonoGrid(
    [{ latDeg: 45, lonDeg: 6, verticalDelayM: 1.5, giveVarianceM2: 0.3, t0J2000S: -60 }],
    1,
    NodeBindings.SbasIonoVarianceModel.Do229,
  );
  const sppReqWithHandle: NodeBindings.SppNoPolicyRequest = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    sbasIono: sbasGrid,
  };
  void sppReqWithHandle;
  const sbasGridPlain: NodeBindings.SbasIonoGridPlain = sbasGrid.toPlain();
  const sbasGridIgps: NodeBindings.SbasIgpRecord[] = sbasGrid.igps;
  const sbasGridUnavail: NodeBindings.SbasUnavailableIgpRecord[] = sbasGrid.unavailableIgps;
  const sbasVar: number | undefined = sbasGrid.slantVarianceM2(rxGeo, 0.7, 1.0, 1_575_420_000, 0);
  const storeGrid: NodeBindings.SbasIonoGrid | undefined = sbasStore.ionoGridHandle("S20");
  const storeVarDo229: number | undefined = sbasStore.ionoSlantVarianceDo229M2(
    "S20",
    0.7,
    0.1,
    50,
    0.7,
    1.0,
    1_575_420_000,
  );

  // 11. ILS options and Relpos hydrostaticTroposphere
  const maxIter: number = NodeBindings.maxLambdaSearchIterations();
  const ilsRes: NodeBindings.IlsResult = NodeBindings.lambdaIlsSearchWithOptions(
    new Float64Array([1.1, 2.2]),
    [
      [1, 0],
      [0, 1],
    ],
    3.0,
    { iterationLimit: 100 },
  );
  const relposOpts: NodeBindings.RelposOptions = { hydrostaticTroposphere: false };

  // 12. EcksteinHechlerTerms
  using ehProp: NodeBindings.EcksteinHechlerPropagator =
    NodeBindings.EcksteinHechlerPropagator.newWithTerms(
      ehState,
      ehHarmonics,
      ehMeanOpts,
      NodeBindings.EcksteinHechlerTerms.Published,
    );
  const ehTerms: NodeBindings.EcksteinHechlerTerms = ehProp.terms;
  using ehMean: NodeBindings.MeanElements = NodeBindings.ecksteinHechlerMeanElementsWithTerms(
    ehState,
    ehHarmonics,
    ehMeanOpts,
    NodeBindings.EcksteinHechlerTerms.Orekit,
  );
  using ehOsc: NodeBindings.CircularElements =
    NodeBindings.ecksteinHechlerOsculatingElementsWithTerms(
      ehCirc,
      ehHarmonics,
      NodeBindings.EcksteinHechlerTerms.Published,
    );

  // 13. Linear least squares & TRF options
  const aMat = new Float64Array([1, 0, 0, 1]);
  const bVec = new Float64Array([1, 2]);
  const lb = new Float64Array([0, 0]);
  const ub = new Float64Array([5, 5]);
  using bvls: NodeBindings.BvlsResult = NodeBindings.lsqLinearBvls(aMat, bVec, 2, 2, lb, ub, {
    start: { kind: "parameters", values: lb },
  });
  const bvlsX: Float64Array = bvls.x;
  const bvlsStatus: NodeBindings.BvlsStatus = bvls.status;
  using nnlsRes: NodeBindings.NnlsResult = NodeBindings.nnls(aMat, bVec, 2, 2);
  using nnlsOptsRes: WebBindings.NnlsResult = WebBindings.nnlsWithOptions(aMat, bVec, 2, 2, {
    maxIter: 20,
    start: { kind: "activeMask", active: nnlsRes.activeMask },
  });
  using qpRes: NodeBindings.QpResult = NodeBindings.solveDenseQp(
    aMat,
    bVec,
    { matrix: new Float64Array([1, 1]), rhs: new Float64Array([1]) },
    null,
    lb,
    ub,
  );
  const qpStatus: NodeBindings.QpStatus = qpRes.status;
  const relaxedStatus: NodeBindings.QpStatus = NodeBindings.QpStatus.Relaxed;
  using trfRes: NodeBindings.LeastSquaresResult = NodeBindings.leastSquares({
    kind: "linear",
    a: [1, 0, 0, 1],
    b: [1, 2],
    m: 2,
    n: 2,
    x0: [0, 0],
    subproblem: NodeBindings.TrustRegionSubproblem.MinpackLmpar,
    diffStep: new Float64Array([1e-6, 1e-6]),
    diffStepScaling: NodeBindings.FiniteDiffScaling.FromXScale,
  });
  using trfDropRes: NodeBindings.LeastSquaresDropOneReport = NodeBindings.leastSquaresDropOne({
    kind: "linear",
    a: [1, 0, 0, 1, 1, 1],
    b: [1, 2, 3],
    m: 3,
    n: 2,
    x0: [0, 0],
    diffStep: new Float64Array([1e-6, 1e-6]),
  });

  return {
    ionexBatch,
    ionexBatchFn,
    webHMask,
    hAz,
    hEl,
    hSectors,
    hVerdict,
    nodataVals,
    customGrid,
    undulChecked,
    undulOrGap,
    orthoChecked,
    geoidRef,
    ellSphere,
    ellDir,
    ellInv,
    polyRes,
    polyHolesRes,
    polylineRes,
    polyTest,
    pmmPoles,
    pmmBias,
    pmmVel,
    pmmEnu,
    pmmDisp,
    pmmProp,
    pmmXform,
    nmeaMsgs,
    gnsLine,
    hdtLine,
    thsLine,
    rotLine,
    vtgLine,
    gstLine,
    propLine,
    semText,
    yumaText,
    erpVal,
    fargs,
    ut1r,
    ut1s,
    pmSample,
    c04,
    tsFromTables,
    webTsFromTables,
    gcrsToItrsPos,
    itrsToGcrsPos,
    temeStates,
    propCtx,
    eopFilename,
    eopUrl,
    eopRelpath,
    seasonsEvents,
    seasonsSpkEvents,
    moonEvents,
    moonAngle,
    eclipseEvents,
    tleOps,
    webTleOps,
    tleEpochJd,
    satOps,
    webSatOps,
    satEpochJd,
    tcaReport,
    bdsFreq,
    bdsIfCode,
    sbasRecs,
    navSto,
    navEop,
    solPlaced,
    solDopOpts,
    sp3Placed,
    sbasGridPlain,
    sbasGridIgps,
    sbasGridUnavail,
    sbasVar,
    storeGrid,
    storeVarDo229,
    maxIter,
    ilsRes,
    relposOpts,
    ehTerms,
    ehMean,
    ehOsc,
    bvlsX,
    bvlsStatus,
    nnlsOptsRes,
    qpStatus,
    relaxedStatus,
    trfRes,
    trfDropRes,
  };
}
void release470Contracts;

type _TcaEventFinderCause = Assert<
  Equal<
    Extract<NodeBindings.TcaErrorDetail, { kind: "eventFinder" }>["cause"],
    NodeBindings.EventFinderCause
  >
>;
type _TcaConjunctionCause = Assert<
  Equal<
    Extract<NodeBindings.TcaErrorDetail, { kind: "conjunction" }>["cause"],
    NodeBindings.ConjunctionErrorCause
  >
>;
type _AlmanacMalformedFieldCause = Assert<
  Equal<
    Extract<NodeBindings.AlmanacErrorDetail, { kind: "MALFORMED_FIELD" }>["cause"],
    NodeBindings.NmeaFieldError
  >
>;
type _ErpMalformedFieldCause = Assert<
  Equal<
    Extract<NodeBindings.ErpErrorDetail, { kind: "MALFORMED_FIELD" }>["cause"],
    NodeBindings.NmeaFieldError
  >
>;
type _WebTcaEventFinderCause = Assert<
  Equal<
    Extract<WebBindings.TcaErrorDetail, { kind: "eventFinder" }>["cause"],
    WebBindings.EventFinderCause
  >
>;
type _WebTcaConjunctionCause = Assert<
  Equal<
    Extract<WebBindings.TcaErrorDetail, { kind: "conjunction" }>["cause"],
    WebBindings.ConjunctionErrorCause
  >
>;
type _WebAlmanacMalformedFieldCause = Assert<
  Equal<
    Extract<WebBindings.AlmanacErrorDetail, { kind: "MALFORMED_FIELD" }>["cause"],
    WebBindings.NmeaFieldError
  >
>;
type _WebErpMalformedFieldCause = Assert<
  Equal<
    Extract<WebBindings.ErpErrorDetail, { kind: "MALFORMED_FIELD" }>["cause"],
    WebBindings.NmeaFieldError
  >
>;

export function optionContractDeclarations(
  ionex: NodeBindings.Ionex,
  ionexSel: NodeBindings.IonexSelection,
  sp3: NodeBindings.Sp3,
  drag: NodeBindings.DragForce,
  swTable: NodeBindings.SpaceWeatherTable,
  propCtx: NodeBindings.PropagationContext,
  biasSet: NodeBindings.BiasSet,
  state: NodeBindings.CartesianState,
) {
  // Single-query IONEX receiver heightM (optional trailing argument).
  const d1: number = ionex.slantDelay(40, 0, 0, 10, 0, 1575.42e6, 3000);
  const d2: number = NodeBindings.ionexSlantDelay(ionex, 40, 0, 0, 10, 0, 1575.42e6, 3000);
  const d3: number = ionexSel.slantDelay(40, 0, 0, 10, 0, 1575.42e6, 3000);
  const e1: NodeBindings.IonexSlantDelayEvaluation = ionex.slantDelayWithPolicy(
    40,
    0,
    0,
    10,
    0,
    1575.42e6,
    { coverage: "hold" },
    3000,
  );
  const e2: NodeBindings.IonexSlantDelayEvaluation = NodeBindings.ionexSlantDelayWithPolicy(
    ionex,
    40,
    0,
    0,
    10,
    0,
    1575.42e6,
    null,
    3000,
  );

  // EmissionMediaOptions full troposphere + ionosphere models.
  const emOpts: NodeBindings.EmissionMediaOptions = {
    carrierHz: 1575.42e6,
    minElevationRad: 0.1,
    troposphere: {
      met: { pressureHpa: 795, temperatureK: 275, relativeHumidity: 0.2 },
      mapping: { kind: "vmf1", ah: 0.00123, aw: 0.00055 },
    },
    ionosphere: { kind: "galileoNequickG", ai0: 63.7, ai1: 0.52, ai2: 0.001 },
  };
  const emBatch = sp3.emissionMediaBatch(
    ["G01"],
    new Float64Array([0]),
    new Float64Array([0, 0, 0]),
    emOpts,
  );
  const emIonex = sp3.emissionMediaBatchIonex(
    ionex,
    ["G01"],
    new Float64Array([0]),
    new Float64Array([0, 0, 0]),
    { ionosphere: { kind: "ionex", policy: { coverage: "hold" } } },
  );

  // DgnssSolveRequest with robust and qzssClock.
  const dgnssReq: NodeBindings.DgnssSolveRequest = {
    basePositionM: [0, 0, 0],
    baseObservations: [{ satelliteId: "G01", pseudorangeM: 2.2e7 }],
    roverObservations: [{ satelliteId: "G01", pseudorangeM: 2.2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    robust: { huberK: 1.345, scaleFloorM: 1.0, maxOuter: 40, outerTolM: 1e-4 },
    qzssClock: "separate",
  };
  const dgnssSol: NodeBindings.DgnssSolution = sp3.dgnssSolve(dgnssReq);

  // SppRequest & SppBatchOptions validation bounds.
  const sppReq: NodeBindings.SppRequest = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2.2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    minPlausibleRadiusM: 6_300_000,
    maxPlausibleRadiusM: 10_000_000,
    maxConvergedResidualRmsM: 5000,
    validation: { maxPlausibleRadiusM: 10_000_000 },
  };
  const sppBatchOpts: NodeBindings.SppBatchOptions = {
    maxPlausibleRadiusM: 10_000_000,
    minPlausibleRadiusM: 6_300_000,
    maxConvergedResidualRmsM: 5000,
    validation: { maxPdop: 20 },
  };

  // Troposphere ZWD & VMF1 models.
  const met = { pressureHpa: 1013.25, temperatureK: 288.15, relativeHumidity: 0.5 };
  const tz: NodeBindings.ZenithDelay = NodeBindings.tropoZenithDelay(45, 1500, met, {
    kind: "zwdAltitudeScaled",
    profile: {
      altitudeClamp: { minM: -200, maxM: 8000 },
      seaLevelZenithWetDelayM: 0.3,
      wetScaleHeightM: 2200,
    },
  });
  const tm: NodeBindings.MappingFactors = NodeBindings.tropoMappingFactors(
    5,
    45,
    500,
    2459242.5,
    0,
    {
      kind: "vmf1",
      ah: 0.00123,
      aw: 0.00055,
    },
  );
  const zwdWet: number = NodeBindings.zwdZenithWetDelay(1500, { seaLevelZenithWetDelayM: 0.3 });
  const zwdXyz: number = NodeBindings.tropoZwdDelayXyz([2e7, 0, 0], [6.37e6, 0, 0], {
    epoch: { dayOfYear: 180, unixNanos: 0n },
    profile: { wetScaleHeightM: 2200 },
  });

  // CovariancePropagationRequest method & integrationSelector.
  const covReq: NodeBindings.CovariancePropagationRequest = {
    epochS: 0,
    positionKm: [7000, 0, 0],
    velocityKmS: [0, 7.5, 0],
    covariance: new Float64Array(36),
    timesS: [0, 60],
    integrator: "dp54",
    method: NodeBindings.IntegrationMethod.DormandPrince853,
  };
  const covRes = NodeBindings.propagateCovariance(covReq);

  // NumericalDecayRequest muKm3S2 & integratorOptions.
  const decayReq: NodeBindings.NumericalDecayRequest = {
    epochS: 0,
    positionKm: [6478, 0, 0],
    velocityKmS: [0, 7.85, 0],
    muKm3S2: 398600.0,
    integrator: "dp54",
    integratorOptions: { relTol: 1e-10, initialStepS: 5.0 },
  };
  const decayRes: NodeBindings.NumericalDecayEstimate = NodeBindings.estimateDecayWithContext(
    drag,
    decayReq,
    propCtx,
  );

  // OrbitFitOptions spaceWeather & propagationContext.
  const fitOpts: NodeBindings.OrbitFitOptions = {
    spaceWeather: { table: swTable, policy: "lenient" },
    propagationContext: propCtx,
  };
  const fitOptsHandle: NodeBindings.OrbitFitOptions = {
    spaceWeather: swTable,
    propagationContext: propCtx,
  };

  // SP3 ContinuityOptions explicitMaxSpeedMS.
  const contRep = sp3.checkContinuity({ explicitMaxSpeedMS: 1500 }, null);
  const contVerd = sp3.continuityVerdict(0, 900, { explicitMaxSpeedMS: 1500 }, null);
  const mergeOpts: NodeBindings.Sp3MergeOptions = {
    verifyContinuity: { explicitMaxSpeedMS: 1500, residualToleranceM: null },
  };

  // PPP codeBias options and PppCorrectionLookup codeBiasEnabled.
  const pppCodeBiasOpt: NodeBindings.PppCodeBiasOption = {
    biasSet,
    usedObservablesDefault: [{ system: "gps", obs1: "C1C", obs2: "C2W" }],
  };
  const pppOptWithCb: NodeBindings.PppCorrectionOptions = {
    solidEarthTide: true,
    codeBias: pppCodeBiasOpt,
  };
  const pppLookup1: NodeBindings.PppCorrectionLookup = NodeBindings.buildPppLookup(
    sp3,
    [],
    new Float64Array(3),
    pppOptWithCb,
  );
  const pppLookup2: NodeBindings.PppCorrectionLookup = NodeBindings.buildPppLookupWithValidity(
    sp3,
    [],
    new Float64Array(3),
    pppOptWithCb,
    "permissive",
  );
  const pppLookup3: NodeBindings.PppCorrectionLookup = NodeBindings.buildPppLookupWithCodeBias(
    sp3,
    [],
    new Float64Array(3),
    {},
    biasSet,
    { usedObservablesDefault: [{ system: "gps", obs1: "C1C", obs2: "C2W" }] },
  );
  const pppLookup4: NodeBindings.PppCorrectionLookup =
    NodeBindings.buildPppLookupWithValidityAndCodeBias(
      sp3,
      [],
      new Float64Array(3),
      null,
      biasSet,
      {},
      "strict",
    );
  const pppCorr = NodeBindings.pppCorrections(sp3, [], new Float64Array(3), pppOptWithCb);
  const pppLookup5: NodeBindings.PppCorrectionLookup =
    NodeBindings.PppCorrectionLookup.fromCorrections(pppCorr, { codeBiasEnabled: true });

  // SpaceWeatherSourceInput across OrbitParameterFitOptions, StatePropagator, propagateStateWithSpaceWeather.
  const swSource: NodeBindings.SpaceWeatherSourceInput = { table: swTable, policy: "lenient" };
  const paramFitOpts = new NodeBindings.OrbitParameterFitOptions({ spaceWeather: swSource });
  paramFitOpts.setSpaceWeather(swTable, "lenient");
  paramFitOpts.setSpaceWeather({ f107: 220, f107a: 200, ap: 80 });
  const stateProp = new NodeBindings.StatePropagator(state, { spaceWeather: swSource });
  stateProp.setSpaceWeather(swTable, { requireGeomagnetic: false });
  stateProp.setSpaceWeather({ f107: 220, f107a: 200, ap: 80 });
  const swEph: NodeBindings.Ephemeris = NodeBindings.propagateStateWithSpaceWeather(
    {
      epochS: 0,
      positionKm: [6678, 0, 0],
      velocityKmS: [0, 7.7, 0],
      timesS: [0, 60],
    },
    swTable,
    propCtx,
    "lenient",
  );
  const swEphObj: NodeBindings.Ephemeris = NodeBindings.propagateStateWithSpaceWeather(
    {
      epochS: 0,
      positionKm: [6678, 0, 0],
      velocityKmS: [0, 7.7, 0],
      timesS: [0, 60],
    },
    swSource,
    propCtx,
  );

  return {
    d1,
    d2,
    d3,
    e1,
    e2,
    emBatch,
    emIonex,
    dgnssSol,
    sppReq,
    sppBatchOpts,
    tz,
    tm,
    zwdWet,
    zwdXyz,
    covRes,
    decayRes,
    fitOpts,
    fitOptsHandle,
    contRep,
    contVerd,
    mergeOpts,
    pppLookup1,
    pppLookup2,
    pppLookup3,
    pppLookup4,
    pppLookup5,
    paramFitOpts,
    stateProp,
    swEph,
    swEphObj,
  };
}
void optionContractDeclarations;

function v470PassTimeBodyNavDeclarations(
  tle: NodeBindings.Tle,
  sat: NodeBindings.Sgp4Satellite,
  fleet: NodeBindings.Constellation,
  station: NodeBindings.GroundStation,
  instant: NodeBindings.ClockInstant,
  rtkEpoch: NodeBindings.RtklibEpoch,
  ionex: NodeBindings.Ionex,
  ionexSel: NodeBindings.IonexSelection,
  sp3: NodeBindings.Sp3,
  nav: NodeBindings.BroadcastEphemeris,
  spk: NodeBindings.Spk,
  spkKernels: NodeBindings.SpkKernels,
  pck: NodeBindings.BinaryPck,
  pckKernels: NodeBindings.BinaryPckKernels,
  conj: NodeBindings.TcaCandidate,
  modernRec: NodeBindings.ModernBroadcastRecord,
  navFile: NodeBindings.RinexNavFile,
  webSp3: WebBindings.Sp3,
  webIonex: WebBindings.Ionex,
  webSpk: WebBindings.Spk,
) {
  // Exact passes, look angles at instants, RTKLIB-epoch atmosphere
  const exactPasses: NodeBindings.ExactSatellitePass[] = tle.findExactPasses(station, 0n, 1000n);
  const satPasses: NodeBindings.SatellitePass[] = sat.findPasses(station, 0n, 1000n);
  const satPassesVal: NodeBindings.Ut1Validated<NodeBindings.SatellitePass[]> =
    sat.findPassesWithValidity(station, 0n, 1000n, 10, 60, 0, "permissive");
  const exactPassesSat: NodeBindings.ExactSatellitePass[] = sat.findExactPasses(station, 0n, 1000n);
  const exactPassesSatVal: NodeBindings.Ut1Validated<NodeBindings.ExactSatellitePass[]> =
    sat.findExactPassesWithValidity(station, 0n, 1000n, 10, 60, 0, "permissive");
  const fleetExact: NodeBindings.FleetExactPass[] = fleet.exactPasses(station, 0n, 1000n);
  const singleLook: NodeBindings.LookAngle = tle.lookAngleAtInstant(station, instant);
  const arcLook: NodeBindings.LookAngles = tle.lookAngleArcAtInstants(station, [instant]);
  const satArcLook: NodeBindings.LookAngles = sat.lookAngleArcAtInstants(station, [instant]);
  const fleetArcs: NodeBindings.LookAngles[] = fleet.lookAngleArcsAtInstants(station, [instant]);
  const batchLook = NodeBindings.lookAngleBatchAtInstants([tle], station, [instant]);
  const utcEp: NodeBindings.RtklibEpoch | undefined = NodeBindings.passInstantToUtcEpoch(instant);
  const tMap: NodeBindings.MappingFactors = NodeBindings.tropoMappingFactorsAtRtklibEpoch(
    25,
    37,
    100,
    rtkEpoch,
    { kind: "vmf1", ah: 0.001, aw: 0.0005 },
  );
  const tSlant: number = NodeBindings.tropoSlantDelayAtRtklibEpoch(
    25,
    37,
    -122,
    100,
    { pressureHpa: 1013, temperatureK: 288, relativeHumidity: 0.5 },
    rtkEpoch,
  );
  const iDelay: number = ionex.slantDelayAtRtklibEpoch(40, 10, 135, 25, rtkEpoch, 1575.42e6, 3000);
  const iEval = ionex.slantDelayWithPolicyAtRtklibEpoch(
    40,
    10,
    135,
    25,
    rtkEpoch,
    1575.42e6,
    { coverage: "hold" },
    3000,
  );
  const iSelDelay: number = ionexSel.slantDelayAtRtklibEpoch(
    40,
    10,
    135,
    25,
    rtkEpoch,
    1575.42e6,
    3000,
  );

  // Split-TT TimeScales, TEME->GCRS matrix & covariance, tcaCollisionProbability
  const tsTt: NodeBindings.TimeScales = NodeBindings.TimeScales.fromTtSplit(2460000.5, 0.25);
  const tsTtVal = NodeBindings.TimeScales.fromTtSplitValidated(2460000.5, 0.25, "permissive");
  const rotM: Float64Array = tsTt.temeToGcrsMatrix();
  const rotTop: Float64Array = NodeBindings.temeToGcrsMatrix(tsTt);
  const covGcrs: Float64Array = NodeBindings.temeToGcrsPositionCovariance(
    new Float64Array(9),
    2460000.5,
    0.25,
  );
  const tcaPc: NodeBindings.TcaConjunction = NodeBindings.tcaCollisionProbability(conj, {
    hardBodyRadiusKm: 0.02,
    method: "alfano_2005",
    primaryCovarianceKm2: covGcrs,
  });

  // ISO 8601, GPS coord, MJD split, CCSDS CDS & CUC
  const parsedIso: NodeBindings.ClockInstant = NodeBindings.parseIso8601(
    "2026-01-01T00:00:00Z",
    NodeBindings.TimeScale.Utc,
  );
  const isoStr: string = NodeBindings.formatIso8601WithOptions(parsedIso, {
    dateFormat: NodeBindings.Iso8601DateFormat.Ordinal,
    separator: NodeBindings.Iso8601Separator.Space,
    utcSuffix: NodeBindings.Iso8601UtcSuffix.None,
    precision: 6,
  });
  const gpsSec: NodeBindings.GpsCoordSeconds = parsedIso.gpsCoordSecondsSplit();
  const gpsDays: NodeBindings.GpsCoordDays = parsedIso.gpsCoordDays();
  const mjd: NodeBindings.ModifiedJulianDateSplit = parsedIso.mjdSplit();
  const cdsPf = new NodeBindings.CcsdsCdsPField(
    false,
    NodeBindings.CdsDayWidth.Bits24,
    NodeBindings.CdsSubmillisResolution.Picoseconds,
  );
  const cdsDec: NodeBindings.CcsdsCdsTime = NodeBindings.decodeCcsdsCds(new Uint8Array(12), cdsPf);
  const cucPf = new NodeBindings.CcsdsCucPField(true, 5, 4, 2);
  const cucDec: NodeBindings.CcsdsCucTime = NodeBindings.decodeCcsdsCuc(new Uint8Array(9), cucPf, {
    scale: NodeBindings.TimeScale.Gpst,
    epochMjd: 44244,
  });

  // Batch predictions & media predictions (both NodeBindings and WebBindings)
  const pbNode: NodeBindings.PredictBatch = NodeBindings.predictBatch(
    sp3,
    ["G01"],
    new Float64Array(3),
    new Float64Array(1),
    { lightTime: true, sagnac: true },
  );
  const pmNode: NodeBindings.MediaPredictedObservables = NodeBindings.predictWithMedia(
    nav,
    "G01",
    new Float64Array(3),
    0,
    { troposphere: true, ionosphere: { kind: "ionex", ionex, policy: { coverage: "hold" } } },
  );
  const pbmNode: NodeBindings.PredictMediaBatch = NodeBindings.predictBatchWithMedia(
    sp3,
    ["G01"],
    new Float64Array(3),
    new Float64Array(1),
    {
      media: {
        troposphere: false,
        ionosphere: { kind: "galileoNequickG", ai0: 60, ai1: 0, ai2: 0 },
      },
    },
  );
  const pmWeb: WebBindings.MediaPredictedObservables = WebBindings.predictWithMedia(
    webSp3,
    "G01",
    new Float64Array(3),
    0,
    { ionosphere: webIonex },
  );
  const dtedEntry: NodeBindings.DtedTileListEntryInput = { latIndex: 0, lonIndex: 0, path: "tile" };

  // Body-fixed frames, PCK, Moon PA/ME, ellipsoid, surface observers
  const iauOrient: NodeBindings.BodyOrientation = NodeBindings.iauOrientation(
    NodeBindings.IauBody.Mars,
    0,
  );
  const moonMe: NodeBindings.BodyOrientation = NodeBindings.moonMeOrientationFromPck(
    pck,
    NodeBindings.MoonFrameSeries.De440,
    0,
  );
  const moonMePool: NodeBindings.BodyOrientation = NodeBindings.moonMeOrientationFromKernels(
    pckKernels,
    NodeBindings.MoonFrameSeries.De440,
    0,
  );
  const ell: NodeBindings.BodyEllipsoid = NodeBindings.BodyEllipsoid.fromIauBody(
    NodeBindings.IauBody.Moon,
  );
  const obs = NodeBindings.BodySurfaceObserver.fromPlanetographic(
    NodeBindings.BodyFixedFrame.moonMe(NodeBindings.MoonFrameSeries.De440),
    ell,
    NodeBindings.PlanetographicPosition.fromDegrees(
      23.5,
      0.7,
      0,
      NodeBindings.PositiveLongitudeSense.East,
    ),
  );
  const bodyObsNode: NodeBindings.BodySurfaceObservation = NodeBindings.observeFromBodySurface(
    obs,
    moonMe,
    { kind: "spkKernels", kernels: spkKernels, naifId: 10 },
    { lightTime: true, deflection: true, aberration: true },
  );
  const webObs = WebBindings.BodySurfaceObserver.fromPlanetographic(
    WebBindings.BodyFixedFrame.moonMe(WebBindings.MoonFrameSeries.De440),
    WebBindings.BodyEllipsoid.fromIauBody(WebBindings.IauBody.Moon),
    WebBindings.PlanetographicPosition.fromDegrees(
      23.5,
      0.7,
      0,
      WebBindings.PositiveLongitudeSense.East,
    ),
  );
  const bodyObsWeb: WebBindings.BodySurfaceObservation = WebBindings.observeFromBodySurface(
    webObs,
    WebBindings.iauOrientation(WebBindings.IauBody.Moon, 0),
    { kind: "spk", kernel: webSpk, naifId: 10 },
  );
  void spk;

  // Modern RINEX 4 navigation (BeiDou-3 CNAV & NavIC L1)
  const modernMsg: NodeBindings.ModernNavMessage | undefined =
    NodeBindings.modernNavMessageFromRinex(NodeBindings.GnssSystem.BeiDou, "CNV1");
  nav.setMessagePreference(NodeBindings.NavMessagePreference.PreferModern);
  nav.setBeidouSppSignals(
    NodeBindings.BeidouSppSignal.B1cPilot,
    NodeBindings.BeidouSppSignal.B2aPilot,
  );
  nav.extendModernRecords([modernRec]);
  const modernList: NodeBindings.ModernBroadcastRecord[] = navFile.modernEphemerides();
  const modernFile: NodeBindings.RinexNavFile = NodeBindings.RinexNavFile.fromModernEphemerides([
    modernRec,
  ]);
  const modernEval: NodeBindings.ModernBroadcastEvaluation = modernRec.evaluate(0, 0);
  const missingDelayErr: NodeBindings.CoreErrorDetail = {
    kind: "MISSING_BROADCAST_GROUP_DELAY",
    message: "missing",
  };

  return {
    exactPasses,
    satPasses,
    satPassesVal,
    exactPassesSat,
    exactPassesSatVal,
    fleetExact,
    singleLook,
    arcLook,
    satArcLook,
    fleetArcs,
    batchLook,
    utcEp,
    tMap,
    tSlant,
    iDelay,
    iEval,
    iSelDelay,
    tsTtVal,
    rotM,
    rotTop,
    tcaPc,
    isoStr,
    gpsSec,
    gpsDays,
    mjd,
    cdsDec,
    cucDec,
    pbNode,
    pmNode,
    pbmNode,
    pmWeb,
    dtedEntry,
    iauOrient,
    moonMePool,
    bodyObsNode,
    bodyObsWeb,
    modernMsg,
    modernList,
    modernFile,
    modernEval,
    missingDelayErr,
  };
}
void v470PassTimeBodyNavDeclarations;

type _ExactPassNotAny = Assert<Equal<IsAny<NodeBindings.ExactSatellitePass>, false>>;
type _MediaPredNotAny = Assert<Equal<IsAny<NodeBindings.MediaPredictedObservables>, false>>;
type _BodyObsNotAny = Assert<Equal<IsAny<NodeBindings.BodySurfaceObservation>, false>>;
type _ModernRecNotAny = Assert<Equal<IsAny<NodeBindings.ModernBroadcastRecord>, false>>;
type _IsoErrorDetailNotAny = Assert<Equal<IsAny<NodeBindings.Iso8601ErrorDetail>, false>>;
type _CcsdsErrorDetailNotAny = Assert<Equal<IsAny<NodeBindings.CcsdsTimeErrorDetail>, false>>;
type _BodyFrameErrorDetailNotAny = Assert<Equal<IsAny<NodeBindings.BodyFrameErrorDetail>, false>>;
type _PckErrorDetailNotAny = Assert<Equal<IsAny<NodeBindings.PckErrorDetail>, false>>;
type _BodyObserveErrorDetailNotAny = Assert<
  Equal<IsAny<NodeBindings.BodyObserveErrorDetail>, false>
>;

const nequickGRay: WebBindings.NequickGEval = {
  ai0: 63.7,
  ai1: 0,
  ai2: 0,
  month: 6,
  utcHours: 12,
  stationLonDeg: 0,
  stationLatDeg: 40,
  stationHeightM: 0,
  satelliteLonDeg: 10,
  satelliteLatDeg: 50,
  satelliteHeightM: 20_200_000,
  nequickGArithmetic: "fast",
};
void NodeBindings.nequickGStecTecu(nequickGRay);
void NodeBindings.nequickGDelayM({ ...nequickGRay, nequickGArithmetic: "exact" }, 1575.42e6);
type _nequickGArithmetic = Assert<Equal<NodeBindings.NequickGArithmetic, "exact" | "fast">>;
type _nequickGArithmeticOnRequests = Assert<
  Equal<
    [
      NodeBindings.SppRequest["nequickGArithmetic"],
      NodeBindings.SppInputRequest["nequickGArithmetic"],
      NodeBindings.SppNoPolicyRequest["nequickGArithmetic"],
      NodeBindings.FdeRequest["nequickGArithmetic"],
      NodeBindings.StaticSolveOptions["nequickGArithmetic"],
      NodeBindings.SppBatchOptions["nequickGArithmetic"],
      NodeBindings.RinexSppSolveOptions["nequickGArithmetic"],
      NodeBindings.RinexSppOptions["nequickGArithmetic"],
    ],
    [
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
      WebBindings.NequickGArithmetic | null | undefined,
    ]
  >
>;
// @ts-expect-error an unknown arithmetic
const nequickGUnknown: NodeBindings.StaticSolveOptions = { nequickGArithmetic: "double" };
void nequickGUnknown;
type _typedCalls = Assert<
  Equal<
    [
      ReturnType<typeof NodeBindings.iauBodyAll>,
      Parameters<typeof WebBindings.tropoSlantDelayAtRtklibEpoch>[4],
    ],
    [NodeBindings.IauBody[], WebBindings.SurfaceMetInput]
  >
>;
// @ts-expect-error a misspelled name
void NodeBindings.nequickGStecTecu({ ...nequickGRay, nequickgArithmetic: "fast" });
type _nequickGCalls = Assert<
  Equal<
    [
      Parameters<typeof NodeBindings.nequickGStecTecu>,
      Parameters<typeof WebBindings.nequickGDelayM>,
    ],
    [[ray: WebBindings.NequickGEval], [ray: NodeBindings.NequickGEval, frequency_hz: number]]
  >
>;
// @ts-expect-error DGNSS does not evaluate NeQuick-G
type _dgnssNequickG = NodeBindings.DgnssSolveRequest["nequickGArithmetic"];

function v470GapFitRefusal(error: NodeBindings.SatelliteEventError) {
  if (error.detail.kind === "GAP_FIT_OPTIONS") {
    const cause: NodeBindings.OrbitFitOptionsErrorDetail = error.detail.cause;
    if (cause.kind === "UT1_VALIDITY_MISMATCH") {
      const mode: "strict" | "permissive" = cause.providerMode;
      void mode;
    }
    // @ts-expect-error refused options belong to no satellite
    void cause.satellite;
  }
}
void v470GapFitRefusal;

function v470GapFitAndAtmosphereDeclarations(
  sp3: NodeBindings.Sp3,
  sw: NodeBindings.SpaceWeatherTable,
  ctx: NodeBindings.PropagationContext,
  gt: NodeBindings.GeometryQualityThresholds,
) {
  using rep = NodeBindings.sp3OrbitEvents([sp3], {
    gapFit: {
      fit: {
        estimator: NodeBindings.OrbitFitEstimator.Auto,
        forceModel: "earthPhaseA",
        integrator: "dp54",
        integratorOptions: {
          method: NodeBindings.IntegrationMethod.DormandPrince54,
        },
        solverOptions: { maxNfev: 100 },
        linearSolve: "nalgebraLu",
        geometryThresholds: gt,
        minLedgerSamples: 3,
        spaceWeather: { table: sw, policy: "lenient" },
        propagationContext: ctx,
      },
    },
  });
  using dens: NodeBindings.AtmosphereDensity = NodeBindings.atmosphereDensity(
    40,
    -75,
    400,
    2024,
    172,
    43200,
    150,
    150,
    4,
  );
  const histories: Parameters<typeof NodeBindings.atmosphereDensity>[9][] = [
    sw.apArrayAt(0),
    sw.apHistoryAt(0),
    [4, 4, 4, 4, 4, 4, 4],
    null,
    undefined,
  ];
  // @ts-expect-error A daily index is not a 3-hour history.
  NodeBindings.atmosphereDensity(40, -75, 400, 2024, 172, 43200, 150, 150, 4, 4);
  // @ts-expect-error The history holds numbers.
  WebBindings.atmosphereDensity(40, -75, 400, 2024, 172, 43200, 150, 150, 4, ["4"]);
  return { rep, dens, histories };
}
void v470GapFitAndAtmosphereDeclarations;

// Requests in a variable without an annotation, whose arrays and strings
// TypeScript widens.
export function inferredSppRequests(
  sp3: NodeBindings.Sp3,
  nav: NodeBindings.BroadcastEphemeris,
  epoch: NodeBindings.ExactEpoch,
  sbas: NodeBindings.SbasCorrectionStore,
  ssr: NodeBindings.SsrCorrectionStore,
) {
  const inferred = {
    observations: [{ satelliteId: "G01", pseudorangeM: 2e7 }],
    tRxJ2000S: 0,
    tRxSecondOfDayS: 0,
    dayOfYear: 1,
    initialGuess: [0, 0, 0, 0],
    klobuchar: { alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] },
    galileoNequick: [0, 0, 0],
  };
  NodeBindings.solveWithExactEpoch(sp3, inferred, epoch);
  NodeBindings.solveSppWithSsrExactEpoch(nav, ssr, inferred, epoch, true, null);
  NodeBindings.solveWithFallback([], nav, inferred);
  NodeBindings.solveSppSbas(nav, sbas, "S29", inferred);
  sp3.solveSppWithDopplerVelocity(inferred, [
    { satelliteId: "G01", dopplerHz: 0, carrierHz: 1575.42e6 },
  ]);
  // Every SppRequest is accepted too.
  const annotated: NodeBindings.SppRequest = {
    ...inferred,
    initialGuess: [0, 0, 0, 0],
    klobuchar: { alpha: [0, 0, 0, 0], beta: [0, 0, 0, 0] },
    galileoNequick: [0, 0, 0],
  };
  NodeBindings.solveWithExactEpoch(sp3, annotated, epoch);
  const widened = { ...inferred, troposphereModel: "rtklib" };
  // @ts-expect-error A model is one of the names of TroposphereModel.
  NodeBindings.solveWithExactEpoch(sp3, widened, epoch);
}

export function useWebObjectParameters(
  sp3: WebBindings.Sp3,
  obs: WebBindings.RinexObs,
  sbas: WebBindings.SbasCorrectionStore,
): void {
  new WebBindings.NtripClientMachine({ host: "caster.example", port: null, version: "rev2" });
  // @ts-expect-error The property is `mountpoint`.
  new WebBindings.NtripClientMachine({ host: "caster.example", mountPoint: "MOUNT" });
  // @ts-expect-error A version is "rev1" or "rev2".
  new WebBindings.NtripClientMachine({ host: "caster.example", version: "2.0" });

  const initialState: WebBindings.FusionInitialState = {
    tJ2000S: 0,
    positionEcefM: [6_378_137, 0, 0],
    velocityEcefMps: Float64Array.of(0, 0, 0),
    attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
  };
  const filter = new WebBindings.GnssInsFilter({
    initialState,
    covarianceDiagonal: new Float64Array(15),
    imuSpec: "tactical",
    loose: { updateOptions: { innovationGate: { thresholdSigma: 5, minRows: 3 } } },
  });
  // @ts-expect-error The property is `filterKind`.
  new WebBindings.GnssInsFilter({ initialState, covarianceDiagonal: [], filterkind: "ukf" });
  filter.propagate({
    tJ2000S: 1,
    specificForceMps2: [0, 0, 9.8],
    angularRateRps: Float64Array.of(0, 0, 0),
  });
  // @ts-expect-error An increment also states `dtS`.
  filter.propagate({
    kind: "increment",
    tJ2000S: 1,
    deltaVelocityMps: [0, 0, 0],
    deltaThetaRad: [0, 0, 0],
  });
  const update = filter.updateLoose({
    tJ2000S: 1,
    positionEcefM: [6_378_137, 0, 0],
    covariance: [
      [1, 0, 0],
      [0, 1, 0],
      [0, 0, 1],
    ],
    satellitesUsed: 8,
  });
  const rows: number = update.ekf.acceptedRows;
  // @ts-expect-error The property is `rejectedRows`.
  void update.ekf.rejectedrows;
  void rows;

  WebBindings.siderealFilter([1, 2, 3], 86_164, { templateMethod: { method: "ewma", alpha: 0.2 } });
  // @ts-expect-error The property is `sampleIntervalS`.
  WebBindings.siderealFilter([1, 2, 3], 86_164, { sampleInterval: 30 });
  WebBindings.selectSp3([sp3], 0, { maxStalenessDays: 1 });
  // @ts-expect-error The property is `maxStalenessDays`.
  WebBindings.selectSp3([sp3], 0, { maxStalenessdays: 1 });

  const gap = WebBindings.observationQc(obs).dataGaps[0];
  const missing: number | undefined = gap?.missingEpochs;
  void missing;

  const { message } = WebBindings.decodeSbasMessage(new Uint8Array(29), "body226");
  if (message.kind === "fastCorrections") {
    const corrections: number[] = message.prc;
    void corrections;
  }
  // @ts-expect-error The payload is a union on `kind`.
  void message.prc;
  const grid: WebBindings.SbasIonoGridPlain | null = sbas.ionoGrid("S29");
  void grid;
}

export function useNodeObjectParameters(
  sp3: NodeBindings.Sp3,
  obs: NodeBindings.RinexObs,
  sbas: NodeBindings.SbasCorrectionStore,
): void {
  new NodeBindings.NtripClientMachine({ host: "caster.example", port: null, version: "rev2" });
  // @ts-expect-error The property is `mountpoint`.
  new NodeBindings.NtripClientMachine({ host: "caster.example", mountPoint: "MOUNT" });
  // @ts-expect-error A version is "rev1" or "rev2".
  new NodeBindings.NtripClientMachine({ host: "caster.example", version: "2.0" });

  const initialState: NodeBindings.FusionInitialState = {
    tJ2000S: 0,
    positionEcefM: [6_378_137, 0, 0],
    velocityEcefMps: Float64Array.of(0, 0, 0),
    attitudeBodyToEcef: [1, 0, 0, 0, 1, 0, 0, 0, 1],
  };
  const filter = new NodeBindings.GnssInsFilter({
    initialState,
    covarianceDiagonal: new Float64Array(15),
    imuSpec: "tactical",
    loose: { updateOptions: { innovationGate: { thresholdSigma: 5, minRows: 3 } } },
  });
  // @ts-expect-error The property is `filterKind`.
  new NodeBindings.GnssInsFilter({ initialState, covarianceDiagonal: [], filterkind: "ukf" });
  filter.propagate({
    tJ2000S: 1,
    specificForceMps2: [0, 0, 9.8],
    angularRateRps: Float64Array.of(0, 0, 0),
  });
  // @ts-expect-error An increment also states `dtS`.
  filter.propagate({
    kind: "increment",
    tJ2000S: 1,
    deltaVelocityMps: [0, 0, 0],
    deltaThetaRad: [0, 0, 0],
  });
  const update = filter.updateLoose({
    tJ2000S: 1,
    positionEcefM: [6_378_137, 0, 0],
    covariance: [
      [1, 0, 0],
      [0, 1, 0],
      [0, 0, 1],
    ],
    satellitesUsed: 8,
  });
  const rows: number = update.ekf.acceptedRows;
  // @ts-expect-error The property is `rejectedRows`.
  void update.ekf.rejectedrows;
  void rows;

  NodeBindings.siderealFilter([1, 2, 3], 86_164, {
    templateMethod: { method: "ewma", alpha: 0.2 },
  });
  // @ts-expect-error The property is `sampleIntervalS`.
  NodeBindings.siderealFilter([1, 2, 3], 86_164, { sampleInterval: 30 });
  NodeBindings.selectSp3([sp3], 0, { maxStalenessDays: 1 });
  // @ts-expect-error The property is `maxStalenessDays`.
  NodeBindings.selectSp3([sp3], 0, { maxStalenessdays: 1 });

  const gap = NodeBindings.observationQc(obs).dataGaps[0];
  const missing: number | undefined = gap?.missingEpochs;
  void missing;

  const { message } = NodeBindings.decodeSbasMessage(new Uint8Array(29), "body226");
  if (message.kind === "fastCorrections") {
    const corrections: number[] = message.prc;
    void corrections;
  }
  // @ts-expect-error The payload is a union on `kind`.
  void message.prc;
  const grid: NodeBindings.SbasIonoGridPlain | null = sbas.ionoGrid("S29");
  void grid;
}

// `null` counts as not stated in the options and records that a function takes.
{
  type TakesNull<T, K extends keyof T> = null extends T[K] ? true : false;
  type _InputsTakeNull = Assert<
    Equal<
      [
        TakesNull<NodeBindings.NumericalDecayRequest, "integrator">,
        TakesNull<NodeBindings.RtkFixedSolveOptions, "ratioThreshold">,
        TakesNull<NodeBindings.RtkRinexArcOptions, "maxEpochs">,
        TakesNull<NodeBindings.PredictOptions, "sagnac">,
        TakesNull<NodeBindings.PppFloatConfig, "weights">,
        TakesNull<NodeBindings.PppWeights, "codeSigmaM">,
        TakesNull<NodeBindings.UkfUpdateOptions, "transform">,
        TakesNull<NodeBindings.PppDualFrequencyObservation, "lli1">,
        TakesNull<NodeBindings.SourceSensor, "propagationSpeedMS">,
        TakesNull<NodeBindings.SppRequest, "met">,
        TakesNull<NodeBindings.CdmOdParametersInput, "comments">,
        TakesNull<NodeBindings.HasMt1MessageInput, "paddingBits">,
        TakesNull<NodeBindings.Sp3PreciseEphemerisStateSampleInput, "clockEvent">,
      ],
      [true, true, true, true, true, true, true, true, true, true, true, true, true]
    >
  >;
  // A result states exact types: a property that is never `null` is not declared as such.
  type _ResultsAreExact = Assert<
    Equal<
      [
        ReturnType<typeof NodeBindings.imuSpecPreset>["accelScaleInstabPpm"],
        ReturnType<typeof NodeBindings.araimLpv200Allocation>["pEmt"],
        ReturnType<typeof NodeBindings.broadcastFitOptionsForMessage>["maxNfev"],
        ReturnType<typeof NodeBindings.RtklibRelpos.defaultOptions>["maxOutage"],
        ReturnType<typeof NodeBindings.orbitFitOptionsTrustRegion>["minLedgerSamples"],
        NodeBindings.InertialNavState["accelBiasMps2"],
        NodeBindings.HasMt1Message["paddingBits"],
        NodeBindings.OmmSpacecraft["comments"],
      ],
      [
        number | undefined,
        number,
        number,
        number,
        number,
        [number, number, number],
        boolean[] | undefined,
        string[] | undefined,
      ]
    >
  >;
}

declare const sp3Product: NodeBindings.Sp3;
declare const obsFile: NodeBindings.RinexObs;
declare const cdm: NodeBindings.CdmObject;
declare const omm: NodeBindings.Omm;
declare const dualArcEpochs: NodeBindings.RtkDualFrequencyArcEpoch[];
declare const wideLaneArcConfig: NodeBindings.RtkWideLaneArcConfig;
declare const ionosphereFreeArcConfig: NodeBindings.RtkIonosphereFreeArcConfig;
declare const arcConfig: NodeBindings.RtkArcConfig;
declare const arcStationM: Float64Array;
{
  // What the package returns can be passed on.
  const od: NodeBindings.CdmOdParametersInput = cdm.odParameters;
  const comments: NodeBindings.OmmCommentsInput = omm.comments;
  void od;
  void comments;
  NodeBindings.encodeHasMt1(NodeBindings.decodeHasMt1(new Uint8Array(4)));
  NodeBindings.fitBroadcastEphemeris(sp3Product, "G01", { week: 1, towS: 0 } as never, {
    ...NodeBindings.broadcastFitOptionsForMessage(NodeBindings.BroadcastFitMessage.GpsLnav),
    ftol: null,
  });

  // Written by hand, a constellation record states the system; the rest has defaults.
  const byHand: NodeBindings.ConstellationRecordInput = { system: "gps", prn: 7, sp3Id: "G07" };
  const joined = NodeBindings.mergeNavcen([byHand], [{ system: "gps", prn: 7, usable: true }]);
  NodeBindings.toCsv(joined);
  NodeBindings.isValid(NodeBindings.validate(joined));
  NodeBindings.isValid({ duplicateNoradIds: [1] });
  NodeBindings.changed(NodeBindings.diff([byHand], joined));
  NodeBindings.changed({ added: [byHand] });
  NodeBindings.datedRecords([{ record: byHand }]);
  const noradId: number | undefined = joined[0]?.noradId;
  void noradId;
  // @ts-expect-error A record states its system.
  NodeBindings.validate([{ prn: 7 }]);

  const wideLane = NodeBindings.fixWideLaneRtkArc(dualArcEpochs, wideLaneArcConfig);
  const prepared = NodeBindings.prepareIonosphereFreeRtkArc(
    wideLane.epochs,
    wideLane.wideLaneCycles,
    ionosphereFreeArcConfig,
  );
  const solved = NodeBindings.solveRtkArc(prepared.epochs, arcConfig);
  const count: number = solved.finalState.epochCount;
  const ratio: number | undefined = solved.epochs[0]?.search?.integerRatio;
  const reference: string | undefined = prepared.references["G"];
  void [count, ratio, reference];
  // @ts-expect-error The property is `reportedBaselineM`.
  void solved.epochs[0]?.baselineM;
  const arc = NodeBindings.buildRinexRtkArc(sp3Product, obsFile, obsFile);
  NodeBindings.solveRtkArc(arc.epochs, arcConfig);
  const carrier: string | undefined = arc.unresolvedCarriers[0]?.observableCode;
  void carrier;
  const dual = NodeBindings.buildDualFrequencyRinexRtkArc(sp3Product, obsFile, obsFile);
  NodeBindings.fixWideLaneRtkArc(dual.epochs, wideLaneArcConfig);

  NodeBindings.pppCorrections(sp3Product, [], arcStationM, { ut1Validity: "permissive" });
  NodeBindings.buildPppLookup(sp3Product, [], arcStationM, { solidEarthTide: true });
  // @ts-expect-error The lookup does not take `ut1Validity` among its options.
  NodeBindings.buildPppLookup(sp3Product, [], arcStationM, { ut1Validity: "permissive" });
  const gravity: Float64Array = NodeBindings.gravityEcefMps2(arcStationM);
  void gravity;
}
type _RecordAccuracy = Assert<
  Equal<
    [
      NodeBindings.Sp3RecordAccuracy["v"],
      NodeBindings.Sp3RawRecordAccuracy["v"],
      NodeBindings.SsrCorrectedState["ut1Degraded"],
    ],
    [
      NodeBindings.Sp3VelocityAccuracy | undefined,
      NodeBindings.Sp3AccuracyCodeGroup | undefined,
      NodeBindings.Ut1DegradeReason | undefined,
    ]
  >
>;

type DecodedMsm = NodeBindings.RtcmMsmMessage;
type DecodedSsr = NodeBindings.RtcmSsrMessage;
type _decodedRtcmResults = Assert<
  Equal<
    [DecodedMsm["kind"], DecodedSsr["igsSsrVersion"], DecodedSsr["orbit"][number]["iodCrc"]],
    [
      "msm1" | "msm2" | "msm3" | "msm4" | "msm5" | "msm6" | "msm7",
      number | undefined,
      number | undefined,
    ]
  >
>;

type SampleInput = Parameters<
  typeof NodeBindings.PreciseEphemerisInterpolant.fromSamples
>[0][number];
const sampleWithEpoch: SampleInput = { sat: "G01", epoch: 0, positionEcefM: [1, 2, 3] };
const sampleWithInstant: SampleInput = {
  sat: "G01",
  instant: {} as NonNullable<Sp3PreciseEphemerisSample["instant"]>,
  positionEcefM: [1, 2, 3],
  clockS: null,
};
// @ts-expect-error a sample without a time
const sampleWithoutTime: SampleInput = { sat: "G01", positionEcefM: [1, 2, 3] };
type StateSampleInput = ConstructorParameters<
  typeof NodeBindings.OrientedPreciseEphemerisStateSample
>[0];
// @ts-expect-error a state sample without a time
const stateWithoutTime: StateSampleInput = {
  sat: "G01",
  positionEcefM: [1, 2, 3],
  velocityEcefMS: [1, 2, 3],
};
void stateWithoutTime;
void [sampleWithEpoch, sampleWithInstant, sampleWithoutTime];

const sbasGridPoint = { latDeg: 0, lonDeg: 0, verticalDelayM: 1 };
export const sbasGridPointTimed: NodeBindings.SbasIgpInput = { ...sbasGridPoint, t0J2000S: 0 };
// @ts-expect-error a point of an SBAS ionosphere grid without a time
export const sbasGridPointUntimed: NodeBindings.SbasIgpInput = sbasGridPoint;
export const failingSecondary = (detail: NodeBindings.TcaErrorDetail): number | undefined =>
  "secondaryIndex" in detail ? detail.secondaryIndex : undefined;
