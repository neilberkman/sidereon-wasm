// wasm-bindgen cannot infer TypeScript record types from serde_wasm_bindgen
// JsValue arguments/results. Patch the generated declarations with the public
// object contracts for the audited high-level APIs.
import { readFileSync, writeFileSync } from "node:fs";
import { catchHandleReads, inlineInputReads, memoryDeclarations } from "./input-readers.mjs";

import { patchHandles } from "./entry-handles.mjs";
import { entryTypes } from "./entry-types.mjs";

const entry = process.argv[2] ?? "full";
const orbits = entry !== "positioning";
const positioning = entry !== "orbits";
const subdir = entry === "full" ? "" : `/${entry}`;
const web = `pkg${subdir}`;
const node = `pkg-node${subdir}`;

const OVERLAY_MARKER = "/* sidereon typed JsValue overlay */";
const NODE_PATH_ADAPTER_MARKER = "/* sidereon Node path-open adapters */";

const overlay = `${OVERLAY_MARKER}
export type Vec3 = [number, number, number] | Float64Array;
export type Vec4 = [number, number, number, number] | Float64Array;
export type Matrix3 = number[] | Float64Array;

/** Further properties are ignored, and so is a misspelled optional one. */
export interface SourceSensor {
    /** Sensor position in a caller-chosen 2D or 3D Cartesian frame, in metres. */
    positionM: number[] | Float64Array;
    /** Optional propagation-speed override for this sensor, in metres per second. */
    propagationSpeedMS?: number | null;
}

export type SourceLocateMode = "toa" | "ToA" | "TOA" | "tdoa" | "TDOA";

export interface SourceSolveModeObject {
    mode?: SourceLocateMode | null;
    referenceSensor?: number | null;
}

export type SourceSolveMode = SourceLocateMode | SourceSolveModeObject;

export interface SourceLocateOptions {
    mode?: SourceLocateMode | null;
    /** Reference sensor index for TDOA mode; defaults to zero. */
    referenceSensor?: number | null;
    /** Timing standard deviation used for covariance, CRLB, and influence scores. */
    timingSigmaS?: number | null;
    /**
     * Whether to compute per-sensor leave-one-out influence diagnostics.
     * Defaults to true. Set to false to skip one nonlinear re-solve per sensor;
     * perSensorInfluence is then empty and every other output is bit-identical.
     */
    includeInfluence?: boolean | null;
    loss?: "linear" | "softL1" | "soft_l1" | "huber" | "cauchy" | "arctan" | null;
    fScaleS?: number | null;
    ftol?: number | null;
    xtol?: number | null;
    gtol?: number | null;
    maxNfev?: number | null;
    /** Method of the trust-region step. Default "minpackLmpar". */
    subproblem?: TrustRegionSubproblemLike | null;
}

export interface SourceInitialGuess {
    positionM: number[];
    originTimeS: number | null;
    residualRmsS: number;
}

export interface SourceResidual {
    sensorIndex: number;
    referenceSensorIndex: number | null;
    residualS: number;
}

export interface SourceSensorInfluence {
    sensorIndex: number;
    residualS: number;
    leaveOneOutResidualS: number | null;
    positionDeltaM: number | null;
    originTimeDeltaS: number | null;
    /** First-derivative robust-loss weight for the full-solution residual. */
    lossWeight: number;
    /**
     * max(abs(residualS), abs(leaveOneOutResidualS)) / timingSigmaS, or
     * abs(residualS) / timingSigmaS when the leave-one-out solve is unavailable.
     * Robust-loss downweighting is reported separately in lossWeight.
     */
    score: number;
}

export interface SourceCovariance {
    state: number[][];
    positionM2: number[][];
    originTimeS2: number | null;
    timingSigmaS: number;
}

export interface SourceGeometryQuality {
    tier: "RankDeficient" | "ZeroRedundancy" | "Weak" | "Nominal";
    redundancy: number;
    rank: number;
    conditionNumber: number;
    gdop: number;
    raimCheckable: boolean;
    covarianceValidated: boolean;
}

export interface SourceSolution {
    positionM: number[];
    originTimeS: number | null;
    covariance: SourceCovariance | null;
    residuals: SourceResidual[];
    perSensorInfluence: SourceSensorInfluence[];
    geometryQuality: SourceGeometryQuality;
    initialGuess: SourceInitialGuess;
    status: number;
    nfev: number;
    njev: number;
    cost: number;
    optimality: number;
}

export interface ExactProductIdentityInput {
    family: "sp3" | "ionex" | "clk" | "nav";
    analysisCenter: string;
    publisher: "IGS" | "COD" | "ESA" | "GFZ" | "WUM";
    solutionClass: "final" | "rapid" | "ultra_rapid" | "predicted" | "near_real_time" | "broadcast";
    campaign: "OPS" | "MGN" | "MGX" | "BRD";
    filenameVersion: number;
    year: number;
    month: number;
    day: number;
    issue?: string | null;
    span: string;
    sample: string;
    officialFilename: string;
    format: "SP3" | "IONEX" | "RINEX_CLK" | "RINEX_NAV";
    formatVersion?: string | null;
    predictionHorizonDays?: number | null;
}

export interface Sp3ArtifactIdentityInput {
    requestedIdentity: ExactProductIdentityInput;
    resolvedIdentity: ExactProductIdentityInput;
    distributionSource: "direct" | "nasa_cddis" | "local_file" | "in_memory";
    officialFilename: string;
    productSha256: string;
    /** Positive integer no greater than Number.MAX_SAFE_INTEGER. */
    productByteLength: number;
    archiveSha256: string;
    /** Positive integer no greater than Number.MAX_SAFE_INTEGER. */
    archiveByteLength: number;
    compression: "none" | "gzip" | "unix_compress";
}

/** Validated canonical artifact record returned by merged-SP3 identity APIs. */
export type Sp3ArtifactIdentity = Sp3ArtifactIdentityInput;

export interface Sp3MergeIdentityOptions {
    /** Finite, non-negative position agreement tolerance in meters. */
    positionToleranceM?: number | null;
    /** Finite, non-negative clock agreement tolerance in seconds. */
    clockToleranceS?: number | null;
    minAgree?: number | null;
    clockMinCommon?: number | null;
    combine?: "mean" | "median" | "precedence" | null;
    /**
     * mergeSp3 refuses "satellite_arc" unless combine is "precedence".
     *
     * With "cell", a source with a coarser spacing listed before a finer one supplies
     * only the cells at its own epochs, and the product alternates between two
     * solutions there. verifyContinuity then reports their difference as hold-out
     * residuals. List the finer source first, which needs no setting, or state a
     * larger baseM in its orbitResidualTolerance.
     */
    precedenceScope?: "cell" | "satellite_arc" | null;
    /**
     * mergeSp3 refuses this unless combine is "precedence". Mean and median leave out
     * outliers by positionToleranceM and clockToleranceS.
     */
    outlierReject?: {
        /** Defaults to 0.5 m. */
        positionToleranceM?: number | null;
        /** Defaults to 5e-9 s. */
        clockToleranceS?: number | null;
    } | null;
    targetEpochIntervalS?: number | null;
    systems?: string[] | null;
    assertedFrameLabelSets?: string[][] | null;
    helmert?: boolean | null;
    verifyContinuity?: Sp3ContinuityOptions | null;
    /** Record per-epoch provenance; omitted or null records none. */
    provenance?: "summary" | "full" | null;
}

export type Sp3MergeOptions = Sp3MergeIdentityOptions;

export type Sp3SpeedBoundInput =
    | "meo_gnss"
    | "geosynchronous"
    | "leo"
    | (string & {})
    | { explicitMaxSpeedMS: number };

export interface Sp3ContinuityOptions {
    orbitClass?: "meo_gnss" | "geosynchronous" | "leo" | null;
    explicitMaxSpeedMS?: number | null;
    /** One tolerance for every sample. Not together with orbitResidualTolerance. */
    residualToleranceM?: number | null;
    /** null, without a value for residualToleranceM, disables the residual check. */
    orbitResidualTolerance?: Sp3OrbitResidualTolerance | null;
    gapThresholdFactor?: number | null;
}

/** Limits of an orbit, for the largest interpolation error it can leave. */
export interface Sp3OrbitLimits {
    minSemiMajorAxisM: number;
    maxEccentricity: number;
}

/**
 * The tolerance of the hold-out residual that follows the interpolation error:
 * baseM + boundFactor * bound, with bound the largest error an orbit within the
 * limits of the satellite can leave at that epoch.
 */
export interface Sp3OrbitResidualTolerance {
    /**
     * Tolerance in meters on top of the interpolation error; default 0.2.
     *
     * In a product that alternates between a source with a coarser and one with a finer
     * spacing, baseM also has to cover the difference between the two. As a rule of
     * thumb for a 900 s and a 300 s source take 1.3 times the largest difference.
     * positionAgreementMaxM of the merge report gives it only among the cells whose
     * sources agree within the position tolerance of the merge, 0.5 m by default;
     * sources can differ by more in the cells listed as position outliers. The factor
     * is no guarantee: the first and last nine samples of a run can show up to about
     * twice the difference, and one that changes quickly can leave more. baseM has to
     * stay at or below maximumM, 1 m by default, so for differences above about 0.77 m
     * state both, or change the order. The price: the smallest lasting step the check
     * finds in the middle of a run rises, from about 0.38 m with 0.2 to about 0.78 m
     * with 0.41, for sources that differ by up to 0.32 m. Such a product can stay
     * unattested, because the check does not judge the stretches that only the coarser
     * source covers; windows that do not rest on them can still be accepted.
     */
    baseM?: number | null;
    /** Factor on the interpolation error bound; default 1. */
    boundFactor?: number | null;
    /** The largest tolerance a sample passes with, in meters; default 1. At least baseM. */
    maximumM?: number | null;
    /** Limits by system, such as "G" or "gps". Both names of one system together are refused. */
    systems?: NamedValues<Sp3OrbitLimits> | null;
    /** Limits by satellite, such as "G01"; used before those of the system. */
    satellites?: NamedValues<Sp3OrbitLimits> | null;
    /** Whether the limits of the GNSS constellations apply where none are stated; default true. */
    builtInLimits?: boolean | null;
}

export interface ContinuityDefect {
    kind:
        | "duplicate_epoch"
        | "single_sample_series"
        | "unusable_sample"
        | "speed_bound"
        | "hold_out_residual";
    satellite: string;
    fromJ2000S: number | undefined;
    toJ2000S: number | undefined;
    magnitude: number | undefined;
    bound: number | undefined;
    /** Duplicate epoch, held-out sample or unusable sample epoch, seconds since J2000. */
    epochJ2000S: number | undefined;
    /** Unusable sample: its index in the series as given. */
    sampleIndex: number | undefined;
    /** Unusable sample: why it cannot be used. */
    reason: "epochNotPlaced" | "nonFinitePosition" | "unknown" | undefined;
    /** Duplicate epoch: how many times it occurs. */
    occurrences: number | undefined;
    /** Speed bound: the pair's interval, seconds. */
    intervalS: number | undefined;
    /** Speed bound: the pair's displacement, meters. */
    displacementM: number | undefined;
    /** Speed bound: displacement over interval, meters per second. */
    impliedSpeedMS: number | undefined;
    /** Speed bound: the bound it exceeded, meters per second. */
    boundMS: number | undefined;
    /** Hold-out residual: the preceding sample epoch, seconds since J2000. */
    precedingJ2000S: number | undefined;
    /** Hold-out residual: stored record to prediction, meters. */
    residualM: number | undefined;
    /** Hold-out residual: the tolerance it exceeded, meters. */
    toleranceM: number | undefined;
    /** Hold-out residual: epochs of the retained nodes the prediction used, ascending. */
    nodeEpochsJ2000S: number[] | undefined;
}

export interface ContinuityReport {
    attested: boolean;
    defects: ContinuityDefect[];
    pairsChecked: number;
    residualsChecked: number;
    residualsSkipped: number;
    /** Every sample counted in residualsSkipped. */
    untested: UntestedContinuitySample[];
}

/** A sample that the hold-out residual check did not judge. */
export interface UntestedContinuitySample {
    satellite: string;
    epochJ2000S: number;
    /**
     * "no_orbit_limits": the satellite has no limits, or the samples of Galileo E14
     * or E18 show one orbit, but none that has published limits.
     */
    reason:
        | "no_prediction"
        | "outside_nodes"
        | "tolerance_above_maximum"
        | "no_orbit_limits"
        | "unknown";
    /** The tolerance of the sample, with "tolerance_above_maximum". */
    toleranceM: number | undefined;
}

export type CellSelection =
    | { kind: "single_source"; source: number }
    | { kind: "precedence"; source: number; members: number[] }
    | { kind: "combined"; rule: "mean" | "median" | "precedence"; members: number[] };

export interface MergeContinuityCell {
    epochJ2000S: number;
    role: "held_out" | "interpolation_node" | "pair_end" | "repeated_epoch";
    selection: CellSelection | undefined;
}

export interface MergeContinuityViolation {
    defect: ContinuityDefect;
    fromSources: number[];
    toSources: number[];
    cells: MergeContinuityCell[];
    sources: number[];
    crossesContributors: boolean;
}

export interface MergeContinuityReport extends ContinuityReport {
    violations: MergeContinuityViolation[];
    splices: MergeContinuityViolation[];
}

export interface MergeCellProvenance {
    epochJ2000Seconds: number;
    satellite: string;
    position: CellSelection | undefined;
    clock: CellSelection | undefined;
}

export interface MergePrecedenceTransition {
    satellite: string;
    epochJ2000Seconds: number;
    fromSource: number | undefined;
    toSource: number | undefined;
    reason: "sole_availability" | "precedence" | "outlier_rejection" | "consensus_change";
}

export interface MergeContributorCoverage {
    source: number;
    cellsContributed: number;
    cellsSelected: number;
    firstEpochJ2000Seconds: number | undefined;
    lastEpochJ2000Seconds: number | undefined;
    cellsAbsent: number;
}

export interface MergeProvenance {
    mode: "summary" | "full";
    cells: MergeCellProvenance[];
    transitions: MergePrecedenceTransition[];
    coverage: MergeContributorCoverage[];
}

export interface WindowContinuityVerdict {
    decision: "accept" | "refuse";
    accepted: boolean;
    influencingDefects: ContinuityDefect[];
    /** The influencing defects of a merge with their sources. Empty for a product. */
    influencingViolations: MergeContinuityViolation[];
    /** Those of them where the sources change. */
    influencingSplices: MergeContinuityViolation[];
    /** Samples that were not judged and that the window rests on. The window is refused then too. */
    influencingUntested: UntestedContinuitySample[];
    allDefects: ContinuityDefect[];
    allSplices: MergeContinuityViolation[];
    /**
     * The whole report of the same check, as checkContinuity returns it. In the verdict
     * of a merge it is the report of Sp3MergeReport.continuity, with violations and
     * splices.
     */
    report: ContinuityReport & Partial<MergeContinuityReport>;
}

export interface NominalCoverageInterval {
    from: Date;
    until: Date;
}

export interface NominalCoverage {
    observed: NominalCoverageInterval | null;
    predicted: NominalCoverageInterval | null;
}

/**
 * Weather at the receiver. Where a solve leaves it out, no weather is stated and
 * "saastamoinenNiell" takes the standard atmosphere at the height of the receiver.
 * emissionMediaBatch and the predictions with media take the values at sea
 * level instead: 1013.25 hPa, 288.15 K, relative humidity 0.5. Stated values take
 * effect as they are; three zeros are refused.
 */
export interface SurfaceMetInput {
    pressureHpa: number;
    temperatureK: number;
    relativeHumidity: number;
}

/** An options object with a value for every property, as the package returns it. */
export type Stated<T> = { [K in keyof T]-?: NonNullable<T[K]> };

export interface RobustOptions {
    huberK?: number | null;
    scaleFloorM?: number | null;
    maxOuter?: number | null;
    outerTolM?: number | null;
}

export interface SppObservation {
    satelliteId: string;
    pseudorangeM: number;
}

/**
 * Which corrections the solve applies. Both are on where they are left out. The
 * data and the model of a correction may stay in a request that states its switch
 * as false.
 */
export interface SppCorrections {
    /** State false with pseudorangeCode "ionosphereFree", whose codes hold no ionosphere delay. */
    ionosphere?: boolean | null;
    troposphere?: boolean | null;
}

export interface SbasIgpInput {
    latDeg: number;
    lonDeg: number;
    verticalDelayM: number;
    giveVarianceM2?: number | null;
    /** The time of the delay, in seconds since J2000. "rtklibAgeScaled" reads it. */
    t0J2000S: number;
}

export interface SbasIonoGridInput {
    iodi?: number | null;
    igps: SbasIgpInput[];
    /** Defaults to "do229". */
    varianceModel?: SbasIonoVarianceModelLike | null;
}

/**
 * One epoch for a single-point solve.
 *
 * The solve is synchronous and blocks its thread. With NeQuick-G in exact
 * arithmetic, the default, it takes up to about three times as long as with
 * nequickGArithmetic: "fast". Run long solves in a worker.
 */
export interface SppRequest {
    observations: SppObservation[];
    tRxJ2000S: number;
    tRxSecondOfDayS: number;
    dayOfYear: number;
    /**
     * The receive time as a civil label. It has to be the instant of tRxJ2000S, in the
     * time scale of the ephemeris or in GPS time, UTC, BeiDou time or TAI, as the
     * label of an observation file. Another instant is refused. Where the label is the
     * instant of tRxJ2000S in its own scale, the solve takes the fraction of the second
     * from it. A solve with a strategy or a solver is at tRxJ2000S.
     */
    epoch?: RinexSppEpochTime | null;
    initialGuess?: Vec4 | null;
    corrections?: SppCorrections | null;
    /**
     * GPS coefficients. Left out, or as eight zeros, a solve takes those of the broadcast
     * product it goes over. With the ionosphere corrected and no coefficients in either
     * place it is refused, unless every observed system has its own.
     */
    klobuchar?: { alpha: Vec4; beta: Vec4 } | null;
    /**
     * Coefficients for BeiDou satellites, for the model of the BeiDou interface document.
     * Left out, or as eight zeros, a solve takes those of the broadcast product, and the
     * GPS coefficients if the product has none.
     */
    beidouKlobuchar?: { alpha: Vec4; beta: Vec4 } | null;
    /**
     * Galileo coefficients [ai0, ai1, ai2] for NeQuick-G. Left out, a solve takes those of
     * the broadcast product, and the GPS coefficients if the product has none.
     * "gpsKlobuchar" states the GPS coefficients for Galileo.
     */
    galileoNequick?: Vec3 | "gpsKlobuchar" | null;
    /**
     * How the solve evaluates NeQuick-G. Defaults to "exact". "fast" is refused where
     * the solve does not evaluate NeQuick-G.
     */
    nequickGArithmetic?: NequickGArithmetic | null;
    /**
     * Optional SBAS ionospheric grid handle or plain object. Other ionosphere coefficients
     * are refused beside it. Left out, a solve over an SbasCorrectedEphemeris takes the grid
     * of its GEO where that is usable at the receive time and no coefficients are stated.
     * Satellites outside of a grid are left out, so that a solve can have too few.
     */
    sbasIono?: SbasIonoGrid | SbasIonoGridInput | null;
    met?: SurfaceMetInput | null;
    /** Pairs of slot and channel. A slot that is there twice is refused. */
    glonassChannels?: Array<[number, number]> | null;
    withGeodetic?: boolean | null;
    robust?: RobustOptions | null;
    coarseSearchSeeds?: number | null;
    maxPdop?: number | null;
    maxGdop?: number | null;
    /** This limit and the next two are checked with the engine's values when left out. */
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
    validation?: SolutionValidationOptionsInput | null;
    /** Defaults to "singleFrequency"; the broadcast group delay applies to single-frequency code only. */
    pseudorangeCode?: PseudorangeCode | null;
    qzssClock?: QzssClock | null;
    troposphereModel?: TroposphereModel | null;
}

/**
 * The arithmetic that evaluates NeQuick-G. Both values follow the same equations
 * and the same integration rule.
 *
 * "exact", the default, gives the exact value of the published equations for the
 * given inputs, rounded once to the nearest double.
 *
 * "fast" uses double arithmetic and takes about half of the time. In a million
 * random rays from the ground to navigation satellites the largest error found was
 * about 2e-12 relative and 3e-11 TECU. Rare special rays have larger errors, up to
 * 7e-3 relative and 0.5 TECU, where rounding makes the adaptive integration choose
 * other panels. These are the largest errors found, not bounds.
 */
export type NequickGArithmetic = "exact" | "fast";

/**
 * One ray for nequickGStecTecu and nequickGDelayM: degrees and metres.
 * Further properties are ignored, and so is a misspelled optional one.
 */
export interface NequickGEval {
    ai0: number;
    ai1: number;
    ai2: number;
    /** 1 to 12. */
    month: number;
    /** UTC time of day in hours, 0 to 24. */
    utcHours: number;
    stationLonDeg: number;
    stationLatDeg: number;
    stationHeightM: number;
    satelliteLonDeg: number;
    satelliteLatDeg: number;
    satelliteHeightM: number;
    /** Defaults to "exact". */
    nequickGArithmetic?: NequickGArithmetic | null;
}

export type PseudorangeCode = "singleFrequency" | "ionosphereFree";
export type QzssClock = "gps" | "separate";
/**
 * "saastamoinenNiell", the default, is the zenith delay of Saastamoinen with the
 * mapping functions of Niell. It reads the stated weather and takes the standard
 * atmosphere at the height of the receiver otherwise. "rtklib" maps the delay with
 * one over the sine of the elevation and reads no weather.
 */
export type TroposphereModel = "rtklib" | "saastamoinenNiell";

export interface SolutionValidationOptionsInput {
    maxPdop?: number | null;
    maxGdop?: number | null;
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
}

export interface FdeRequest extends SppRequest {
    /** Has to be the instant of tRxJ2000S, as in SppRequest. The solve takes its time from tRxJ2000S. */
    epoch?: RinexSppEpochTime | null;
    pFa?: number | null;
    weights?: RaimWeightsInput | RaimWeights | RaimWeightsMode | {
        free?: never;
        mode: "solution" | "unit" | "bySatellite";
        satelliteIds?: string[] | null;
        weights?: number[] | Float64Array | null;
        values?: number[] | Float64Array | null;
    } | null;
    weightsMode?: RaimWeightsMode | null;
    nSystems?: number | null;
    weightEntries?: Array<{ satelliteId: string; elevationDeg: number; cn0Dbhz?: number | null }> | null;
    varianceOptions?: { aM?: number | null; bM?: number | null; model?: "elevation" | "elevation_cn0" | null; cn0Dbhz?: number | null; cn0ScaleM2?: number | null } | null;
    maxExclusions?: number | null;
    maxExclusionRmsM?: number | null;
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
    validation?: SolutionValidationOptionsInput | null;
}

export type RinexSppAssemblySourceInput = EphemerisSourceInput;

export type RaimWeightsMode = "solution" | "unit" | "bySatellite";

export interface SppSolution {
    /** Per-used-satellite variance, aligned with usedSats and residualsM. */
    readonly pseudorangeVariancesM2: Float64Array;
    /** Effective inverse-variance weight, including robust factors. */
    readonly weights: Float64Array;
}

export interface FdeSolution {
    /** Complete accepted receiver solution and its solve diagnostics. */
    readonly solution: SppSolution;
    /** Core RAIM result retained for the accepted solution. */
    readonly raim: FdeRaimResult;
}

/** SppRequest without some of the limits. Every solve takes SppRequest; the type stays for existing code. */
export type SppInputRequest = Omit<
    SppRequest,
    "maxGdop" | "minPlausibleRadiusM" | "maxPlausibleRadiusM" | "maxConvergedResidualRmsM" | "validation"
>;

/**
 * SppRequest whose vectors may also be plain number arrays, as TypeScript infers
 * them for a variable without a type annotation. The call checks their length.
 */
export type SppRequestArgument = Omit<
    SppRequest,
    "initialGuess" | "klobuchar" | "beidouKlobuchar" | "galileoNequick"
> & {
    initialGuess?: Vec4 | number[] | null;
    klobuchar?: { alpha: Vec4 | number[]; beta: Vec4 | number[] } | null;
    beidouKlobuchar?: { alpha: Vec4 | number[]; beta: Vec4 | number[] } | null;
    /** Galileo coefficients [ai0, ai1, ai2], or "gpsKlobuchar", as in SppRequest. */
    galileoNequick?: Vec3 | number[] | "gpsKlobuchar" | null;
};

/** SppInputRequest with the vectors of SppRequestArgument. */
export type SppInputRequestArgument = Omit<
    SppRequestArgument,
    "maxGdop" | "minPlausibleRadiusM" | "maxPlausibleRadiusM" | "maxConvergedResidualRmsM" | "validation"
>;

/** SppRequest without limits and coarse search. Every solve takes SppRequest; the type stays for existing code. */
export type SppNoPolicyRequest = Omit<
    SppRequest,
    | "coarseSearchSeeds"
    | "maxPdop"
    | "maxGdop"
    | "minPlausibleRadiusM"
    | "maxPlausibleRadiusM"
    | "maxConvergedResidualRmsM"
    | "validation"
>;

/**
 * Settings for every epoch of solveSppBatch and solveSppFromRinexObs. A stated
 * one replaces that of the epochs of solveSppBatch, which otherwise keep their
 * own.
 *
 * The call is synchronous and blocks its thread until every epoch is solved. Run
 * long batches in a worker, or choose nequickGArithmetic: "fast".
 */
export interface SppBatchOptions {
    withGeodetic?: boolean | null;
    coarseSearchSeeds?: number | null;
    maxPdop?: number | null;
    maxGdop?: number | null;
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
    validation?: SolutionValidationOptionsInput | null;
    /** Replaces the nequickGArithmetic of the epochs or of the RINEX options. */
    nequickGArithmetic?: NequickGArithmetic | null;
}

export interface CoverageError extends Error {
    readonly name: "CoverageError";
    readonly detail:
        | { kind: "INVALID_INPUT"; field: string; reason: "NON_FINITE" | "OUT_OF_RANGE" }
        | { kind: "OUTSIDE_COVERAGE"; reason: string };
}

export interface PppFilterError extends Error {
    readonly name: "PppFilterError";
    readonly detail:
        | { kind: "DIMENSIONS" | "NON_FINITE_INPUT" | "SINGULAR_INNOVATION" | "NON_FINITE_RESULT" }
        | { kind: "NEGATIVE_POSTERIOR_VARIANCE"; stateIndex: number };
}

export interface RelposError extends Error {
    readonly name: "RelposError";
    readonly detail: RelposErrorDetail;
}

/**
 * What corrects Galileo satellites: "broadcast" takes NeQuick-G where the navigation
 * product has Galileo coefficients and the GPS coefficients elsewhere, "nequickG"
 * refuses an epoch without Galileo coefficients.
 */
export type GalileoIonosphereModel = "broadcast" | "gpsKlobuchar" | "nequickG";

export interface RinexSppOptions {
    /** Defaults to "broadcast". */
    galileoIonosphere?: GalileoIonosphereModel | null;
    /**
     * How the solve evaluates NeQuick-G. Defaults to "exact". "fast" is refused
     * with "gpsKlobuchar". Assembled rows do not carry it: set it again in the
     * request of the solve that takes a row.
     */
    nequickGArithmetic?: NequickGArithmetic | null;
    /**
     * Codes of each system in order of preference. A system that is not named keeps
     * the codes of SignalPolicy.defaultFor, or for RTCM observations of
     * SignalPolicy.rtcmDefault. Malformed and repeated codes, a system without a code and a
     * policy without a system are refused. satellites limits the systems of a solve.
     */
    signalPolicy?: Record<string, string[]> | null;
    corrections?: SppCorrections | null;
    initialGuess?: Vec4 | null;
    /** Without it all satellites are used. An empty list is refused. */
    satellites?: string[] | null;
    met?: SurfaceMetInput | null;
    robust?: RobustOptions | null;
    qzssClock?: QzssClock | null;
    troposphereModel?: TroposphereModel | null;
}

export type RinexSppSolveOptions = SppBatchOptions;

export interface RinexSppEpochTime {
    year: number;
    month: number;
    day: number;
    hour: number;
    minute: number;
    second: number;
}

export type RtcmSppEpochMapper = (
    system: RtcmGnssSystem,
    epochTime: number,
) => { epoch: RinexSppEpochTime; tRxJ2000S: number } | null | undefined;
export type RtcmSppEpochInputs = AssembledSppEpochInputs;

export interface RinexSppEpochInputs {
    epochIndex: number;
    epoch: RinexSppEpochTime;
    observations: SppObservation[];
    tRxJ2000S: number;
    tRxSecondOfDayS: number;
    dayOfYear: number;
    initialGuess: [number, number, number, number];
    corrections: Stated<SppCorrections>;
    glonassChannels: Array<[number, number]>;
    galileoNequick?: [number, number, number] | "gpsKlobuchar" | null;
    klobuchar?: NonNullable<SppRequest["klobuchar"]>;
    beidouKlobuchar?: NonNullable<SppRequest["beidouKlobuchar"]>;
    met?: SurfaceMetInput;
    robust?: RobustOptions;
    qzssClock: QzssClock;
    troposphereModel: TroposphereModel;
}

export interface AssembledSppEpochInputs extends RinexSppEpochInputs {
    /** "gpsKlobuchar" where the options select it, null where the product has no Galileo coefficients. */
    galileoNequick: [number, number, number] | "gpsKlobuchar" | null;
    /** Eight zeros where the product has none. */
    klobuchar: { alpha: Vec4; beta: Vec4 };
    /**
     * The ionosphere grid of an SBAS-corrected source, where it is usable at the epoch. The
     * row then has no coefficients. Successive rows can have the same handle, which the
     * caller frees.
     */
    sbasIono?: SbasIonoGrid;
    /** Left out where the options state no weather. */
    met?: SurfaceMetInput;
    beidouKlobuchar?: { alpha: Vec4; beta: Vec4 };
    robust?: Stated<RobustOptions>;
}

/**
 * Options of solveStatic.
 *
 * The solve is synchronous and blocks its thread. It repeats the whole solve
 * without each epoch and without each satellite, so a few epochs with many
 * satellites can take over a minute. Run it in a worker, or choose
 * nequickGArithmetic: "fast" where it evaluates NeQuick-G.
 *
 * withGeodetic, robust, qzssClock, troposphereModel, nequickGArithmetic, the
 * limits and coarseSearchSeeds hold for the whole solve. One that is left out
 * here is taken from the epochs that state it. Epochs that state different
 * values, or another value than these options, are refused with a TypeError. An
 * epoch without the correction does not count for troposphereModel and
 * nequickGArithmetic.
 */
export interface StaticSolveOptions {
    /** Start of the iteration. Without it the solve starts at the guess of the first epoch. */
    initialPositionM?: [number, number, number] | null;
    withGeodetic?: boolean | null;
    robust?: RobustOptions | null;
    qzssClock?: QzssClock | null;
    troposphereModel?: TroposphereModel | null;
    nequickGArithmetic?: NequickGArithmetic | null;
    maxPdop?: number | null;
    maxGdop?: number | null;
    /** This limit and the next two are checked with the engine's values when left out. */
    minPlausibleRadiusM?: number | null;
    maxPlausibleRadiusM?: number | null;
    maxConvergedResidualRmsM?: number | null;
    validation?: SolutionValidationOptionsInput | null;
    coarseSearchSeeds?: number | null;
    /** Method of the trust-region step. Default "minpackLmpar". */
    subproblem?: TrustRegionSubproblemLike | null;
}

export interface PppCodeBiasOption extends CodeBiasOptions {
    biasSet: BiasSet;
}

export interface PppCorrectionOptions {
    solidEarthTide?: boolean | null;
    phaseWindup?: boolean | null;
    ut1Validity?: "strict" | "permissive" | null;
    /** Refused with a TypeError unless solidEarthTide is stated. */
    stationTideConstants?: StationTideConstants | null;
    satelliteAntenna?: {
        freq1Label: string;
        freq1Hz: number;
        freq2Label: string;
        freq2Hz: number;
        antennas: Array<{
            sat: string;
            validFrom?: PppCivil | null;
            validUntil?: PppCivil | null;
            frequencies: Array<{
                label: string;
                pcoM: [number, number, number];
                noaziPcvM: Array<[number, number]>;
            }>;
        }>;
    } | null;
    poleTide?: { xpArcsec: number; ypArcsec: number } | null;
    oceanLoading?: { amplitudeM: number[][]; phaseDeg: number[][] } | null;
    codeBias?: PppCodeBiasOption | null;
}

/** Options of buildPppLookup and its variants. */
export interface PppLookupBuildOptions extends Omit<PppCorrectionOptions, "ut1Validity" | "stationTideConstants"> {}

export interface PppCorrectionLookupOptions extends PppCorrectionOptions {
    codeBiasEnabled?: boolean | null;
}

export interface PppCorrectionEpochVector {
    epochIndex: number;
    vectorM: [number, number, number];
}
export interface PppCorrectionSatelliteScalar {
    sat: string;
    epochIndex: number;
    valueM: number;
}
export interface PppCorrectionSatelliteVector {
    sat: string;
    epochIndex: number;
    vectorM: [number, number, number];
}
/** The civil time has to be the instant of tRxJ2000S, as in PppEpoch. */
export interface PppCorrectionEpoch {
    year: number; month: number; day: number; hour: number; minute: number;
    second: number; tRxJ2000S: number;
    observations: Array<{ satelliteId: string; freq1Hz: number; freq2Hz: number; glonassChannel?: number | null }>;
}
export interface CodeBiasOptions {
    usedObservablesPerSat?: Array<{ sat: string; obs1: string; obs2: string }> | null;
    usedObservablesDefault?: Array<{ system: string; obs1: string; obs2: string }> | null;
    clockReference?: Array<{ system: string; obs1: string; obs2: string }> | null;
}
export interface PppCorrections {
    tide: PppCorrectionEpochVector[];
    poleTide: PppCorrectionEpochVector[];
    oceanLoading: PppCorrectionEpochVector[];
    windupM: PppCorrectionSatelliteScalar[];
    satPcoEcef: PppCorrectionSatelliteVector[];
    satPcvM: PppCorrectionSatelliteScalar[];
    codeBiasM: PppCorrectionSatelliteScalar[];
    ut1Degraded: "beforeCoverage" | "afterCoverage" | null;
    /** Legacy text view, retained for compatibility. */
    warnings: string[];
    /** Lossless typed record references and warning/skip variants. */
    diagnostics: NmeaDiagnostics;
}
export type PppCorrectionsErrorDetail =
    | { family: "PppCorrectionsError"; kind: "INVALID_INPUT"; field: string; reason: string; message: string }
    | { family: "PppCorrectionsError"; kind: "EPOCH"; epochIndex: number; cause: { kind: "INVALID_INPUT"; field: string; reason: string } | { kind: "OUTSIDE_COVERAGE"; reason: "BEFORE_COVERAGE" | "AFTER_COVERAGE" }; message: string }
    | { family: "PppCorrectionsError"; kind: "TIDE" | "POLE_TIDE" | "OCEAN_LOADING"; epochIndex: number; cause: TideErrorDetail; message: string }
    | { family: "PppCorrectionsError"; kind: "WINDUP_FREQUENCY"; epochIndex: number; satellite: string; field: string; reason: string; message: string }
    | { family: "PppCorrectionsError"; kind: "SATELLITE_ANTENNA_FREQUENCY"; field: string; reason: string; message: string }
    | { family: "PppCorrectionsError"; kind: "BIAS"; cause: BiasErrorDetail; message: string }
    | { family: "PppCorrectionsError"; kind: "CODE_BIAS_OBSERVABLE"; epochIndex: number; satellite: string; field: string; reason: string; message: string };

export interface RaimInput {
    usedSats: string[];
    residualsM: number[] | Float64Array;
    variancesM2?: number[] | Float64Array | null;
}

export type RaimWeightsInput =
    | { free?: never; isUnit: true }
    | { free?: never; satelliteIds: string[]; weights: number[] | Float64Array }
    | { free?: never; satelliteIds: string[]; values: number[] | Float64Array }
    | Array<{ satelliteId: string; weight: number }>
    | Record<string, number>
    | RaimWeightsMode
    | { free?: never; mode: RaimWeightsMode; satelliteIds?: string[] | null; weights?: number[] | Float64Array | null; values?: number[] | Float64Array | null };

export interface RaimOptions {
    pFa?: number | null;
    /**
     * Weights by satellite name every used satellite. One without a weight, and an empty
     * list or map, are refused. "unit" weighs all alike.
     */
    weights?: RaimWeightsInput | RaimWeights | null;
    weightsMode?: RaimWeightsMode | null;
    weightEntries?: Array<{ satelliteId: string; elevationDeg: number; cn0Dbhz?: number | null }> | null;
    varianceOptions?: { aM?: number | null; bM?: number | null; model?: "elevation" | "elevation_cn0" | null; cn0Dbhz?: number | null; cn0ScaleM2?: number | null } | null;
    nSystems?: number | null;
}

export interface RaimResult {
    faultDetected: boolean;
    testStatistic: number;
    threshold: number | null;
    worstSat: string | null;
    reducedChiSquare: number | null;
    normalizedResiduals: Record<string, number>;
    testable: boolean;
    rmsM: number;
    dof: number;
}

export interface RangeFdeRow {
    id: string;
    residualM: number;
    designRow: number[] | Float64Array;
    weight: number;
}

export interface RangeFdeOptions {
    pFa?: number | null;
    maxExclusions?: number | null;
    minRedundancy?: number | null;
    maxExclusionRmsM?: number | null;
}

export interface RangeFdeResult {
    stateCorrection: number[];
    stateCovariance: number[][];
    globalTest: { weightedSumSquares: number; dof: number; threshold: number | null; testable: boolean; faultDetected: boolean };
    excluded: string[];
    diagnostics: Array<{ id: string; excluded: boolean; postFitResidualM: number; normalizedResidual: number }>;
    iterations: number;
}

/** Typed ARAIM failure attached as Error.detail. */
export type AraimErrorDetail =
    | { kind: "unsupportedConstellation"; system: string }
    | { kind: "insufficientGeometry" | "unmonitorableFaultMass" | "numericalFailure" | "invalidIsm" | "invalidAllocation" }
    | { kind: "ut1OutsideCoverage"; reason: "beforeCoverage" | "afterCoverage" };

export interface AraimReceiver {
    latRad: number;
    lonRad: number;
    heightM: number;
}

export interface AraimRow {
    id: string;
    lineOfSight: [number, number, number] | Float64Array;
    system?: string | null;
    elevationRad: number;
}

export interface AraimGeometry {
    rows: AraimRow[];
    receiver: AraimReceiver;
    clockSystems: string[];
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface AraimSatelliteIsmModel {
    sigmaUraM: number;
    sigmaUreM: number;
    effectiveSigmaIntM?: number | null;
    effectiveSigmaAccM?: number | null;
    bNomM: number;
    pSat: number;
}

export interface AraimConstellationIsm {
    system: string;
    pConst: number;
    defaultSat: AraimSatelliteIsmModel;
}

export interface AraimSatelliteIsm extends AraimSatelliteIsmModel {
    id: string;
}

export interface AraimIsm {
    constellations: AraimConstellationIsm[];
    satellites?: AraimSatelliteIsm[] | null;
}

export interface AraimAllocation {
    phmiTotal: number;
    phmiVert: number;
    phmiHor: number;
    pfaVert: number;
    pfaHor: number;
    pThresholdUnmonitored: number;
    pEmt?: number | null;
    maxFaultOrder: number;
}

export interface AraimFaultHypothesis {
    excluded: string[];
    excludedConstellation: string | null;
    prior: number;
}

export interface AraimFaultMode extends AraimFaultHypothesis {
    sigmaIntEnuM: [number, number, number];
    biasEnuM: [number, number, number];
    thresholdEnuM: [number, number, number];
    /**
     * False when the remaining satellites give no position; see
     * FaultModeStatus.Unmonitorable. The three arrays then hold Infinity.
     */
    monitorable: boolean;
}

export interface AraimResult {
    /** True when the allocation is met. */
    available: boolean;
    /** Horizontal protection level, meters. Infinity without a level or with phmiHor 0. */
    hplM: number;
    /** Vertical protection level, meters. Infinity without a level or with phmiVert 0. */
    vplM: number;
    sigmaAccHM: number;
    sigmaAccVM: number;
    emtM: number;
    /** The fault-free mode first. */
    faultModes: AraimFaultMode[];
    /** Probability of the modes that are not listed, not monitorable or removed in the second pass. */
    pUnmonitored: number;
    /** Same as available. */
    availability: boolean;
}

export interface RtkSignalPair {
    system?: string | null;
    codeObservable: string;
    phaseObservable: string;
}

export interface RtkDualSignalPair {
    system?: string | null;
    code1Observable: string;
    phase1Observable: string;
    code2Observable: string;
    phase2Observable: string;
}

export interface RtkRinexArcOptions {
    signalPairs?: RtkSignalPair[] | null;
    maxEpochs?: number | null;
    minCommonSatellites?: number | null;
    includePredictionTime?: boolean | null;
}

export interface RtkRinexDualArcOptions {
    signalPairs?: RtkDualSignalPair[] | null;
    maxEpochs?: number | null;
    minCommonSatellites?: number | null;
    includePredictionTime?: boolean | null;
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface RtkArcObservation {
    satelliteId: string;
    ambiguityId: string;
    codeM: number;
    phaseM: number;
    lli?: number | null;
}

export interface RtkArcEpoch {
    base: RtkArcObservation[];
    rover: RtkArcObservation[];
    satellitePositionsM: Record<string, Vec3>;
    baseSatellitePositionsM?: Record<string, Vec3> | null;
    roverSatellitePositionsM?: Record<string, Vec3> | null;
    velocityMps?: Vec3 | null;
    predictionTimeS?: number | null;
    predictionEpoch?: ExactEpoch | null;
}

export interface RtkMeasModel {
    codeSigmaM: number;
    phaseSigmaM: number;
    sagnac?: boolean | null;
    stochastic?: "simple" | "rtklib" | null;
    elevationWeighting?: boolean | null;
}

export interface RtkArcConfig {
    baseM: Vec3;
    reference?: { mode?: "auto" | "satellite" | "perSystem" | null; satellite?: string | null; references?: Record<string, string> | null } | null;
    model: RtkMeasModel;
    baselinePriorSigmaM: number;
    ambiguityPriorSigmaM: number;
    initialBaselineM?: Vec3 | null;
    wavelengthsM?: Record<string, number> | null;
    offsetsM?: Record<string, number> | null;
    updateOpts?: RtkUpdateOptions | null;
    preprocessing?: RtkArcPreprocessing | null;
    /** Least number of epochs of a part that a slip or a gap has cut off from an arc under "splitArc"; the observations of a shorter part are left out unless an epoch or a constellation needs them. Defaults to 2; 1 keeps every part. */
    minAmbiguityEpochs?: number | null;
}

/** What is done at a cycle slip; "none" does not look for slips. */
export type RtkCycleSlipPolicy = "none" | "error" | "dropSatellite" | "splitArc";

export interface RtkArcPreprocessing {
    /** How a loss-of-lock flag, lli, or a gap in the epochs of a satellite is handled. Defaults to "splitArc". */
    cycleSlip?: RtkCycleSlipPolicy | null;
    hatchWindowCap?: number | null;
    elevationMaskDeg?: number | null;
}

export interface RtkFloatSolveOptions {
    positionTolM?: number | null;
    ambiguityTolM?: number | null;
    maxIterations?: number | null;
}

export interface RtkFixedSolveOptions extends RtkFloatSolveOptions {
    ratioThreshold?: number | null;
    partialAmbiguityResolution?: boolean | null;
    partialMinAmbiguities?: number | null;
}

export interface RtkResidualValidationOptions {
    thresholdSigma?: number | null;
    maxExclusions?: number | null;
}

export interface RtkValidatedFixedOptions {
    float?: RtkFloatSolveOptions | null;
    fixed?: RtkFixedSolveOptions | null;
    residual?: RtkResidualValidationOptions | null;
}

/** The two prior sigmas of arc are required by its type; a static solve does not use them. */
export interface RtkStaticArcConfig {
    arc: RtkArcConfig;
    opts?: RtkValidatedFixedOptions | null;
}

/** RTK arc failure. An update failure includes the core update cause. */
export type RtkArcErrorDetail =
    | { kind: "emptyEpochs" }
    | { kind: "tooFewSatellites"; count: number; minimum: number }
    | { kind: "reference" | "filterState" | "cycleSlipPrep" | "codeSmoothing" | "elevationMask"; cause: string }
    | { kind: "invalidEpochTime"; epochIndex: number }
    | { kind: "missingPosition"; epochIndex: number; satelliteId: string }
    | { kind: "update"; epochIndex: number; cause: RtkUpdateErrorDetail };
export type RtkUpdateErrorDetail =
    | { kind: "missingAmbiguityColumn" | "missingWavelength" | "missingOffset"; ambiguityId: string }
    | { kind: "invalidInput" | "invalidState"; field: string; reason: string }
    | { kind: "referenceChanged"; system: string; expected: string; actual: string }
    | { kind: "unknownReferenceSystem" | "missingSystemReference"; system: string }
    | { kind: "singularGeometry" }
    | { kind: "receiverAntenna" | "ils"; cause: string };

export interface RtkArcSolution {
    references: Record<string, string>;
    epochs: RtkArcEpochSolution[];
    finalState: RtkArcFilterState;
    droppedSats: string[];
    splitCycleSlipArcs: RtkCycleSlipSplitArc[];
    elevationMaskedSats: string[];
    /** Row-major. */
    measurementCovariance: number[];
}

/** State of the sequential filter after the last epoch. */
export interface RtkArcFilterState {
    version: number;
    references: Record<string, string>;
    sdAmbiguityIds: string[];
    baselineM: Vec3;
    sdAmbiguitiesM: number[];
    /** Row-major. */
    information: number[];
    ambiguityPriorSigmaM: number;
    epochCount: number;
    fixedCycles: Record<string, number>;
    fixedM: Record<string, number>;
}

/** Integer search of one update or solve. */
export interface RtkIntegerSearch {
    integerStatus: "Fixed" | "NotFixed";
    integerMethod: string;
    integerRatio: number | undefined;
    integerCandidates: number;
    integerBestScore: number | undefined;
    integerSecondBestScore: number | undefined;
    /** Whether a search over a part of the ambiguities followed one over all of them. */
    partialEnabled: boolean;
    partialFixed: boolean;
    partialFixedAmbiguities: string[];
    partialFreeAmbiguities: string[];
    /** Parts tried one by one, where the search came to that. */
    partialSubsetsEvaluated: number | undefined;
    /** The search over all ambiguities, where one over a part of them followed. */
    fullSet:
        | {
              integerStatus: "Fixed" | "NotFixed";
              integerRatio: number | undefined;
              integerBestScore: number | undefined;
              integerSecondBestScore: number | undefined;
              integerCandidates: number;
              ambiguityOrder: string[];
          }
        | undefined;
    /** Ambiguity ids in the order of the search and of ambiguityCovarianceCycles2. */
    ambiguityOrder: string[];
    floatAmbiguitiesCycles: Record<string, number>;
    /** Row-major. */
    ambiguityCovarianceCycles2: number[];
    /** Taken off an ambiguity in metres before its division by the wavelength. */
    ambiguityOffsetsM: Record<string, number>;
}

export interface RtkArcResidual {
    epochIndex: number;
    satelliteId: string;
    referenceSatelliteId: string;
    ambiguityId: string;
    codeM: number;
    phaseM: number;
    codeSigmaM: number;
    phaseSigmaM: number;
    codeNormalized: number;
    phaseNormalized: number;
}

export interface RtkArcEpochSolution {
    reportedBaselineM: Vec3;
    floatBaselineM: Vec3;
    integerFixed: boolean;
    integerRatio: number;
    newlyFixed: string[];
    fixedIds: string[];
    sdAmbiguitiesM: Record<string, number>;
    fixedDoubleDifferenceIds: string[];
    usedSatelliteIds: string[];
    referenceSatelliteIds: string[];
    elevationMaskedSatelliteIds: string[];
    elevationMaskConverged: boolean;
    releasedHolds: Array<{ ambiguityId: string; reason: "unheldReference" | "incompatibleWavelengths" }>;
    search: RtkIntegerSearch | undefined;
    residuals: RtkArcResidual[];
    geometryQuality: RtkGeometryQuality;
}

export interface RtkStaticArcSolution {
    geometryQuality: RtkGeometryQuality;
    references: Record<string, string>;
    ambiguityIds: string[];
    ambiguitySatellites: Record<string, string>;
    floatSolution: RtkFloatArcSolution;
    fixedSolution: RtkValidatedFixedArcSolution;
    droppedSats: string[];
    splitCycleSlipArcs: RtkCycleSlipSplitArc[];
    elevationMaskedSats: string[];
    elevationMaskConverged: boolean;
}

export interface RtkGeometryQuality {
    tier: "RankDeficient" | "ZeroRedundancy" | "Weak" | "Nominal";
    redundancy: number;
    rank: number;
    conditionNumber: number;
    gdop: number;
    raimCheckable: boolean;
    covarianceValidated: boolean;
}

export interface RtkFloatArcSolution {
    baselineM: Vec3;
    baselineCovarianceM2: [Vec3, Vec3, Vec3];
    ambiguitiesM: Record<string, number>;
    /** Row-major. */
    ambiguityCovarianceM: number[];
    /** Row-major. */
    ambiguityCovarianceInverseM: number[];
    residuals: RtkArcResidual[];
    iterations: number;
    converged: boolean;
    status: "StateTolerance" | "MaxIterations";
    codeRmsM: number;
    phaseRmsM: number;
    weightedRmsM: number;
    nObservations: number;
    geometryQuality: RtkGeometryQuality;
}

export interface RtkFixedArcSolution {
    baselineM: Vec3;
    freeAmbiguitiesM: Record<string, number>;
    fixedAmbiguitiesCycles: Record<string, number>;
    fixedAmbiguitiesM: Record<string, number>;
    residuals: RtkArcResidual[];
    search: RtkIntegerSearch;
    iterations: number;
    converged: boolean;
    status: "StateTolerance" | "MaxIterations";
    codeRmsM: number;
    phaseRmsM: number;
    weightedRmsM: number;
    nObservations: number;
}

export interface RtkResidualValidation {
    thresholdSigma: number;
    maxExclusions: number;
    excludedSats: string[];
    exclusions: Array<{
        epochIndex: number;
        satelliteId: string;
        referenceSatelliteId: string;
        ambiguityId: string;
        kind: "code" | "phase";
        residualM: number;
        sigmaM: number;
        normalizedResidual: number;
        thresholdSigma: number;
    }>;
}

export interface RtkValidatedFixedArcSolution {
    floatSolution: RtkFloatArcSolution;
    fixedSolution: RtkFixedArcSolution;
    residualValidation: RtkResidualValidation | undefined;
    ambiguityIds: string[];
    ambiguitySatellites: Record<string, string>;
}

export interface RtkCycleSlipSplitArc {
    receiver: "base" | "rover";
    satelliteId: string;
    ambiguityId: string;
    startEpochIndex: number;
    endEpochIndex: number;
    nEpochs: number;
}

/**
 * An epoch of a returned arc; solveRtkArc and solveStaticRtkArc take it as it is.
 * predictionEpoch is left out in the arcs of the wide-lane solutions.
 */
export interface RtkArcResultEpoch {
    base: RtkArcResultObservation[];
    rover: RtkArcResultObservation[];
    satellitePositionsM: Record<string, Vec3>;
    /** Left out where the epoch has none of its own and satellitePositionsM holds for both receivers. */
    baseSatellitePositionsM?: Record<string, Vec3>;
    roverSatellitePositionsM?: Record<string, Vec3>;
    velocityMps?: Vec3;
    predictionTimeS?: number;
    predictionEpoch?: ExactEpoch | null;
}

export interface RtkArcResultObservation {
    satelliteId: string;
    ambiguityId: string;
    codeM: number;
    phaseM: number;
    lli?: number;
}

/**
 * An epoch of a returned dual-frequency arc; fixWideLaneRtkArc, prepareIonosphereFreeRtkArc
 * and solveWideLaneFixedRtkArc take it as it is. gapEpoch and predictionEpoch are left out in
 * the arcs of the wide-lane solutions.
 */
export interface RtkDualFrequencyArcResultEpoch {
    jdWhole: number;
    jdFraction: number;
    epochSortKey?: string;
    gapTimeS?: number;
    observations: Array<{
        satelliteId: string;
        base: RtkDualFrequencyResultObservation;
        rover: RtkDualFrequencyResultObservation;
    }>;
    satellitePositionsM: Record<string, Vec3>;
    /** Left out where the epoch has none of its own and satellitePositionsM holds for both receivers. */
    baseSatellitePositionsM?: Record<string, Vec3>;
    roverSatellitePositionsM?: Record<string, Vec3>;
    velocityMps?: Vec3;
    predictionTimeS?: number;
    gapEpoch?: ExactEpoch | null;
    predictionEpoch?: ExactEpoch | null;
}

export interface RtkDualFrequencyResultObservation {
    ambiguityId: string;
    p1M: number;
    p2M: number;
    phi1Cycles: number;
    phi2Cycles: number;
    f1Hz: number;
    f2Hz: number;
    lli1?: number;
    lli2?: number;
}

/** A phase observable without a carrier frequency; its satellite is left out of the epoch. */
export interface RtkUnresolvedCarrier {
    receiver: "base" | "rover";
    epochIndex: number;
    satelliteId: string;
    observableCode: string;
}

/** Arc that buildRinexRtkArc returns. */
export interface RtkRinexArc {
    epochs: RtkArcResultEpoch[];
    wavelengthsM: Record<string, number>;
    offsetsM: Record<string, number>;
    skippedEpochCount: number;
    unresolvedCarriers: RtkUnresolvedCarrier[];
}

/** Arc that buildDualFrequencyRinexRtkArc returns. */
export interface RtkRinexDualFrequencyArc {
    epochs: RtkDualFrequencyArcResultEpoch[];
    skippedEpochCount: number;
    unresolvedCarriers: RtkUnresolvedCarrier[];
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface RtkDualFrequencyObservation {
    ambiguityId: string;
    p1M: number;
    p2M: number;
    phi1Cycles: number;
    phi2Cycles: number;
    f1Hz: number;
    f2Hz: number;
    lli1?: number | null;
    lli2?: number | null;
}

export interface RtkDualFrequencySatelliteObservation {
    satelliteId: string;
    base: RtkDualFrequencyObservation;
    rover: RtkDualFrequencyObservation;
}

export interface RtkDualFrequencyArcEpoch {
    jdWhole: number;
    jdFraction: number;
    epochSortKey?: string | null;
    gapTimeS?: number | null;
    observations: RtkDualFrequencySatelliteObservation[];
    satellitePositionsM: Record<string, Vec3>;
    baseSatellitePositionsM?: Record<string, Vec3> | null;
    roverSatellitePositionsM?: Record<string, Vec3> | null;
    velocityMps?: Vec3 | null;
    predictionTimeS?: number | null;
    gapEpoch?: ExactEpoch | null;
    predictionEpoch?: ExactEpoch | null;
}

export interface RtkWideLaneArcConfig {
    baseM: Vec3;
    reference?: { mode?: "auto" | "satellite" | "perSystem" | null; satellite?: string | null; references?: Record<string, string> | null } | null;
    options?: RtkWideLaneOptions | null;
    cycleSlip?: RtkDualCycleSlipConfig | null;
}

/** Controls of the wide-lane estimate. */
export interface RtkWideLaneOptions {
    /** Least number of epochs of a wide-lane arc. Defaults to 10. */
    minEpochs?: number | null;
    /** Largest distance of the mean from an integer, in cycles. Defaults to 0.5. */
    toleranceCycles?: number | null;
    /** Leave out an arc with fewer epochs instead of failing. Defaults to true. */
    skipShortFragments?: boolean | null;
}

/** Search for cycle slips in two frequencies. */
export interface RtkDualCycleSlipConfig {
    /** Defaults to "splitArc". */
    policy?: RtkCycleSlipPolicy | null;
    options?: { gfThresholdM?: number | null; mwThresholdCycles?: number | null; minArcGapS?: number | null } | null;
}

export type RtkNoAziPcvSample = [number, number] | { zenithDeg: number; valueM: number };
export type RtkAziPcvSample = [number, number, number] | { azimuthDeg: number; zenithDeg: number; valueM: number };

/** A solve takes the table by azimuth where there is one, else the one by elevation, and throws without any. For an antenna with an offset only, state noaziPcvM: [[0, 0], [90, 0]]. */
export interface RtkReceiverAntennaCalibration {
    pcoNeuM: Vec3;
    noaziPcvM?: RtkNoAziPcvSample[] | null;
    aziPcvM?: RtkAziPcvSample[] | null;
}

export interface RtkReceiverAntennaCorrections {
    base: RtkReceiverAntennaCalibration;
    rover: RtkReceiverAntennaCalibration;
}

/** A static solve has no filter: it uses floatOnlySystems and receiverAntennaCorrections and refuses other values that differ from the defaults. */
export interface RtkUpdateOptions {
    holdSigmaM?: number | null;
    positionTolM?: number | null;
    ambiguityTolM?: number | null;
    maxIterations?: number | null;
    processNoiseBaselineSigmaM?: number | null;
    dynamicsModel?: "constantPosition" | "velocityPropagated" | null;
    floatOnlySystems?: string[] | null;
    reportResiduals?: boolean | null;
    receiverAntennaCorrections?: RtkReceiverAntennaCorrections | null;
    arArmingSigmaM?: number | null;
    ratioThreshold?: number | null;
}

export interface RtkWideLaneFixedArcStaticConfig {
    wideLane: RtkWideLaneArcConfig;
    ionosphereFree: RtkIonosphereFreeArcConfig;
    solve: { mode: "static"; config: RtkStaticArcConfig };
}

export interface RtkWideLaneFixedArcSequentialConfig {
    wideLane: RtkWideLaneArcConfig;
    ionosphereFree: RtkIonosphereFreeArcConfig;
    solve: { mode: "sequential"; config: RtkArcConfig };
}

export type RtkWideLaneFixedArcConfig =
    | RtkWideLaneFixedArcStaticConfig
    | RtkWideLaneFixedArcSequentialConfig;

export interface RtkWideLaneCombinedConfig {
    baseM: Vec3;
    reference?: { mode?: "auto" | "satellite" | "perSystem" | null; satellite?: string | null; references?: Record<string, string> | null } | null;
    model?: RtkMeasModel | null;
    initialBaselineM?: Vec3 | null;
    baselinePriorSigmaM?: number | null;
    ambiguityPriorSigmaM?: number | null;
    wideLaneOptions?: RtkWideLaneOptions | null;
    cycleSlip?: RtkDualCycleSlipConfig | null;
    /** Remove the modelled tropospheric delay of each baseline end. Defaults to true. */
    applyTroposphere?: boolean | null;
    updateOpts?: RtkUpdateOptions | null;
    /** Preprocessing of the ionosphere-free arc. */
    preprocessing?: RtkArcPreprocessing | null;
    /** As in RtkArcConfig, for the ionosphere-free arc. */
    minAmbiguityEpochs?: number | null;
    opts?: RtkValidatedFixedOptions | null;
}

export interface RtkWideLaneCombinedMetadata {
    integerMethod: "wideLaneNarrowLaneLambda";
    wideLaneFixed: boolean;
    wideLaneAmbiguitiesCycles: Record<string, number>;
    droppedCycleSlipSats: string[];
    splitCycleSlipArcs: RtkCycleSlipSplitArc[];
}

export interface RtkWideLaneSequentialMetadata {
    integerMethod: "wideLaneNarrowLaneSequential";
    wideLaneFixed: boolean;
    wideLaneAmbiguitiesCycles: Record<string, number>;
    droppedCycleSlipSats: string[];
    splitCycleSlipArcs: RtkCycleSlipSplitArc[];
}

export interface RtkWideLaneArcResult {
    geometryQuality: RtkGeometryQuality;
    references: Record<string, string>;
    wideLaneCycles: Record<string, number>;
    epochs: RtkDualFrequencyArcResultEpoch[];
    droppedSats: string[];
    splitCycleSlipArcs: RtkCycleSlipSplitArc[];
}

export type RtkWideLaneFixedResult = RtkWideLaneArcResult;

/** A static combined wide-lane / ionosphere-free solution. */
export interface RtkWideLaneCombinedResult {
    mode: "static";
    wideLane: RtkWideLaneArcResult;
    ionosphereFree: RtkIonosphereFreeArcResult;
    solution: RtkStaticArcSolution;
    metadata: RtkWideLaneCombinedMetadata;
    floatBaselineM: Vec3;
    fixedBaselineM: Vec3;
    integerStatus: "Fixed" | "NotFixed";
    integerRatio: number | undefined;
    wideLaneFixed: boolean;
    wideLaneAmbiguitiesCycles: Record<string, number>;
}

/** A sequential combined wide-lane / ionosphere-free solution. */
export interface RtkWideLaneFixedSequentialArcResult {
    mode: "sequential";
    wideLane: RtkWideLaneArcResult;
    ionosphereFree: RtkIonosphereFreeArcResult;
    solution: RtkArcSolution;
    metadata: RtkWideLaneSequentialMetadata;
    finalBaselineM: Vec3;
    wideLaneFixed: boolean;
    wideLaneAmbiguitiesCycles: Record<string, number>;
}

export type RtkWideLaneFixedArcResult =
    | RtkWideLaneCombinedResult
    | RtkWideLaneFixedSequentialArcResult;

export interface RtkIonosphereFreeArcConfig {
    baseM: Vec3;
    initialBaselineM?: Vec3 | null;
    reference?: { mode?: "auto" | "satellite" | "perSystem" | null; satellite?: string | null; references?: Record<string, string> | null } | null;
    /** Remove the modelled tropospheric delay of each baseline end. Defaults to true. */
    applyTroposphere?: boolean | null;
}

export interface RtkIonosphereFreeArcResult {
    references: Record<string, string>;
    epochs: RtkArcResultEpoch[];
    wavelengthsM: Record<string, number>;
    offsetsM: Record<string, number>;
}

export interface PppCivil {
    year: number;
    month: number;
    day: number;
    hour: number;
    minute: number;
    second: number;
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface PppObservation {
    satelliteId: string;
    ambiguityId: string;
    codeM: number;
    phaseM: number;
    freq1Hz?: number | null;
    freq2Hz?: number | null;
    glonassChannel?: number | null;
    /** RINEX 3.04 signal codes ("1C" or "C1C") of the two pseudoranges and two carrier phases. */
    signals?: PppObservationSignals | null;
}

export interface PppObservationSignals {
    code1: string;
    code2: string;
    phase1: string;
    phase2: string;
}

/** The iteration cap and convergence tolerances a PPP float solve ran with. */
export interface PppAppliedSolveOptions {
    maxIterations: number;
    positionToleranceM: number;
    clockToleranceM: number;
    ambiguityToleranceM: number;
    ztdToleranceM: number;
}

export interface PppObservationRef {
    epochIndex: number;
    ambiguityId: string;
}

export interface PppEpoch {
    /**
     * The receive time as a civil label. It has to be the instant of tRxJ2000S, in the
     * time scale of the ephemeris or in GPS time, UTC, BeiDou time or TAI. Another
     * instant is refused with a RangeError.
     */
    civil: PppCivil;
    jdWhole: number;
    jdFraction: number;
    tRxJ2000S: number;
    observations: PppObservation[];
}

/** Further properties are ignored, and so is a misspelled optional one. */
export interface PppFloatState {
    positionM: Vec3;
    clocksM: number[];
    ambiguitiesM: Record<string, number>;
    ztdM?: number | null;
    tropoGradientNorthM?: number | null;
    tropoGradientEastM?: number | null;
    residualIonosphereM?: Record<string, number> | null;
}

/**
 * The noise of the code and phase observations: for each either the standard
 * deviation in metres or the weight, its inverse. Stating both for one is refused.
 * Without them the solve takes 1 m for the code and 0.01 m for the phase.
 */
export interface PppWeights {
    codeSigmaM?: number | null;
    phaseSigmaM?: number | null;
    codeWeight?: number | null;
    phaseWeight?: number | null;
    /** Multiplies the weights by the sine of the elevation. Off by default. */
    elevationWeighting?: boolean | null;
}

export interface PppTroposphere {
    /**
     * Off by default. The weather and vmf1 are refused with a TypeError unless
     * this is stated, as true to use them or as false to leave them unused.
     */
    enabled?: boolean | null;
    estimateZtd?: boolean | null;
    estimateTropoGradients?: boolean | null;
    /**
     * State all three weather values or none; a part of them and three zeros are
     * refused. Without them the solve takes the standard atmosphere at the height
     * of the receiver.
     */
    pressureHpa?: number | null;
    temperatureK?: number | null;
    relativeHumidity?: number | null;
    vmf1?: Array<{ mjd: number; ah: number; aw: number }> | null;
}

export interface PppSolveOptions {
    maxIterations?: number | null;
    positionToleranceM?: number | null;
    clockToleranceM?: number | null;
    ambiguityToleranceM?: number | null;
    ztdToleranceM?: number | null;
}

export interface PppFloatConfig {
    weights?: PppWeights | null;
    tropo?: PppTroposphere | null;
    options?: PppSolveOptions | null;
    elevationCutoffDeg?: number | null;
    residualScreen?: boolean | null;
    /**
     * Estimate one residual ionosphere delay per arc. The states sum to zero over
     * the arcs that common epochs connect, and the clocks hold their mean. An arc
     * whose satellite motion does not determine the position is refused.
     */
    estimateResidualIonosphere?: boolean | null;
    rangeCorrections?: PppRangeCorrections | null;
}

export interface PppFixedAmbiguity {
    wavelengthsM: Record<string, number>;
    offsetsM: Record<string, number>;
    ratioThreshold?: number | null;
}

export interface PppFixedConfig {
    ambiguity: PppFixedAmbiguity;
    weights?: PppWeights | null;
    tropo?: PppTroposphere | null;
    options?: PppSolveOptions | null;
    elevationCutoffDeg?: number | null;
    /**
     * Only false: a fixed solve refuses true, and a float solution that estimated
     * these states, because the ambiguities are then not integers.
     */
    estimateResidualIonosphere?: boolean | null;
    rangeCorrections?: PppRangeCorrections | null;
}

export interface PppAutoInitOptions {
    initialGuess?: { positionM: Vec3; clockM: number } | null;
    sppInitialGuess?: Vec4 | null;
    /**
     * Correct the troposphere in the SPP seed. When left out, the seed does what
     * the PPP solve does, with its weather. A stated true takes sppMet or, without
     * it, the standard atmosphere at the height of the receiver.
     */
    sppTroposphere?: boolean | null;
    /** Refused with a TypeError unless sppTroposphere is stated. */
    sppMet?: SurfaceMetInput | null;
    /** Limits of the SPP seed solutions and their coarse search. */
    sppPolicy?: {
        maxPdop?: number | null;
        maxGdop?: number | null;
        minPlausibleRadiusM?: number | null;
        maxPlausibleRadiusM?: number | null;
        maxConvergedResidualRmsM?: number | null;
        coarseSearchSeeds?: number | null;
    } | null;
}

export interface PppResidual {
    /** Input epoch index. */
    epochIndex: number;
    satelliteId: string;
    ambiguityId: string;
    codeM: number;
    phaseM: number;
    codeWeight: number;
    phaseWeight: number;
}

export interface PppTemporalCorrelation {
    lag1Autocorrelation: number;
    decorrelationTimeEpochs: number;
    decorrelationTimeS: number | null;
    nominalSampleCount: number;
    effectiveSampleCount: number;
    varianceInflationFactor: number;
    arcsUsed: number;
}

export type PppScalarMap = Record<string, number>;

export type NdmTextIssue =
    | "lineBreak"
    | "surroundingWhitespace"
    | "interiorWhitespace"
    | "keywordSeparator"
    | "xmlIllegalCharacter"
    | "empty"
    | "detachedComment"
    | "repeatedParameter"
    | "commentNotCarried";

/** The detail of an OmmError, OpmError, OemError or CdmError. Fields the kind does not carry are null. */
export interface NdmErrorDetail {
    kind:
        | "MALFORMED_DOCUMENT"
        | "MISSING_ONE_OF"
        | "MISSING_FIELD"
        | "INVALID_FIELD"
        | "FIELD"
        | "EPOCH"
        | "DUPLICATE_FIELD"
        | "UNKNOWN_FIELD"
        | "CSV_COLUMN_COUNT"
        | "CSV_EMPTY_BLOCK"
        | "MALFORMED_LINE"
        | "UNIT_MISMATCH"
        | "MULTIPLE_MESSAGES"
        | "IN_RECORD"
        | "CSV_COLUMN_ORDER"
        | "INCOMPATIBLE_METADATA"
        | "UNWRITABLE_TEXT"
        | "INCOMPLETE_STATE_VECTOR"
        | "MALFORMED_XML"
        | "UNEXPECTED_OBJECT_COUNT"
        | "UNKNOWN_OBJECT"
        | "REPEATED_OBJECT"
        | "HARD_BODY_RADIUS_COMMENT";
    message: string;
    /** Encoding named by MALFORMED_DOCUMENT. */
    format: string | null;
    /** Zero-based parser byte offset, when known. */
    byteOffset: number | null;
    /** Alternative keywords named by MISSING_ONE_OF. */
    fields: string[] | null;
    field: string | null;
    /** Refused text or parser diagnostic for MALFORMED_DOCUMENT. */
    value: string | null;
    /** The validation category of INVALID_FIELD, or an NdmTextIssue for UNWRITABLE_TEXT. */
    issue: string | null;
    line: number | null;
    unit: string | null;
    expectedUnit: string | null;
    first: string | null;
    second: string | null;
    count: number | null;
    expectedCount: number | null;
    index: number | null;
    source: NdmErrorDetail | null;
}

export interface OmmSpacecraft {
    comments?: string[];
    massKg?: number | null;
    solarRadAreaM2?: number | null;
    solarRadCoeff?: number | null;
    dragAreaM2?: number | null;
    dragCoeff?: number | null;
}

export interface OmmSpacecraftInput extends Omit<OmmSpacecraft, "comments"> {
    comments?: string[] | null;
}

export interface OmmCovariance {
    comments?: string[];
    covRefFrame?: string | null;
    /** The 21 lower-triangle values CX_X, CY_X, CY_Y, ... CZ_DOT_Z_DOT as read. */
    lowerTriangle: number[];
}

export interface OmmCovarianceInput extends Omit<OmmCovariance, "comments"> {
    comments?: string[] | null;
}

export interface OmmUserDefined {
    parameter: string;
    value: string;
}

export interface OmmComments {
    header?: string[];
    metadata?: string[];
    meanElements?: string[];
    tleParameters?: string[];
    userDefined?: string[];
}

export interface OmmCommentsInput {
    header?: string[] | null;
    metadata?: string[] | null;
    meanElements?: string[] | null;
    tleParameters?: string[] | null;
    userDefined?: string[] | null;
}

export interface OmmMeta {
    ccsdsOmmVers?: string | null;
    classification?: string | null;
    creationDate?: string | null;
    originator?: string | null;
    messageId?: string | null;
    objectName?: string | null;
    objectId?: string | null;
    centerName?: string | null;
    refFrame?: string | null;
    refFrameEpoch?: string | null;
    timeSystem?: string | null;
    meanElementTheory?: string | null;
    semiMajorAxisKm?: number | null;
    gmKm3S2?: number | null;
    spacecraft?: OmmSpacecraftInput | null;
    ephemerisType?: number | null;
    classificationType?: string | null;
    elementSetNo?: number | null;
    revAtEpoch?: number | null;
    bstar?: number | null;
    btermM2Kg?: number | null;
    meanMotionDot?: number | null;
    meanMotionDdot?: number | null;
    agomM2Kg?: number | null;
    covariance?: OmmCovarianceInput | null;
    userDefined?: OmmUserDefined[] | null;
    comments?: OmmCommentsInput | null;
}

/**
 * A TEME state sample for TLE fitting.
 * Further properties are ignored, and so is a misspelled optional one.
 */
export interface TleFitSample {
    /** Split Julian date. */
    epoch: [number, number];
    /** TEME position in kilometres. */
    positionTemeKm: [number, number, number];
    /** TEME velocity in kilometres per second. */
    velocityTemeKmS?: [number, number, number] | null;
}
/** Options for fitting TLE elements to samples. */
export interface TleFitConfig {
    /** Epoch selection. */
    epoch?: "midpoint" | "first" | "last" | "sample" | null;
    /** Index for sample epoch selection. */
    epochSampleIndex?: number | null;
    /** Explicit split Julian date. */
    epochJd?: [number, number] | null;
    /** Estimate B*. */
    fitBstar?: boolean | null;
    /** Initial B* value. */
    bstarSeed?: number | null;
    /** Include velocities in the fit. */
    useVelocity?: boolean | null;
    /** Velocity residual weight in seconds. */
    velocityWeightS?: number | null;
    /** Sample weights. */
    weights?: number[] | null;
    /** SGP4 operations mode. */
    opsMode?: string | null;
    /** Cost convergence tolerance. */
    ftol?: number | null;
    /** Step convergence tolerance. */
    xtol?: number | null;
    /** Gradient convergence tolerance. */
    gtol?: number | null;
    /** Maximum function evaluations. */
    maxNfev?: number | null;
    /** Parameter scaling. */
    xScale?: "unit" | "jac" | number[] | null;
    /** Method of the trust-region step. Default "minpackLmpar". */
    subproblem?: TrustRegionSubproblemLike | null;
    /** Robust loss. */
    loss?: string | null;
    /** Loss scale. */
    fScale?: number | null;
    /** Metadata for the fitted record. */
    metadata?: {
        catalogNumber?: number | null;
        classification?: string | null;
        internationalDesignator?: string | null;
        elementSetNumber?: number | null;
        revAtEpoch?: number | null;
        objectName?: string | null;
    } | null;
    /** CCSDS creation date and originator for the fitted OMM. */
    ommHeader?: {
        creationDate: string;
        originator: string;
    } | null;
}
/** CelesTrak GP endpoint metadata. */
export interface CelestrakGpSourceEntry {
    /** URI scheme. */
    protocol: string;
    /** Source host. */
    host: string;
    /** Endpoint URL. */
    rootUrl: string;
}
/** NAVCEN constellation page metadata. */
export interface NavcenSourceEntry {
    /** URI scheme. */
    protocol: string;
    /** Source host. */
    host: string;
    /** Page URL. */
    rootUrl: string;
}
/** GP endpoint selector. */
export type CelestrakGpQuery =
    | { kind: "group" | "internationalDesignator" | "name"; value: string }
    | { kind: "catalogNumber"; value: number }
    | { kind: "special"; value: CelestrakGpSpecial };
/** Fixed-column TLE values. */
export interface TleElements {
    /** Catalog field as written. */
    catalogNumber: string;
    /** Classification field. */
    classification: string;
    /** Launch designator. */
    internationalDesignator: string;
    /** Full epoch year. */
    epochYear: number;
    /** Fractional day of year. */
    epochDayOfYear: number;
    /** First mean-motion derivative field. */
    meanMotionDot: number;
    /** Second mean-motion derivative field. */
    meanMotionDoubleDot: number;
    /** Original second-derivative text. */
    meanMotionDoubleDotText: string | null;
    /** B* drag term. */
    bstar: number;
    /** Original B* text. */
    bstarText: string | null;
    /** Ephemeris type. */
    ephemerisType: number | null;
    /** Element-set number. */
    elsetNumber: number | null;
    /** Inclination in degrees. */
    inclinationDeg: number;
    /** Right ascension of the ascending node in degrees. */
    raanDeg: number;
    /** Eccentricity. */
    eccentricity: number;
    /** Argument of perigee in degrees. */
    argPerigeeDeg: number;
    /** Mean anomaly in degrees. */
    meanAnomalyDeg: number;
    /** Mean motion in revolutions per day. */
    meanMotion: number;
    /** Revolution number. */
    revNumber: number | null;
}
/** Canonical SGP4 element set. */
export interface ElementSet {
    /** Split Julian date. */
    epoch: [number, number];
    /** B* drag term. */
    bstar: number;
    /** First mean-motion derivative field. */
    meanMotionDot: number | null;
    /** Second mean-motion derivative field. */
    meanMotionDoubleDot: number | null;
    /** Eccentricity. */
    eccentricity: number;
    /** Argument of perigee in degrees. */
    argumentOfPerigeeDeg: number;
    /** Inclination in degrees. */
    inclinationDeg: number;
    /** Mean anomaly in degrees. */
    meanAnomalyDeg: number;
    /** Mean motion in revolutions per day. */
    meanMotionRevPerDay: number;
    /** Right ascension of the ascending node in degrees. */
    rightAscensionDeg: number;
    /** Numeric catalog number. */
    catalogNumber: number | null;
    /** OMM epoch days used for SGP4 initialization. */
    ommEpochDays: number | null;
}
/** Nested detail of a GP rejection. */
export type CelestrakGpRejectionDetail =
    | { message: string; cause: TleErrorCause | NdmErrorDetail }
    | { kind: "unexpectedContent" | "incompleteRecord" | "invalidTleStructure" }
    | { kind: "invalidElementSet"; message: string; cause: Sgp4ErrorCause };
/** Exact source range of one OMM record. */
export interface OmmRecordSpan {
    /** Zero-based record index. */
    index: number;
    /** Starting byte offset. */
    byteStart: number;
    /** Exclusive ending byte offset. */
    byteEnd: number;
    /** One-based source line. */
    line: number;
}
export interface OmmArray {
    spans: OmmRecordSpan[];
    omms: Omm[];
    skipped: Array<{ index: number; reason: NdmErrorDetail }>;
}

export interface OpmMeta {
    ccsdsOpmVers?: string | null;
    classification?: string | null;
    creationDate?: string | null;
    originator?: string | null;
    messageId?: string | null;
    comments?: string[] | null;
    userDefined?: OmmUserDefined[] | null;
    userDefinedComments?: string[] | null;
}

export interface OemMeta {
    ccsdsOemVers?: string | null;
    classification?: string | null;
    creationDate?: string | null;
    originator?: string | null;
    messageId?: string | null;
    comments?: string[] | null;
}

export interface OemMetadataMeta {
    refFrameEpoch?: string | null;
    useableStartTime?: string | null;
    useableStopTime?: string | null;
    interpolation?: string | null;
    interpolationDegree?: number | null;
    comments?: string[] | null;
}

/** A comment placed after \`position\` state lines or covariance matrices of its segment. */
export interface OemComment {
    position: number;
    text: string;
}

export interface OemSkippedState {
    /** One-based line number. */
    line: number;
    /** Zero-based segment index. */
    segment: number;
    text: string;
    reason: "itemCount" | "invalidField";
    itemCount: number | null;
    field: string | null;
    issue: string | null;
}

export interface CdmOdParameters {
    comments?: string[];
    timeLastobStart?: string | null;
    timeLastobEnd?: string | null;
    recommendedOdSpanD?: number | null;
    actualOdSpanD?: number | null;
    obsAvailable?: number | null;
    obsUsed?: number | null;
    tracksAvailable?: number | null;
    tracksUsed?: number | null;
    residualsAcceptedPct?: number | null;
    weightedRms?: number | null;
}

export interface CdmOdParametersInput extends Omit<CdmOdParameters, "comments"> {
    comments?: string[] | null;
}

export interface CdmAdditionalParameters {
    comments?: string[];
    areaPcM2?: number | null;
    areaDrgM2?: number | null;
    areaSrpM2?: number | null;
    massKg?: number | null;
    cdAreaOverMassM2Kg?: number | null;
    crAreaOverMassM2Kg?: number | null;
    thrustAccelerationMS2?: number | null;
    sedrWKg?: number | null;
}

export interface CdmAdditionalParametersInput extends Omit<CdmAdditionalParameters, "comments"> {
    comments?: string[] | null;
}

export interface CdmObjectMeta {
    objectDesignator?: string | null;
    catalogName?: string | null;
    objectName?: string | null;
    internationalDesignator?: string | null;
    objectType?: string | null;
    operatorContactPosition?: string | null;
    operatorOrganization?: string | null;
    operatorPhone?: string | null;
    operatorEmail?: string | null;
    ephemerisName?: string | null;
    covarianceMethod?: string | null;
    maneuverable?: string | null;
    orbitCenter?: string | null;
    refFrame?: string | null;
    gravityModel?: string | null;
    atmosphericModel?: string | null;
    nBodyPerturbations?: string | null;
    solarRadPressure?: string | null;
    earthTides?: string | null;
    intrackThrust?: string | null;
    velocityCovarianceRtn?: number[] | Float64Array | null;
    dragCovarianceRtn?: number[] | Float64Array | null;
    srpCovarianceRtn?: number[] | Float64Array | null;
    thrustCovarianceRtn?: number[] | Float64Array | null;
    metadataComments?: string[] | null;
    odParameters?: CdmOdParametersInput | null;
    additionalParameters?: CdmAdditionalParametersInput | null;
    stateComments?: string[] | null;
    covarianceComments?: string[] | null;
}

export interface CdmMeta {
    ccsdsCdmVers?: string | null;
    comments?: string[] | null;
    creationDate?: string | null;
    originator?: string | null;
    messageFor?: string | null;
    messageId?: string | null;
    relativeComments?: string[] | null;
    tca?: string | null;
    missDistanceM?: number | null;
    relativeSpeedMS?: number | null;
    relativePositionRtnM?: [number | null, number | null, number | null] | null;
    relativeVelocityRtnMS?: [number | null, number | null, number | null] | null;
    startScreenPeriod?: string | null;
    stopScreenPeriod?: string | null;
    screenVolumeFrame?: string | null;
    screenVolumeShape?: string | null;
    screenVolumeM?: [number | null, number | null, number | null] | null;
    screenEntryTime?: string | null;
    screenExitTime?: string | null;
    collisionProbability?: number | null;
    collisionProbabilityMethod?: string | null;
    hardBodyRadiusM?: number | null;
}

export interface BiasLookup {
    status:
        | "available"
        | "absent"
        | "unsupportedScale"
        | "ambiguous"
        | "carrierFrequencyRequired"
        | "invalidCarrierFrequency"
        | "carrierFrequencyUnknown"
        | "undefinedSlopeReference"
        | "invalidEpoch"
        | (string & {});
    /** Set only when status is "available". */
    value: number | null;
    /** Indices into BiasSet.records. */
    records: number[];
    overridden: number[];
    productScale: string | null;
    queryScale: string | null;
    observable: string | null;
}

export type BiasDepartureDetail =
    | { kind: "headerLayout"; reason: string }
    | { kind: "otherVersion"; version: string }
    | { kind: "missingFooter" }
    | { kind: "contentAfterFooter"; line: number }
    | { kind: "unexpectedControlLine"; line: number }
    | { kind: "unclosedBlock"; name: string; line: number }
    | { kind: "unopenedBlockEnd"; name: string; line: number }
    | { kind: "mismatchedBlockEnd"; open: string; close: string; line: number }
    | { kind: "nestedBlock"; open: string; inner: string; line: number }
    | { kind: "missingBlock"; name: string }
    | { kind: "unknownBlock"; name: string; line: number }
    | { kind: "blockStartSuffix"; line: number }
    | { kind: "dataOutsideBlock"; line: number }
    | { kind: "missingDeclaration"; keyword: string }
    | { kind: "unsupportedBiasMode"; line: number; label: string }
    | { kind: "nonStandardTimeSystem"; line: number; label: string }
    | { kind: "headerModeMismatch"; header: string; description: "absolute" | "relative" | "unspecified" }
    | { kind: "unknownDcbTimeSystem"; line: number; label: string }
    | { kind: "estimateCountMismatch"; declared: number; solutionRows: number }
    | { kind: "other"; message: string };

export type BiasNoticeDetail =
    | { kind: "departure"; departure: BiasDepartureDetail }
    | { kind: "invalidUtf8"; line: number }
    | { kind: "repeatedDeclaration"; line: number; keyword: string }
    | { kind: "conflictingDeclaration"; line: number; keyword: string }
    | { kind: "overlap"; first: number; second: number }
    | { kind: "dcbTimeSystemAssumed" }
    | { kind: "dcbTimeSystemAlias"; line: number; label: string }
    | { kind: "unknown"; message: string };

export type BiasErrorDetail =
    | { kind: "invalidInput"; field: string; reason: string }
    | { kind: "invalidEpoch" }
    | { kind: "unknownObservable"; code: string }
    | { kind: "unsupportedVersion"; version: string }
    | { kind: "missingDcbMetadata" }
    | { kind: "missingClockReference" }
    | { kind: "missingWriterMetadata"; field: string }
    | { kind: "utf8" }
    | { kind: "departure"; departure: BiasDepartureDetail }
    | { kind: "invalidUtf8Line"; line: number }
    | { kind: "unsupportedTimeSystem"; scale: string | null }
    | { kind: "dcbRecordMismatch"; record: number; field: string };

export interface BiasError extends Error {
    readonly name: "BiasError";
    readonly detail: BiasErrorDetail;
}

export interface BiasSet {
    /** Structured parser findings; notices remains the legacy string view. */
    readonly noticeDetails: BiasNoticeDetail[];
}

export interface RinexNavDiagnostic {
    /** One-based line number. */
    line: number;
    satellite: string;
    message: string;
}

export interface RinexNavOtherBlock {
    line: number;
    satellite: string;
    messageToken: string | null;
    kind: string;
}

export interface SbasSkippedLine {
    line: number;
    kind: "blank" | "comment" | "nonRecord";
}

export interface SbasRefusedLine {
    line: number;
    reason: "ambiguousWeek" | "checksumMismatch" | (string & {});
    week: number | null;
    written: number | null;
    computed: number | null;
}

export interface SbasDeparture {
    kind: "unrecognizedPreamble" | "declaredMessageType" | (string & {});
    message: string;
    preamble: number | null;
    declared: number | null;
    carried: number | null;
    line: number | null;
}

/** The side of the UT1 table an instant outside it lies on. */
export type Ut1DegradeReason = "beforeCoverage" | "afterCoverage";

/** A result computed under a UT1 validity policy with the departure from the UT1 table it accepted. */
export interface Ut1Validated<T> {
    value: T;
    ut1Degraded: Ut1DegradeReason | null;
}

/** The row class of a space-weather sample, least trusted last. */
export type SpaceWeatherClass =
    | "observed"
    | "interpolated"
    | "notObserved"
    | "dailyPredicted"
    | "monthlyPredicted";

/**
 * A space-weather lookup policy: "default", "lenient", or the default policy
 * with the named fields overridden. Unknown keys are refused.
 */
export type SpaceWeatherPolicyInput =
    | "default"
    | "lenient"
    | {
          allowInterpolated?: boolean | null;
          allowNotObserved?: boolean | null;
          allowDailyPredicted?: boolean | null;
          allowMonthlyPredicted?: boolean | null;
          requireGeomagnetic?: boolean | null;
      };

/**
 * A space-weather source for atmospheric drag: a parsed table, a table paired
 * with a lookup policy, or fixed solar/geomagnetic indices.
 */
export type SpaceWeatherSourceInput =
    | SpaceWeatherTable
    | { table: SpaceWeatherTable; policy?: SpaceWeatherPolicyInput | null }
    | { f107?: number | null; f107a?: number | null; ap?: number | null };

/** The seven-element NRLMSISE-00 Ap history at an epoch. */
export interface SpaceWeatherApHistory {
    ap: number[];
    class: SpaceWeatherClass;
    apDefaulted: boolean;
    binsFromDailyAp: number;
}

/** Count of every physical line of a bias product by what the reader made of it. */
export interface BiasLineCounts {
    lines: number;
    headerFooter: number;
    comments: number;
    blank: number;
    blockDelimiters: number;
    infoRows: number;
    records: number;
    skipped: number;
    blockBody: number;
    other: number;
}

/** Options of the SBAS log readers. */
export interface SbasLogOptions {
    policy?: "strict" | "lenient" | null;
    referenceWeek?: number | null;
}

export type Ut1Validity = "strict" | "permissive";

/**
 * A geodetic station for the observe and meridian-transit functions.
 * Further properties are ignored, and so is a misspelled optional one.
 */
export interface ObserveStation {
    latitudeDeg: number;
    longitudeDeg: number;
    /** Kilometres above the ellipsoid. */
    altitudeKm: number;
}

/** Reduction options of observe; each omitted field takes the engine default. */
export interface ObserveOptions {
    polarMotion?: { xpArcsec: number; ypArcsec: number } | null;
    refraction?: { pressureMbar: number; temperatureC: number } | null;
    deflection?: boolean | null;
    aberration?: boolean | null;
}

/** An equatorial position: right ascension, declination and distance. */
export interface ObserveEquatorial {
    rightAscensionDeg: number;
    rightAscensionHours: number;
    declinationDeg: number;
    distanceKm: number;
}

/** The result of observe, observeSpkBody and their WithValidity variants. */
export interface ObserveResult {
    astrometric: ObserveEquatorial;
    apparentIcrs: ObserveEquatorial;
    apparent: ObserveEquatorial;
    horizontal: { azimuthDeg: number; elevationDeg: number; rangeKm: number };
    hourAngleDeg: number;
    hourAngleHours: number;
    ecliptic: { longitudeDeg: number; latitudeDeg: number; distanceKm: number };
    reduced: boolean;
}

/** One meridian transit: an upper or lower culmination. */
export interface MeridianTransitEvent {
    /** UTC unix microseconds. */
    timeUnixUs: number;
    /** Or, for a kind this binding does not name yet, the engine variant's name. */
    kind: "upper" | "lower" | (string & {});
    altitudeDeg: number;
}

export interface BodyAzEl {
    azimuthDeg: number;
    elevationDeg: number;
    rangeKm: number;
}

export interface MoonIlluminationResult {
    illuminatedFraction: number;
    phaseAngleDeg: number;
}

export interface RejectedTleRecord {
    /** One-based line number of the first rejected line (the name line when there was one). */
    lineNumber: number;
    name: string;
    issue: "invalid" | "missingLine2" | "orphanLine2" | "orphanName";
    message: string;
    detail: TleRecordIssueDetail;
}

export interface Sgp4ExactFloat { decimal: string; bitsHex: string; }
export interface Sgp4ExactInteger { decimal: string; }
export type Sgp4InputErrorKind =
    | "nonFinite" | "notPositive" | "negative" | "outOfRange" | "missing"
    | "floatParse" | "intParse" | "invalidCivilDate" | "invalidCivilTime";
export type Sgp4ErrorCause =
    | { kind: "invalidInput"; field: string; inputKind: Sgp4InputErrorKind; reason: string }
    | { kind: "nonFiniteOutput"; field: string }
    | { kind: "invalidTle"; message: string }
    | { kind: "sgp4"; code: number }
    | { kind: "resonanceStepBudget"; budget: string };
export interface Sgp4ErrorDetail { family: "sgp4"; cause: Sgp4ErrorCause; }
export type TleErrorCause =
    | { kind: "nonAscii" } | { kind: "format" } | { kind: "satelliteMismatch" }
    | { kind: "invalidCatalogNumber"; value: string; reason: string }
    | { kind: "catalogNumberOutOfRange"; catalogNumber: number }
    | { kind: "invalidField"; field: string; reason: string }
    | { kind: "field"; value: string }
    | { kind: "checksumMismatch"; lineLabel: string; expected: number; computed: number }
    | { kind: "checksumNotDigit"; lineLabel: string; found: string; computed: number };
export interface TleErrorDetail { family: "tle"; cause: TleErrorCause; }
export type TleRecordIssueDetail =
    | { kind: "invalid"; message: string; cause: Sgp4ErrorCause }
    | { kind: "missingLine2" } | { kind: "orphanLine2" } | { kind: "orphanName" };
export type DecayLatchedErrorCause =
    | { kind: "decayed"; firstFailingEpochMinutes: Sgp4ExactFloat; requestedEpochMinutes: Sgp4ExactFloat }
    | { kind: "propagation"; message: string; cause: Sgp4ErrorCause };
export type LookAngleErrorCause =
    | { kind: "invalidInput"; field: string; reason: string }
    | { kind: "init" | "propagate"; message: string; cause: Sgp4ErrorCause }
    | { kind: "frameTransform"; message: string; cause: FrameTransformCause };
export interface LookAngleErrorDetail { family: "lookAngle"; cause: LookAngleErrorCause; }
export type PassErrorCause =
    /** sgp4Code is the error code with which SGP4 refused the elements, such as 6 for a decay. */
    | { kind: "invalidInput"; field: string; reason: string; sgp4Code?: number }
    | { kind: "ut1OutsideCoverage"; reason: "beforeCoverage" | "afterCoverage" };
export interface PassErrorDetail { family: "pass"; cause: PassErrorCause; }
export type TrfBackendErrorCause =
    | { kind: "failed"; message: string }
    | { kind: "badDimensions"; expectedM: number; expectedN: number; got: number };
export type TrfErrorCause =
    | { kind: "emptyResidual" } | { kind: "emptyParameters" }
    | { kind: "nonFiniteParameters" } | { kind: "nonFiniteInitialResidual" }
    | { kind: "insufficientRows"; m: number; n: number }
    | { kind: "sizeOverflow"; m: number; n: number }
    | { kind: "degreeOverflow"; degree: number } | { kind: "invalidMaxNfev" }
    | { kind: "invalidFScale"; fScale: Sgp4ExactFloat }
    | { kind: "invalidXScaleLength"; expected: number; got: number }
    | { kind: "invalidXScaleValue"; index: number; value: Sgp4ExactFloat }
    | { kind: "invalidJacobianLength"; expected: number; got: number }
    | { kind: "invalidResidualLength"; expected: number; got: number }
    | { kind: "invalidSliceLength"; what: string; expected: number; got: number }
    | { kind: "invalidSvdOutput"; message: string }
    | { kind: "backend"; cause: TrfBackendErrorCause };
export type TleFitErrorCause =
    | { kind: "ommHeader"; message: string; cause: NdmErrorDetail }
    | { kind: "arcTooShort"; samples: number; needed: number }
    | { kind: "invalidInput"; field: string; reason: string }
    | { kind: "epochsNotIncreasing"; index: number }
    | { kind: "epochOutsideArc" } | { kind: "mixedVelocityPresence" } | { kind: "notElliptical" }
    | { kind: "inclinationNearRetrograde"; inclinationDeg: Sgp4ExactFloat }
    | { kind: "seedPropagation"; epochIndex: number; message: string; cause: Sgp4ErrorCause }
    | { kind: "finalElements"; message: string; cause: Sgp4ErrorCause }
    | { kind: "solver"; message: string; cause: TrfErrorCause }
    | { kind: "solutionInfeasible" }
    | { kind: "didNotConverge"; bestEffortFit: Sgp4BestEffortFit }
    | { kind: "tleEncode"; message: string; cause: TleErrorCause };
export interface TleFitErrorDetail { family: "tleFit"; cause: TleFitErrorCause; }
export type Sgp4ExactJulianDate = [Sgp4ExactFloat, Sgp4ExactFloat];
export interface Sgp4FitElements {
    epoch: Sgp4ExactJulianDate;
    bstar: Sgp4ExactFloat;
    mean_motion_dot: Sgp4ExactFloat | null;
    mean_motion_double_dot: Sgp4ExactFloat | null;
    eccentricity: Sgp4ExactFloat;
    argument_of_perigee_deg: Sgp4ExactFloat;
    inclination_deg: Sgp4ExactFloat;
    mean_anomaly_deg: Sgp4ExactFloat;
    mean_motion_rev_per_day: Sgp4ExactFloat;
    right_ascension_deg: Sgp4ExactFloat;
    catalog_number: Sgp4ExactInteger | null;
    omm_epoch_days: Sgp4ExactFloat | null;
}
export interface Sgp4OmmEpoch {
    year: Sgp4ExactInteger;
    month: Sgp4ExactInteger;
    day: Sgp4ExactInteger;
    hour: Sgp4ExactInteger;
    minute: Sgp4ExactInteger;
    second: Sgp4ExactInteger;
    microsecond: Sgp4ExactInteger;
    femtosecond: Sgp4ExactInteger;
}
export interface Sgp4OmmComments {
    header: string[];
    metadata: string[];
    mean_elements: string[];
    tle_parameters: string[];
    user_defined: string[];
}
export interface Sgp4OmmSpacecraft {
    comments: string[];
    mass_kg: Sgp4ExactFloat | null;
    solar_rad_area_m2: Sgp4ExactFloat | null;
    solar_rad_coeff: Sgp4ExactFloat | null;
    drag_area_m2: Sgp4ExactFloat | null;
    drag_coeff: Sgp4ExactFloat | null;
}
export interface Sgp4OmmCovariance {
    comments: string[];
    cov_ref_frame: string | null;
    lower_triangle: Sgp4ExactFloat[];
}
export interface Sgp4OmmUserDefined { parameter: string; value: string; }
export interface Sgp4FitOmm {
    ccsds_omm_vers: string | null;
    classification: string | null;
    creation_date: string | null;
    originator: string | null;
    message_id: string | null;
    object_name: string | null;
    object_id: string | null;
    center_name: string | null;
    ref_frame: string | null;
    ref_frame_epoch: string | null;
    time_system: string | null;
    mean_element_theory: string | null;
    epoch: Sgp4OmmEpoch;
    mean_motion: Sgp4ExactFloat | null;
    semi_major_axis_km: Sgp4ExactFloat | null;
    eccentricity: Sgp4ExactFloat;
    inclination_deg: Sgp4ExactFloat;
    ra_of_asc_node_deg: Sgp4ExactFloat;
    arg_of_pericenter_deg: Sgp4ExactFloat;
    mean_anomaly_deg: Sgp4ExactFloat;
    gm_km3_s2: Sgp4ExactFloat | null;
    spacecraft: Sgp4OmmSpacecraft | null;
    ephemeris_type: Sgp4ExactInteger | null;
    classification_type: string | null;
    norad_cat_id: Sgp4ExactInteger | null;
    element_set_no: Sgp4ExactInteger | null;
    rev_at_epoch: Sgp4ExactInteger | null;
    bstar: Sgp4ExactFloat | null;
    bterm_m2_kg: Sgp4ExactFloat | null;
    mean_motion_dot: Sgp4ExactFloat | null;
    mean_motion_ddot: Sgp4ExactFloat | null;
    agom_m2_kg: Sgp4ExactFloat | null;
    covariance: Sgp4OmmCovariance | null;
    user_defined: Sgp4OmmUserDefined[];
    comments: Sgp4OmmComments;
    exact_sgp4_epoch: Sgp4ExactJulianDate | null;
    quantize_tle_derived_fields: boolean;
}
export interface Sgp4FitStatistics {
    rms_position_km: Sgp4ExactFloat;
    max_position_km: Sgp4ExactFloat;
    rms_position_axes_km: [Sgp4ExactFloat, Sgp4ExactFloat, Sgp4ExactFloat];
    rms_velocity_km_s: Sgp4ExactFloat | null;
    tle_rms_position_km: Sgp4ExactFloat;
    status: Sgp4ExactInteger;
    nfev: Sgp4ExactInteger;
    njev: Sgp4ExactInteger;
    cost: Sgp4ExactFloat;
    optimality: Sgp4ExactFloat;
    bstar_observable: boolean;
    seed_refine_passes: Sgp4ExactInteger;
}
export interface Sgp4BestEffortFit {
    elements: Sgp4FitElements;
    line1: string;
    line2: string;
    omm: Sgp4FitOmm;
    stats: Sgp4FitStatistics;
}
export interface Sgp4BatchErrorCause {
    kind: "satellitePropagation";
    satelliteIndex: number;
    message: string;
    cause: Sgp4ErrorCause;
}
export interface Sgp4BatchErrorDetail {
    family: "sgp4Batch";
    cause: Sgp4BatchErrorCause;
}
/** Constellation.passes and exactPasses name the satellite whose search fails. */
export interface PassBatchErrorDetail {
    family: "passBatch";
    cause: {
        kind: "satellitePassSearch";
        satelliteIndex: number;
        message: string;
        cause: PassErrorCause;
    };
}
export type Sgp4OperationErrorDetail = Sgp4ErrorDetail | TleErrorDetail | LookAngleErrorDetail | PassErrorDetail | TleFitErrorDetail | Sgp4BatchErrorDetail | PassBatchErrorDetail;
export type Sgp4OperationError = Error & { detail: Sgp4OperationErrorDetail };

export interface DllJitterOptions {
    cn0DbHz: number;
    loopBandwidthHz: number;
    integrationTimeS: number;
    correlatorSpacingChips: number;
    receiverBandwidthHz: number;
}

export interface DllJitterResult {
    seconds: number;
    chips: number;
    meters: number;
    squaringLoss: number;
}

export interface MultipathEnvelopeOptions {
    multipathToDirectRatio: number;
    correlatorSpacingChips: number;
    receiverBandwidthHz: number;
}

export interface MultipathEnvelopePoint {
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
}

export interface TerrainLookupOptions {
    interpolation?: "bilinear" | "nearest" | "nearestPosting" | null;
}

export type TerrainPoint = [number, number] | { longitudeDeg: number; latitudeDeg: number };
/** The earlier name of \`TerrainHeightBatchEntry\`. */
export type TerrainHeightBatchResult = TerrainHeightBatchEntry;
export type TerrainOrthometricBatchResult =
  | { ok: true; orthometricHeightM: { valueM: number }; error: null; detail: null }
  | { ok: false; orthometricHeightM: null; error: string; detail: TerrainLookupErrorDetail };

`;

const topLevelReplacements = [
  [
    "export function scoreOrbit(source: OrbitSource, reference: Sp3, satellites: string[], options: OrbitScoreOptions): OrbitScoreReport;",
    "export function scoreOrbit(source: OrbitSource | PredictedSp3 | BroadcastOrbit | OrbitTrajectory, reference: Sp3, satellites: string[], options: OrbitScoreOptions): OrbitScoreReport;",
  ],
  [
    "export function scoreOrbitWithEarthOrientation(source: OrbitSource, reference: Sp3, satellites: string[], options: OrbitScoreOptions, orientation: Iers2010EarthOrientationProvider): OrbitScoreReport;",
    "export function scoreOrbitWithEarthOrientation(source: OrbitSource | PredictedSp3 | BroadcastOrbit | OrbitTrajectory, reference: Sp3, satellites: string[], options: OrbitScoreOptions, orientation: Iers2010EarthOrientationProvider): OrbitScoreReport;",
  ],
  [
    "export function scoreOrbitWithHermiteReference(source: OrbitSource, reference: Sp3, satellites: string[], options: OrbitScoreOptions, orientation?: Iers2010EarthOrientationProvider | null): OrbitScoreReport;",
    "export function scoreOrbitWithHermiteReference(source: OrbitSource | PredictedSp3 | BroadcastOrbit | OrbitTrajectory, reference: Sp3, satellites: string[], options: OrbitScoreOptions, orientation?: Iers2010EarthOrientationProvider | null): OrbitScoreReport;",
  ],
  [
    "export function fitBroadcastEphemeris(source: EphemerisSource, satellite: string, toe: GnssWeekTow, options?: BroadcastFitOptions | null): BroadcastFit;",
    "export function fitBroadcastEphemeris(source: EphemerisSourceInput, satellite: string, toe: GnssWeekTow, options?: BroadcastFitOptions | null): BroadcastFit;",
  ],
  [
    "export function broadcastRecordFitAccuracy(source: EphemerisSource, record: BroadcastRecordJs, options?: BroadcastFitOptions | null): BroadcastFitAccuracy;",
    "export function broadcastRecordFitAccuracy(source: EphemerisSourceInput, record: BroadcastRecordJs, options?: BroadcastFitOptions | null): BroadcastFitAccuracy;",
  ],
  [
    'export function prepareRtkCycleSlips(epochs: readonly RtkObservationEpoch[], policy?: Exclude<RtkCycleSlipPolicy, "none"> | null): RtkCycleSlipPreparation<RtkObservationEpoch>;',
    'export function prepareRtkCycleSlips<T extends RtkObservationEpoch>(epochs: readonly T[], policy?: Exclude<RtkCycleSlipPolicy, "none"> | null): RtkCycleSlipPreparation<T>;',
  ],
  [
    "export function prepareDualFrequencyRtkCycleSlips(epochs: readonly RtkDualFrequencyObservationEpoch[], config?: RtkDualCycleSlipConfig | null): RtkCycleSlipPreparation<RtkDualFrequencyObservationEpoch>;",
    "export function prepareDualFrequencyRtkCycleSlips<T extends RtkDualFrequencyObservationEpoch>(epochs: readonly T[], config?: RtkDualCycleSlipConfig | null): RtkCycleSlipPreparation<T>;",
  ],
  [
    "export function smoothRtkCode(epochs: readonly RtkObservationEpoch[], hatch_window_cap: number): RtkObservationEpoch[];",
    "export function smoothRtkCode<T extends RtkObservationEpoch>(epochs: readonly T[], hatch_window_cap: number): T[];",
  ],
  [
    "export function eclipseSeasons(trajectory: OrbitAttitudeTrajectory, start_s: number, end_s: number, options?: SeasonOptions | null): EclipseSeason[];",
    "export function eclipseSeasons(trajectory: OrbitAttitudeTrajectory, startS: number, endS: number, options?: SeasonOptions | null): EclipseSeason[];",
  ],
  [
    "export function gnssTurnSeasons(law: GnssAttitudeLaw, trajectory: OrbitAttitudeTrajectory, start_s: number, end_s: number, options?: SeasonOptions | null): GnssTurnSeasons;",
    "export function gnssTurnSeasons(law: GnssAttitudeLaw, trajectory: OrbitAttitudeTrajectory, startS: number, endS: number, options?: SeasonOptions | null): GnssTurnSeasons;",
  ],
  [
    "export function constellationSeasonsSerial(law_indices: Int32Array, laws: GnssAttitudeLaw[], trajectories: OrbitAttitudeTrajectory[], start_s: number, end_s: number, options?: SeasonOptions | null): SatelliteSeasonsResult[];",
    "export function constellationSeasonsSerial(laws: Array<GnssAttitudeLaw | null | undefined>, trajectories: OrbitAttitudeTrajectory[] | ((index: number) => OrbitAttitudeTrajectory), startS: number, endS: number, options?: SeasonOptions | null): SatelliteSeasonsResult[];",
  ],
  [
    "export function assessPrediction(predicted: EphemerisSource, truth: EphemerisSource, satellites: string[], span: PredictionSpan, options?: PredictionQualityOptions | null, grid?: ReceiverGrid | null): PredictionQualityReport;",
    "export function assessPrediction(predicted: EphemerisSourceInput, truth: EphemerisSourceInput, satellites: string[], span: PredictionSpan, options?: PredictionQualityOptions | null): PredictionQualityReport;",
  ],
  [
    "export function predictionContinuity(earlier: EphemerisSource, later: EphemerisSource, satellites: string[], span: PredictionSpan, options?: PredictionQualityOptions | null, grid?: ReceiverGrid | null): PredictionContinuityReport;",
    "export function predictionContinuity(earlier: EphemerisSourceInput, later: EphemerisSourceInput, satellites: string[], span: PredictionSpan, options?: PredictionQualityOptions | null): PredictionContinuityReport;",
  ],
  [
    "export function postEventBroadcastSeed(broadcast: BroadcastEphemeris, event: SatelliteEvent, epoch_j2000_s?: number | null, options?: BroadcastEventOptions | null): PostEventSeed;",
    "export function postEventBroadcastSeed(broadcast: BroadcastEphemeris, event: SatelliteEvent, epochJ2000S?: number | null, options?: BroadcastEventOptions | null): PostEventSeed;",
  ],
  ["export function sourceSolveModeToa(): string;", 'export function sourceSolveModeToa(): "toa";'],
  [
    "export function sourceSolveModeTdoa(reference_sensor: number): any;",
    'export function sourceSolveModeTdoa(referenceSensor: number): { mode: "tdoa"; referenceSensor: number };',
  ],
  [
    "export function locateSource(sensors: any, arrival_times_s: any, propagation_speed_m_s: number, options: any): any;",
    "export function locateSource(sensors: SourceSensor[], arrivalTimesS: number[] | Float64Array, propagationSpeedMS: number, options?: SourceLocateOptions | null): SourceSolution;",
  ],
  [
    "export function closedFormInitialGuess(sensors: any, arrival_times_s: any, propagation_speed_m_s: number, mode: any): any;",
    "export function closedFormInitialGuess(sensors: SourceSensor[], arrivalTimesS: number[] | Float64Array, propagationSpeedMS: number, mode: SourceSolveMode): SourceInitialGuess;",
  ],
  [
    "export function chanHoInitialGuess(sensors: any, arrival_times_s: any, propagation_speed_m_s: number, mode: any): any;",
    "export function chanHoInitialGuess(sensors: SourceSensor[], arrivalTimesS: number[] | Float64Array, propagationSpeedMS: number, mode: SourceSolveMode): SourceInitialGuess;",
  ],
  [
    "export function loadSp3(bytes: Uint8Array, gap_threshold_factor?: number | null): Sp3;",
    "export function loadSp3(bytes: Uint8Array, gapThresholdFactor?: number | null): Sp3;",
  ],
  [
    "export function preciseEphemerisSamplesFromSamples(samples: Sp3PreciseEphemerisSampleInput[], gap_threshold_factor?: number | null): PreciseEphemerisSampleSource;",
    "export function preciseEphemerisSamplesFromSamples(samples: Sp3PreciseEphemerisSampleInput[], gapThresholdFactor?: number | null): PreciseEphemerisSampleSource;",
  ],
  [
    "export function preciseEphemerisSamplesFromCubicClockSamples(samples: Sp3PreciseEphemerisSampleInput[], gap_threshold_factor?: number | null): PreciseEphemerisSampleSource;",
    "export function preciseEphemerisSamplesFromCubicClockSamples(samples: Sp3PreciseEphemerisSampleInput[], gapThresholdFactor?: number | null): PreciseEphemerisSampleSource;",
  ],
  [
    "export function preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy(samples: Sp3PreciseEphemerisSampleInput[], accuracy: Sp3PreciseEphemerisAccuracySampleInput[], gap_threshold_factor?: number | null): PreciseEphemerisSampleSource;",
    "export function preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy(samples: Sp3PreciseEphemerisSampleInput[], accuracy: Sp3PreciseEphemerisAccuracySampleInput[], gapThresholdFactor?: number | null): PreciseEphemerisSampleSource;",
  ],
  [
    "export function mergeSp3(sources: Sp3[], options: any): Sp3MergeResult;",
    "export function mergeSp3(sources: Sp3[], options?: Sp3MergeOptions | null): Sp3MergeResult;",
  ],
  [
    "export function sp3MergeInputIdentity(contributors: any, options: any): Sp3MergeInputIdentity;",
    "export function sp3MergeInputIdentity(contributors: Sp3ArtifactIdentityInput[], options?: Sp3MergeIdentityOptions | null): Sp3MergeInputIdentity;",
  ],
  [
    "export function araim(geometry: any, ism: any, allocation: any): any;",
    "export function araim(geometry: AraimGeometry, ism: AraimIsm, allocation?: AraimAllocation | null): AraimResult;",
  ],
  [
    "export function araimFaultModes(geometry: any, ism: any, allocation: any): any;",
    "export function araimFaultModes(geometry: AraimGeometry, ism: AraimIsm, allocation?: AraimAllocation | null): AraimFaultHypothesis[];",
  ],
  [
    "export function araimLpv200Allocation(): any;",
    "export function araimLpv200Allocation(): Stated<AraimAllocation>;",
  ],
  [
    "export function raim(input: any, options: any): any;",
    "export function raim(input: RaimInput, options?: RaimOptions | null): RaimResult;",
  ],
  [
    "export function raimForSolution(solution: SppSolution, options: any): any;",
    "export function raimForSolution(solution: SppSolution, options?: RaimOptions | null): RaimResult;",
  ],
  [
    "export function raimFdeDesign(rows: any, options: any): any;",
    "export function raimFdeDesign(rows: RangeFdeRow[], options?: RangeFdeOptions | null): RangeFdeResult;",
  ],
  [
    "export function classifyGeometryQuality(rank: number, n_params: number, redundancy: number, condition_number: number, gdop: number, has_valid_prior: boolean, thresholds_input?: GeometryQualityThresholdsInput | null, thresholds_handle?: GeometryQualityThresholds | null): GeometryQuality;",
    "export function classifyGeometryQuality(rank: number, nParams: number, redundancy: number, conditionNumber: number, gdop: number, hasValidPrior: boolean, thresholds?: GeometryQualityThresholdsInput | null): GeometryQuality;",
  ],
  [
    "export function sppInputsFromRinexObs(source: RinexSppSource, obs: RinexObs, options: any): any;",
    "export function sppInputsFromRinexObs(source: RinexSppAssemblySourceInput, obs: RinexObs, options?: RinexSppOptions | null): AssembledSppEpochInputs[];",
  ],
  [
    "export function sppInputsFromRtcmMsm(source: RinexSppSource, messages: (RtcmMsmMessage | RtcmMsmMessageInput)[], map_epoch: RtcmSppEpochMapper, options?: RinexSppOptions | null): RtcmSppEpochInputs[];",
    "export function sppInputsFromRtcmMsm(source: RinexSppAssemblySourceInput, messages: (RtcmMsmMessage | RtcmMsmMessageInput)[], map_epoch: RtcmSppEpochMapper, options?: RinexSppOptions | null): RtcmSppEpochInputs[];",
  ],
  [
    "export function solveSppFromRinexObs(source: RinexSppSource, obs: RinexObs, rinex_options: any, solve_options: any): RinexSppSolutionBatch;",
    "export function solveSppFromRinexObs(source: RinexSppAssemblySourceInput, obs: RinexObs, rinex_options?: RinexSppOptions | null, solve_options?: RinexSppSolveOptions | null): RinexSppSolutionBatch;",
  ],
  [
    "export function pppCorrections(sp3: Sp3, epochs: any, receiver_ecef_m: Float64Array, options: any): any;",
    "export function pppCorrections(sp3: Sp3, epochs: PppCorrectionEpoch[], receiver_ecef_m: Float64Array, options?: PppCorrectionOptions | null): PppCorrections;",
  ],
  [
    "export function pppCorrectionsWithCodeBias(sp3: Sp3, epochs: any, receiver_ecef_m: Float64Array, options: any, bias_set: BiasSet, code_bias: any): any;",
    "export function pppCorrectionsWithCodeBias(sp3: Sp3, epochs: PppCorrectionEpoch[], receiver_ecef_m: Float64Array, options: PppCorrectionOptions | null | undefined, bias_set: BiasSet, code_bias: CodeBiasOptions): PppCorrections;",
  ],
  [
    "export function solveRtkArc(epochs: any, config: any): any;",
    "export function solveRtkArc(epochs: RtkArcEpoch[], config: RtkArcConfig): RtkArcSolution;",
  ],
  [
    "export function solveStaticRtkArc(epochs: any, config: any): any;",
    "export function solveStaticRtkArc(epochs: RtkArcEpoch[], config: RtkStaticArcConfig): RtkStaticArcSolution;",
  ],
  [
    "export function solveWideLaneFixedRtkArc(epochs: any, config: any): any;",
    `export function solveWideLaneFixedRtkArc(epochs: RtkDualFrequencyArcEpoch[], config: RtkWideLaneFixedArcSequentialConfig): RtkWideLaneFixedSequentialArcResult;
export function solveWideLaneFixedRtkArc(epochs: RtkDualFrequencyArcEpoch[], config: RtkWideLaneFixedArcStaticConfig | RtkWideLaneCombinedConfig): RtkWideLaneCombinedResult;
export function solveWideLaneFixedRtkArc(epochs: RtkDualFrequencyArcEpoch[], config: RtkWideLaneFixedArcConfig | RtkWideLaneCombinedConfig): RtkWideLaneFixedArcResult;`,
  ],
  [
    "export function fixWideLaneRtkArc(epochs: any, config: any): any;",
    "export function fixWideLaneRtkArc(epochs: RtkDualFrequencyArcEpoch[], config: RtkWideLaneArcConfig): RtkWideLaneArcResult;",
  ],
  [
    "export function prepareIonosphereFreeRtkArc(epochs: any, wide_lane_cycles: any, config: any): any;",
    "export function prepareIonosphereFreeRtkArc(epochs: RtkDualFrequencyArcEpoch[], wide_lane_cycles: Record<string, number>, config: RtkIonosphereFreeArcConfig): RtkIonosphereFreeArcResult;",
  ],
  [
    "export function pppRaimProtectionLevels(geometry_values: any, receiver_latitude_rad: number, receiver_longitude_rad: number, receiver_height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
    "export function pppRaimProtectionLevels(geometry_values: PppRaimGeometryRow[], receiver_latitude_rad: number, receiver_longitude_rad: number, receiver_height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
  ],
  [
    "export function pppRaimProtectionLevelsWithWeights(geometry_values: any, weights: Float64Array, latitude_rad: number, longitude_rad: number, height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
    "export function pppRaimProtectionLevelsWithWeights(geometry_values: PppRaimGeometryRow[], weights: Float64Array, latitude_rad: number, longitude_rad: number, height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
  ],
  [
    "export function pppRaimFaultFreeAccuracyBounds(geometry_values: any, weights: Float64Array, latitude_rad: number, longitude_rad: number, height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
    "export function pppRaimFaultFreeAccuracyBounds(geometry_values: PppRaimGeometryRow[], weights: Float64Array, latitude_rad: number, longitude_rad: number, height_m: number, config?: PppRaimConfig | null): PppProtectionLevels;",
  ],
  [
    "export function solvePppAutoInitFixed(source: EphemerisSource, epochs: any, options: any, float_config: any, fixed_config: any, float_corrections?: PppRangeCorrections | null, fixed_corrections?: PppRangeCorrections | null): PppFixedSolution;",
    "export function solvePppAutoInitFixed(source: EphemerisSourceInput, epochs: PppEpoch[], options: PppAutoInitOptions | null | undefined, float_config: PppFloatConfig, fixed_config: PppFixedConfig, float_corrections?: PppRangeCorrections | null, fixed_corrections?: PppRangeCorrections | null): PppFixedSolution;",
  ],
  [
    "export function solvePppAutoInitFixedWithStrategy(source: EphemerisSource, epochs: any, options: any, float_config: any, fixed_config: any, strategy: PppAutoInitStrategy, float_corrections?: PppRangeCorrections | null, fixed_corrections?: PppRangeCorrections | null): PppFixedSolution;",
    "export function solvePppAutoInitFixedWithStrategy(source: EphemerisSourceInput, epochs: PppEpoch[], options: PppAutoInitOptions | null | undefined, float_config: PppFloatConfig, fixed_config: PppFixedConfig, strategy: PppAutoInitStrategy, float_corrections?: PppRangeCorrections | null, fixed_corrections?: PppRangeCorrections | null): PppFixedSolution;",
  ],
  [
    "export function solvePppAutoInitFloat(source: EphemerisSource, epochs: any, options: any, config: any, range_corrections?: PppRangeCorrections | null): PppFloatSolution;",
    "export function solvePppAutoInitFloat(source: EphemerisSourceInput, epochs: PppEpoch[], options: PppAutoInitOptions | null | undefined, config: PppFloatConfig, range_corrections?: PppRangeCorrections | null): PppFloatSolution;",
  ],
  [
    "export function solvePppAutoInitFloatWithStrategy(source: EphemerisSource, epochs: any, options: any, config: any, strategy: PppAutoInitStrategy, range_corrections?: PppRangeCorrections | null): PppFloatSolution;",
    "export function solvePppAutoInitFloatWithStrategy(source: EphemerisSourceInput, epochs: PppEpoch[], options: PppAutoInitOptions | null | undefined, config: PppFloatConfig, strategy: PppAutoInitStrategy, range_corrections?: PppRangeCorrections | null): PppFloatSolution;",
  ],
  [
    "export function decodeCcsdsCds(bytes: Uint8Array, implicit_p_field?: number | null, agency_epoch_mjd?: number | null): CcsdsCdsTime;",
    "export function decodeCcsdsCds(bytes: Uint8Array, implicit_p_field?: CcsdsCdsPField | number | null, agency_epoch_mjd?: number | null): CcsdsCdsTime;",
  ],
  [
    "export function predictBatch(source: EphemerisSource, satellites: string[], receivers_ecef_m: Float64Array, epochs_j2000_s: Float64Array, options?: PredictOptions | null): PredictBatch;",
    "export function predictBatch(source: EphemerisSourceInput, satellites: string[], receivers_ecef_m: Float64Array, epochs_j2000_s: Float64Array, options?: PredictOptions | null): PredictBatch;",
  ],
  [
    "export function predictWithMedia(source: EphemerisSource, satellite: string, receiver_ecef_m: Float64Array, t_rx_j2000_s: number, options?: MediaPredictOptionsInput | null, ionex?: Ionex | null): MediaPredictedObservables;",
    "export function predictWithMedia(source: EphemerisSourceInput, satellite: string, receiver_ecef_m: Float64Array, t_rx_j2000_s: number, options?: MediaPredictOptionsInput | null, ionex?: Ionex | null): MediaPredictedObservables;",
  ],
  [
    "export function predictBatchWithMedia(source: EphemerisSource, satellites: string[], receivers_ecef_m: Float64Array, epochs_j2000_s: Float64Array, options?: MediaPredictOptionsInput | null, ionex?: Ionex | null): PredictMediaBatch;",
    "export function predictBatchWithMedia(source: EphemerisSourceInput, satellites: string[], receivers_ecef_m: Float64Array, epochs_j2000_s: Float64Array, options?: MediaPredictOptionsInput | null, ionex?: Ionex | null): PredictMediaBatch;",
  ],
  [
    "export function observeFromBodySurface(observer: BodySurfaceObserver, orientation: BodyOrientation, target: BodyTargetInput, options?: BodyObserveOptionsInput | null, spk?: Spk | null, spk_kernels?: SpkKernels | null): BodySurfaceObservation;",
    "export function observeFromBodySurface(observer: BodySurfaceObserver, orientation: BodyOrientation, target: BodyTargetInput, options?: BodyObserveOptionsInput | null): BodySurfaceObservation;",
  ],
];

const classMemberReplacements = [
  [
    "OrbitAttitudeTrajectory",
    [
      [
        "static fromOrbitSource(source: OrbitSource, satellite: string, orientation?: Iers2010EarthOrientationProvider | null): OrbitAttitudeTrajectory;",
        "static fromOrbitSource(source: OrbitSource | PredictedSp3 | BroadcastOrbit | OrbitTrajectory, satellite: string, orientation?: Iers2010EarthOrientationProvider | null): OrbitAttitudeTrajectory;",
      ],
    ],
  ],
  [
    "Sp3MergeInputIdentity",
    [
      ["readonly contributors: any;", "readonly contributors: Sp3ArtifactIdentity[];"],
      [
        "readonly precedenceContributors: any;",
        "readonly precedenceContributors: Sp3ArtifactIdentity[] | undefined;",
      ],
    ],
  ],
  [
    "BroadcastEphemeris",
    [
      ["fde(request: any): FdeSolution;", "fde(request: FdeRequest): FdeSolution;"],
      [
        "solveBroadcast(request: any): SppSolution;",
        "solveBroadcast(request: SppRequest): SppSolution;",
      ],
    ],
  ],
  [
    "RinexSppSource",
    [
      [
        "constructor(ephemeris: EphemerisSource, broadcast_context?: BroadcastEphemeris | null);",
        "constructor(ephemeris: EphemerisSourceInput, broadcastContext?: BroadcastEphemeris | null);",
      ],
      [
        "static withBroadcastContext(ephemeris: EphemerisSource, broadcast_context: BroadcastEphemeris): RinexSppSource;",
        "static withBroadcastContext(ephemeris: EphemerisSourceInput, broadcastContext: BroadcastEphemeris): RinexSppSource;",
      ],
    ],
  ],
  [
    "Sp3",
    [
      [
        "checkContinuity(orbit_class: any, residual_tolerance_m: any, gap_threshold_factor: any, orbit_residual_tolerance: any): any;",
        "checkContinuity(orbitClass?: Sp3SpeedBoundInput | null, residualToleranceM?: number | null, gapThresholdFactor?: number | null, orbitResidualTolerance?: Sp3OrbitResidualTolerance | null): ContinuityReport;",
      ],
      [
        "continuityVerdict(from_j2000_s: number, through_j2000_s: number, orbit_class: any, residual_tolerance_m: any, gap_threshold_factor: any, orbit_residual_tolerance: any): any;",
        "continuityVerdict(fromJ2000S: number, throughJ2000S: number, orbitClass?: Sp3SpeedBoundInput | null, residualToleranceM?: number | null, gapThresholdFactor?: number | null, orbitResidualTolerance?: Sp3OrbitResidualTolerance | null): WindowContinuityVerdict;",
      ],
      [
        "withInterpolationOptions(gap_threshold_factor: number): Sp3;",
        "withInterpolationOptions(gapThresholdFactor: number): Sp3;",
      ],
      [
        "selectedNodes(satellite: string, from_j2000_s: number, through_j2000_s: number): Float64Array;",
        "selectedNodes(satellite: string, fromJ2000S: number, throughJ2000S: number): Float64Array;",
      ],
      [
        "preciseInterpolantArtifactBytes(gap_threshold_factor?: number | null): Uint8Array;",
        "preciseInterpolantArtifactBytes(gapThresholdFactor?: number | null): Uint8Array;",
      ],
      ["stencilExtent(): any;", "stencilExtent(): { beforeS: number; afterS: number };"],
      ["fde(request: any): FdeSolution;", "fde(request: FdeRequest): FdeSolution;"],
      ["solveSpp(request: any): SppSolution;", "solveSpp(request: SppRequest): SppSolution;"],
      [
        "solveSppBatch(epochs: any, options: any): SppBatchSolution;",
        "solveSppBatch(epochs: SppRequest[], options?: SppBatchOptions | null): SppBatchSolution;",
      ],
      [
        "solveStatic(epochs: any, options: any): StaticSolution;",
        "solveStatic(epochs: SppRequest[], options?: StaticSolveOptions | null): StaticSolution;",
      ],
      [
        "sppRobustFdeDriver(request: any): FdeSolution;",
        "sppRobustFdeDriver(request: FdeRequest): FdeSolution;",
      ],
    ],
  ],
  [
    "PreciseEphemerisSampleSource",
    [
      [
        "withInterpolationOptions(gap_threshold_factor: number): PreciseEphemerisSampleSource;",
        "withInterpolationOptions(gapThresholdFactor: number): PreciseEphemerisSampleSource;",
      ],
    ],
  ],
  [
    "PreciseEphemerisInterpolant",
    [
      [
        "static fromPreciseEphemerisSamples(source: PreciseEphemerisSampleSource, gap_threshold_factor?: number | null): PreciseEphemerisInterpolant;",
        "static fromPreciseEphemerisSamples(source: PreciseEphemerisSampleSource, gapThresholdFactor?: number | null): PreciseEphemerisInterpolant;",
      ],
      [
        "static fromSamples(samples: Sp3PreciseEphemerisSampleInput[], gap_threshold_factor?: number | null): PreciseEphemerisInterpolant;",
        "static fromSamples(samples: Sp3PreciseEphemerisSampleInput[], gapThresholdFactor?: number | null): PreciseEphemerisInterpolant;",
      ],
      [
        "static fromSp3(sp3: Sp3, gap_threshold_factor?: number | null): PreciseEphemerisInterpolant;",
        "static fromSp3(sp3: Sp3, gapThresholdFactor?: number | null): PreciseEphemerisInterpolant;",
      ],
      [
        "withInterpolationOptions(gap_threshold_factor: number): PreciseEphemerisInterpolant;",
        "withInterpolationOptions(gapThresholdFactor: number): PreciseEphemerisInterpolant;",
      ],
    ],
  ],
  [
    "Sp3MergeReport",
    [
      [
        "continuityVerdict(from_j2000_s: number, through_j2000_s: number): any;",
        "continuityVerdict(fromJ2000S: number, throughJ2000S: number): WindowContinuityVerdict | null;",
      ],
      ["readonly continuity: any;", "readonly continuity: MergeContinuityReport | null;"],
      [
        "continuitySelectedNodes(satellite: string, from_j2000_s: number, through_j2000_s: number): Float64Array | undefined;",
        "continuitySelectedNodes(satellite: string, fromJ2000S: number, throughJ2000S: number): Float64Array | undefined;",
      ],
      ["readonly provenance: any;", "readonly provenance: MergeProvenance | null;"],
    ],
  ],
  [
    "Sp3ClockOmission",
    [
      [
        "readonly reason: string;",
        'readonly reason: "datum_not_observable" | "preferred_source_without_clock" | "no_consensus";',
      ],
    ],
  ],
  [
    "Sp3DroppedInputEpoch",
    [["readonly reason: string;", 'readonly reason: "off_target_grid" | "not_on_tick_axis";']],
  ],
  ["NominalIssue", [["readonly covers: any;", "readonly covers: NominalCoverage;"]]],
  [
    "PppFixedSolution",
    [
      [
        "readonly fixedAmbiguitiesCycles: any;",
        "readonly fixedAmbiguitiesCycles: Record<string, number>;",
      ],
      ["readonly fixedAmbiguitiesM: any;", "readonly fixedAmbiguitiesM: PppScalarMap;"],
      ["readonly residualIonosphereM: any;", "readonly residualIonosphereM: PppScalarMap;"],
      ["readonly residuals: any;", "readonly residuals: PppResidual[];"],
      [
        "readonly temporalCorrelation: any;",
        "readonly temporalCorrelation: PppTemporalCorrelation;",
      ],
    ],
  ],
  [
    "PppFloatSolution",
    [
      ["readonly ambiguitiesM: any;", "readonly ambiguitiesM: PppScalarMap;"],
      ["readonly residualIonosphereM: any;", "readonly residualIonosphereM: PppScalarMap;"],
      ["readonly residuals: any;", "readonly residuals: PppResidual[];"],
      [
        "readonly temporalCorrelation: any;",
        "readonly temporalCorrelation: PppTemporalCorrelation;",
      ],
    ],
  ],
  [
    "SignalAnalysisModulation",
    [
      [
        "dllLowerBound(options: any): any;",
        "dllLowerBound(options: DllJitterOptions): DllJitterResult;",
      ],
      [
        "dllThermalNoiseJitter(options: any, processing: DllProcessing): any;",
        "dllThermalNoiseJitter(options: DllJitterOptions, processing: DllProcessing): DllJitterResult;",
      ],
      [
        "multipathErrorEnvelope(options: any, delay_chips: Float64Array): any;",
        "multipathErrorEnvelope(options: MultipathEnvelopeOptions, delay_chips: Float64Array): MultipathEnvelopePoint[];",
      ],
    ],
  ],
  [
    "DtedTerrain",
    [
      [
        "heightBatch(points: any, options: any): TerrainHeightBatchEntry[];",
        "heightBatch(points: TerrainPoint[], options?: TerrainLookupOptions | null): TerrainHeightBatchEntry[];",
      ],
      [
        "heightMWithOptions(longitude_deg: number, latitude_deg: number, options: any): number;",
        "heightMWithOptions(longitude_deg: number, latitude_deg: number, options?: TerrainLookupOptions | null): number;",
      ],
    ],
  ],
  [
    "MmapTerrain",
    [
      [
        "static __fromBytesAttested(bytes: Uint8Array, claimed_checksum64: any): MmapTerrain;",
        "private static fromBytesAttestedInternal(bytes: Uint8Array, claimed_checksum64: bigint): MmapTerrain;",
      ],
      [
        "static fromPathAttested(path: string, claimed_checksum64: any): MmapTerrain;",
        "static fromPathAttested(path: string, claimed_checksum64: bigint): MmapTerrain;",
      ],
      ["readonly digestProvenance: string;", 'readonly digestProvenance: "verified" | "attested";'],
      [
        "heightBatch(points: any, options: any): TerrainHeightBatchEntry[];",
        "heightBatch(points: TerrainPoint[], options?: TerrainLookupOptions | null): TerrainHeightBatchEntry[];",
      ],
      [
        "heightMWithOptions(longitude_deg: number, latitude_deg: number, options: any): number;",
        "heightMWithOptions(longitude_deg: number, latitude_deg: number, options?: TerrainLookupOptions | null): number;",
      ],
      [
        "ellipsoidalHeightMWithModel(longitude_deg: number, latitude_deg: number, options: any, geoid: TerrainGeoidModel): EllipsoidalHeightM;",
        "ellipsoidalHeightMWithModel(longitude_deg: number, latitude_deg: number, options: TerrainLookupOptions | null | undefined, geoid: TerrainGeoidModel): EllipsoidalHeightM;",
      ],
      [
        "ellipsoidalHeightMWithOptions(longitude_deg: number, latitude_deg: number, options: any): EllipsoidalHeightM;",
        "ellipsoidalHeightMWithOptions(longitude_deg: number, latitude_deg: number, options?: TerrainLookupOptions | null): EllipsoidalHeightM;",
      ],
      [
        "orthometricHeightBatch(points: any, options: any): any;",
        "orthometricHeightBatch(points: TerrainPoint[], options?: TerrainLookupOptions | null): TerrainOrthometricBatchResult[];",
      ],
      [
        "orthometricHeightMWithOptions(longitude_deg: number, latitude_deg: number, options: any): OrthometricHeightM;",
        "orthometricHeightMWithOptions(longitude_deg: number, latitude_deg: number, options?: TerrainLookupOptions | null): OrthometricHeightM;",
      ],
    ],
  ],
  [
    "PreciseInterpolantArtifact",
    [
      [
        "static __fromBytesAttested(bytes: Uint8Array, claimed_checksum64: any): PreciseInterpolantArtifact;",
        "private static fromBytesAttestedInternal(bytes: Uint8Array, claimed_checksum64: bigint): PreciseInterpolantArtifact;",
      ],
      [
        "static fromPathAttested(path: string, claimed_checksum64: any): PreciseInterpolantArtifact;",
        "static fromPathAttested(path: string, claimed_checksum64: bigint): PreciseInterpolantArtifact;",
      ],
      ["readonly digestProvenance: string;", 'readonly digestProvenance: "verified" | "attested";'],
    ],
  ],
  [
    "HorizonMask",
    [
      [
        "verdictForTarget(target: Float64Array): HorizonVerdict;",
        "verdictForTarget(target: Float64Array | number[] | ItrfPositionM): HorizonVerdict;",
      ],
    ],
  ],
];

function occurrenceCount(text, needle) {
  return text.split(needle).length - 1;
}

function replaceExactly(text, from, to, context) {
  const fromCount = occurrenceCount(text.replaceAll(to, ""), from);
  const toCount = occurrenceCount(text, to);
  if (fromCount === 1 && toCount === 0) {
    return text.replace(from, to);
  }
  if (fromCount === 0 && toCount === 1) {
    return text;
  }
  throw new Error(
    `${context}: expected exactly one source declaration (or one already-patched declaration), found source=${fromCount}, patched=${toCount}; source declaration=${JSON.stringify(from)}`,
  );
}

function replaceClassMember(text, className, from, to, path) {
  const classMarker = `export class ${className} {`;
  const classCount = occurrenceCount(text, classMarker);
  if (classCount !== 1) {
    throw new Error(`${path}: expected exactly one ${classMarker}, found ${classCount}`);
  }
  const start = text.indexOf(classMarker);
  const nextExport = text.indexOf("\nexport ", start + classMarker.length);
  const end = nextExport === -1 ? text.length : nextExport;
  const declaration = text.slice(start, end);
  const patched = replaceExactly(declaration, from, to, `${path}: ${className}`);
  return text.slice(0, start) + patched + text.slice(end);
}

function insertOverlay(text, path) {
  const anchor = "/* eslint-disable */\n";
  const anchorCount = occurrenceCount(text, anchor);
  if (anchorCount !== 1) {
    throw new Error(
      `${path}: expected exactly one declaration overlay anchor, found ${anchorCount}`,
    );
  }
  const markerCount = occurrenceCount(text, OVERLAY_MARKER);
  if (markerCount === 1) {
    return text;
  }
  if (markerCount !== 0) {
    throw new Error(`${path}: expected zero or one overlay markers, found ${markerCount}`);
  }
  const patched = text.replace(anchor, anchor + "\n" + overlay);
  if (occurrenceCount(patched, OVERLAY_MARKER) !== 1) {
    throw new Error(`${path}: declaration overlay insertion failed`);
  }
  return patched;
}

function patchDeclarations(path) {
  let text = insertOverlay(readFileSync(path, "utf8"), path);
  text = text.replaceAll(/, force_handles\??: ForceModel\[\](?: \| null)?/g, "");
  text = text.replaceAll(/, estimator_handle\??: OrbitParameterEstimator(?: \| null)?/g, "");
  const functions = new Set([...text.matchAll(/^export function (\w+)\(/gm)].map((m) => m[1]));
  for (const [from, to] of topLevelReplacements) {
    const [, name] = from.match(/^export function (\w+)/);
    if (entry !== "full" && !functions.has(name)) continue;
    text = replaceExactly(text, from, to, `${path}: top-level declaration`);
  }
  for (const [className, replacements] of classMemberReplacements) {
    if (entry !== "full" && !text.includes(`export class ${className} {`)) continue;
    for (const [from, to] of replacements) {
      if (
        !positioning &&
        ["Sp3", "BroadcastEphemeris"].includes(className) &&
        /^(?:fde|solveSpp|solveSppBatch|solveStatic|solveBroadcast|sppRobustFdeDriver)\(/.test(from)
      )
        continue;
      text = replaceClassMember(text, className, from, to, path);
    }
  }
  text = text.replaceAll(
    /(\w+\??: )(?:EphemerisSource|RinexSppSource)(?=[,)])/g,
    "$1EphemerisSourceInput",
  );
  if (!positioning) {
    for (const source of ["SsrCorrectedEphemeris", "SbasCorrectedEphemeris"]) {
      text = text.replace(`| ${source}\n`, "");
    }
    text = replaceExactly(
      text,
      "| IonosphereSetSource\n| RinexSppSource;",
      "| IonosphereSetSource;",
      path,
    );
  }
  text = entryTypes(text, entry);
  // Only the browser declarations include the WebAssembly exports.
  return path.startsWith("pkg-node/") ? text : memoryDeclarations(text, path);
}

function classBody(code, name) {
  const start = code.indexOf(`class ${name} {`);
  return start < 0 ? "" : code.slice(start, code.indexOf("\n}", start));
}

function requireMethod(code, path, owner, method) {
  if (!classBody(code, owner).includes(`    ${method}(`)) {
    throw new Error(`${path}: missing ${owner}.${method}`);
  }
}

function patchNodePathAdapters(path) {
  const text = replaceExactly(
    readFileSync(path, "utf8"),
    '@ts-self-types="./sidereon.d.ts"',
    '@ts-self-types="./sidereon.d.cts"',
    path,
  );
  const markerCount = occurrenceCount(text, NODE_PATH_ADAPTER_MARKER);
  if (markerCount === 1) {
    return text;
  }
  if (markerCount !== 0) {
    throw new Error(
      `${path}: expected zero or one Node path adapter markers, found ${markerCount}`,
    );
  }
  for (const className of ["MmapTerrain", "PreciseInterpolantArtifact"]) {
    if (!positioning && className === "MmapTerrain") continue;
    requireMethod(text, path, className, "static __fromBytesAttested");
  }
  return `${text}
${NODE_PATH_ADAPTER_MARKER}
const __sidereonMaxU64 = 0xffff_ffff_ffff_ffffn;
${
  positioning
    ? `const __mmapTerrainFromBytesAttested = MmapTerrain.__fromBytesAttested;
`
    : ""
}const __preciseInterpolantFromBytesAttested = PreciseInterpolantArtifact.__fromBytesAttested;

function __sidereonClaimedChecksum64(value) {
    if (typeof value !== 'bigint') {
        throw new TypeError('claimedChecksum64 must be a bigint');
    }
    if (value < 0n || value > __sidereonMaxU64) {
        throw new RangeError('claimedChecksum64 must be between 0n and 18446744073709551615n');
    }
    return value;
}

function __sidereonReadArtifactPath(path) {
    try {
        return require('fs').readFileSync(path);
    } catch (cause) {
        const reason = cause instanceof Error ? cause.message : String(cause);
        const message = \`\${path} failed: \${reason}\`;
        const error = new Error(message);
        error.name = 'Io';
        error.kind = 'Io';
        error.detail = { name: 'Io', message, path: String(path) };
        throw error;
    }
}

${
  positioning
    ? `MmapTerrain.fromPath = function(path) {
    return MmapTerrain.fromBytes(__sidereonReadArtifactPath(path));
};
MmapTerrain.fromPathAttested = function(path, claimedChecksum64) {
    const claim = __sidereonClaimedChecksum64(claimedChecksum64);
    return __mmapTerrainFromBytesAttested(__sidereonReadArtifactPath(path), claim);
};
`
    : ""
}PreciseInterpolantArtifact.fromPath = function(path) {
    return openPreciseInterpolantArtifact(__sidereonReadArtifactPath(path));
};
PreciseInterpolantArtifact.fromPathAttested = function(path, claimedChecksum64) {
    const claim = __sidereonClaimedChecksum64(claimedChecksum64);
    return __preciseInterpolantFromBytesAttested(__sidereonReadArtifactPath(path), claim);
};
${
  positioning
    ? `delete MmapTerrain.__fromBytesAttested;
`
    : ""
}delete PreciseInterpolantArtifact.__fromBytesAttested;
`;
}

/**
 * Lets every function and method that takes a source handle take each concrete source
 * too. The handle made for the call is freed after it.
 */
function adaptSourceParameters(text, className, convert) {
  const header = /^(?: {4}(?:static )?|(?:export )?function )(\w+)\(([^)]*)\) \{$/gm;
  const headers = [...text.matchAll(header)];
  const assertion = new RegExp(`_assertClass\\((\\w+), ${className}\\);`, "g");
  const edits = [];
  for (const found of text.matchAll(assertion)) {
    const owner = headers.findLast((candidate) => candidate.index < found.index);
    if (owner === undefined) throw new Error(`no function around ${found[0]}`);
    const [line, name, parameters] = owner;
    const start = owner.index + line.length;
    const parameter = found[1];
    const names = parameters.split(", ");
    if (!names.includes(parameter)) continue;
    if (text.slice(start, found.index).includes(`${convert}(`)) continue;
    const args = names.map((each) => (each === parameter ? "owned" : each)).join(", ");
    const call = line.includes("function ")
      ? `${name}(${args})`
      : name === "constructor"
        ? `new new.target(${args})`
        : `this.${name}(${args})`;
    edits.push([
      start,
      `
    if (!(${parameter} instanceof ${className})) {
        const owned = ${convert}(${parameter});
        if (owned !== undefined) {
            try {
                return ${call};
            } finally {
                owned.free();
            }
        }
    }`,
    ]);
  }
  for (const [at, code] of edits.toSorted((a, b) => b[0] - a[0])) {
    text = text.slice(0, at) + code + text.slice(at);
  }
  return text;
}

function patchOrbitAdapters(text, path) {
  if (text.includes("function __additionalForces(")) return text;
  text = text.replace(/_assertClass\((\w+),\s*(\w+)\);/g, "_assertClass($1, $2);");
  const classes = new Set([...text.matchAll(/^(?:export )?class (\w+)/gm)].map((m) => m[1]));
  const functions = new Set([...text.matchAll(/^(?:export )?function (\w+)/gm)].map((m) => m[1]));
  const included = (name) => entry === "full" || classes.has(name);
  const instantMethods = [
    ["Tle", "lookAngleArcAtInstants"],
    ["Tle", "lookAngleArcAtInstantsWithValidity"],
    ["Sgp4Satellite", "lookAngleArcAtInstants"],
    ["Sgp4Satellite", "lookAngleArcAtInstantsWithValidity"],
    ["Constellation", "lookAngleArcsAtInstants"],
    ["Constellation", "lookAngleArcOutcomesAtInstants"],
    ["Constellation", "lookAngleArcOutcomesAtInstantsWithValidity"],
  ];
  for (const [owner, method] of instantMethods) {
    if (included(owner)) requireMethod(text, path, owner, method);
  }
  requireMethod(text, path, "BroadcastEphemeris", "extendModernRecords");
  requireMethod(text, path, "RinexNavFile", "static fromModernEphemerides");
  // Check the original signature whenever the owning class is present.
  const methodOwners = {
    propagateTo: "StatePropagator",
    propagateToWithContext: "StatePropagator",
    ephemerisWithContext: "StatePropagator",
    normalizedQr: "OrbitParameterEstimator",
    withBroadcastContext: "RinexSppSource",
    fromSp3: "OrbitAttitudeTrajectory",
    fromBroadcast: "OrbitAttitudeTrajectory",
    fromOrbitSource: "OrbitAttitudeTrajectory",
    compute: "HorizonMask",
    verdictForTarget: "HorizonMask",
  };
  function adapter(code, signature, replacement, context) {
    const [, prefix, name] = signature.match(/^(function |static )?(\w+)\(/);
    if (prefix === "function ") {
      if (entry !== "full" && !functions.has(name)) return code;
    } else {
      const owner =
        name === "constructor"
          ? signature.startsWith("constructor(input,")
            ? "OrbitParameterFitOptions"
            : "RinexSppSource"
          : methodOwners[name];
      if (!owner) throw new Error(`unknown adapter for ${signature}`);
      if (!included(owner)) return code;
      if (!classBody(code, owner).includes(signature))
        throw new Error(`${context}: missing ${owner}.${signature}`);
    }
    return replaceExactly(code, signature, replacement, context);
  }
  let patched = text;
  for (const [signature, replacement] of [
    [
      "function propagateState(request, force_handles, context) {",
      `function propagateState(request) {
    const context = __clonePropagationContext(request?.context);
    let force_handles;
    try {
        force_handles = __additionalForces(request?.additionalForces);
    } catch (error) {
        context?.free();
        throw error;
    }`,
    ],
    [
      "function propagateStateWithSpaceWeather(request, table, context, policy, force_handles) {",
      `function propagateStateWithSpaceWeather(request, table, context, policy) {
    _assertClass(context, PropagationContext);
    const force_handles = __additionalForces(request?.additionalForces);`,
    ],
    [
      "propagateTo(epoch_tdb_seconds, options, force_handles) {",
      `propagateTo(epoch_tdb_seconds, options) {
        const force_handles = __additionalForces(options?.additionalForces);`,
    ],
    [
      "propagateToWithContext(epoch_tdb_seconds, context, options, force_handles) {",
      `propagateToWithContext(epoch_tdb_seconds, context, options) {
        _assertClass(context, PropagationContext);
        const force_handles = __additionalForces(options?.additionalForces);`,
    ],
    [
      "ephemerisWithContext(epochs_tdb_seconds, context, additional_forces) {",
      `ephemerisWithContext(epochs_tdb_seconds, context, additional_forces) {
        _assertClass(context, PropagationContext);
        additional_forces = __additionalForces(additional_forces);`,
    ],
    [
      "constructor(input, force_handles, estimator_handle) {",
      `constructor(input) {
        const estimator_handle = __cloneOrbitParameterEstimator(input?.estimator);
        let force_handles;
        try {
            force_handles = __additionalForces(input?.additionalForces);
        } catch (error) {
            estimator_handle?.free();
            throw error;
        }`,
    ],
    [
      "static normalizedQr(options) {",
      `static normalizedQr(options) {
        options = __cloneNormalizedQrOptions(options);`,
    ],
    [
      "function solveRtklib(source, request, receive_epoch, options) {",
      `function solveRtklib(source, request, receive_epoch, options) {
    options = __cloneRtklibSppOptions(options);`,
    ],
    [
      "function decodeHasMt1WithContext(body, context) {",
      `function decodeHasMt1WithContext(body, context) {
    context = __cloneHasMt1Context(context);`,
    ],
    [
      "function encodeHasMt1WithContext(message, context) {",
      `function encodeHasMt1WithContext(message, context) {
    context = __cloneHasMt1Context(context);`,
    ],
    [
      "function fitPreciseEphemerisStateSampleOrbit(samples, satellite, options) {",
      `function fitPreciseEphemerisStateSampleOrbit(samples, satellite, options) {
    samples = __orientedStateSamples(samples);`,
    ],
    [
      "function fitPreciseEphemerisStateSampleOrbitWithValidity(samples, satellite, options, mode) {",
      `function fitPreciseEphemerisStateSampleOrbitWithValidity(samples, satellite, options, mode) {
    samples = __orientedStateSamples(samples);`,
    ],
    [
      "function fitPreciseEphemerisStateSampleOrbits(samples, satellites, options) {",
      `function fitPreciseEphemerisStateSampleOrbits(samples, satellites, options) {
    samples = __orientedStateSamples(samples);`,
    ],
    [
      "function fitPreciseEphemerisStateSampleOrbitsWithValidity(samples, satellites, options, mode) {",
      `function fitPreciseEphemerisStateSampleOrbitsWithValidity(samples, satellites, options, mode) {
    samples = __orientedStateSamples(samples);`,
    ],
    [
      "function constellationSeasonsSerial(law_indices, laws, trajectories, start_s, end_s, options) {",
      `function constellationSeasonsSerial(lawsInput, trajectoriesInput, start_s, end_s, options) {
    const packed = __packConstellationSeasonsInputs(lawsInput, trajectoriesInput);
    const law_indices = packed.lawIndices;
    const laws = packed.laws;
    const trajectories = packed.trajectories;`,
    ],
    [
      "function classifyGeometryQuality(rank, n_params, redundancy, condition_number, gdop, has_valid_prior, thresholds_input, thresholds_handle) {",
      `function classifyGeometryQuality(rank, n_params, redundancy, condition_number, gdop, has_valid_prior, thresholds_input, thresholds_handle) {
    __checkHandleEntry(thresholds_input, "GeometryQualityThresholds");
    if (thresholds_input instanceof GeometryQualityThresholds) {
        thresholds_handle = __cloneGeometryQualityThresholds(thresholds_input);
        thresholds_input = undefined;
    } else if (thresholds_handle != null) {
        thresholds_handle = __cloneGeometryQualityThresholds(thresholds_handle);
    }`,
    ],
    [
      "constructor(ephemeris, broadcast_context) {",
      `constructor(ephemeris, broadcast_context) {
        if (!(ephemeris instanceof EphemerisSource)) {
            const owned = __toOwnedEphemerisSource(ephemeris);
            if (owned !== undefined) {
                try {
                    return new RinexSppSource(owned, broadcast_context);
                } finally {
                    owned.free();
                }
            }
        }
        _assertClass(ephemeris, EphemerisSource);
        broadcast_context = __cloneBroadcastEphemeris(broadcast_context);`,
    ],
    [
      "static withBroadcastContext(ephemeris, broadcast_context) {",
      `static withBroadcastContext(ephemeris, broadcast_context) {
        if (!(ephemeris instanceof EphemerisSource)) {
            const owned = __toOwnedEphemerisSource(ephemeris);
            if (owned !== undefined) {
                try {
                    return RinexSppSource.withBroadcastContext(owned, broadcast_context);
                } finally {
                    owned.free();
                }
            }
        }`,
    ],
    [
      "function solvePppFloat(source, epochs, initial_state, config, strategy) {",
      `function solvePppFloat(source, epochs, initial_state, config, strategy) {
    if (config != null && typeof config === "object" && Object.prototype.hasOwnProperty.call(__options(config, "config"), "rangeCorrections")) {
        const rc = config.rangeCorrections;
        const plain = __copyOptions(config, "rangeCorrections");
        if (rc != null) {
            _assertClass(rc, PppRangeCorrections);
            return solvePppFloatWithCorrections(source, epochs, initial_state, plain, rc, strategy);
        }
        config = plain;
    }`,
    ],
    [
      "function solvePppFixed(source, epochs, float_solution, config, strategy) {",
      `function solvePppFixed(source, epochs, float_solution, config, strategy) {
    if (config != null && typeof config === "object" && Object.prototype.hasOwnProperty.call(__options(config, "config"), "rangeCorrections")) {
        const rc = config.rangeCorrections;
        const plain = __copyOptions(config, "rangeCorrections");
        if (rc != null) {
            _assertClass(rc, PppRangeCorrections);
            return solvePppFixedWithCorrections(source, epochs, float_solution, plain, rc, strategy);
        }
        config = plain;
    }`,
    ],
    ...[
      "static fromSp3(product, satellite, orientation) {",
      "static fromBroadcast(ephemeris, satellite, orientation) {",
      "static fromOrbitSource(source, satellite, orientation) {",
    ].map((signature) => [
      signature,
      `${signature}\n        orientation = __cloneAttitudeOrientation(orientation);`,
    ]),
  ]) {
    patched = adapter(patched, signature, replacement, `${path}: ${signature}`);
  }
  patched += `
function __dateNumber(date, method) {
    const n = +date[method]();
    return method === "getTime" ? n : n >>> 0;
}

function __fieldSet(names) {
    names.push(__marker);
    return new Set(names);
}

function __isCollection(value) {
    return value instanceof Map || value instanceof Set;
}

// An adapter must check the original input before extracting a handle.
// Keep non-enumerable option names for the same validation as ordinary fields.
function __options(value, label) {
    __checkHandleEntry(value);
    if (Array.isArray(value) || __isCollection(value)) {
        throw new TypeError(label + " must be an object with named fields");
    }
    return value;
}

function __copyOptions(value, omit) {
    const copy = Object.create(null);
    for (const key of Object.getOwnPropertyNames(value)) {
        if (key !== omit) copy[key] = value[key];
    }
    return copy;
}

`;
  if (orbits)
    patched += `
function __additionalForces(forces) {
    if (forces == null) return [];
    if (!Array.isArray(forces)) throw new TypeError("additionalForces must be an array of ForceModel handles");
    for (const force of forces) {
        if (!(force instanceof ForceModel) || !force[__ptr]) {
            throw new TypeError("additionalForces must contain live ForceModel handles" + __entryHint(force));
        }
    }
    return forces;
}

`;
  patched += `
const __sidereonInternalCall = Symbol("sidereonInternalCall");
`;
  for (const [local, owner, method] of [
    ["__cloneIonexHandle", "Ionex", "__cloneIonexHandle"],
    ["__cloneSpkHandle", "Spk", "__cloneSpkHandle"],
    ["__cloneSpkKernelsHandle", "SpkKernels", "__cloneSpkKernelsHandle"],
    ["__cloneContextHandle", "PropagationContext", "__cloneHandle"],
    ["__cloneOrientationHandle", "Iers2010EarthOrientationProvider", "__cloneHandle"],
    ["__cloneRtklibSppOptionsHandle", "RtklibSppOptions", "__cloneHandle"],
    ["__cloneNormalizedQrOptionsHandle", "NormalizedQrOptions", "__cloneHandle"],
    ["__cloneOrbitParameterEstimatorHandle", "OrbitParameterEstimator", "__cloneHandle"],
    ["__cloneHasMt1ContextHandle", "HasMt1Context", "__cloneHandle"],
    ["__cloneEphemerisSourceHandle", "EphemerisSource", "__cloneHandle"],
    ["__cloneReceiverGridHandle", "ReceiverGrid", "__cloneHandle"],
    ["__cloneGeometryQualityThresholdsHandle", "GeometryQualityThresholds", "__cloneHandle"],
    ["__cloneBroadcastEphemerisHandle", "BroadcastEphemeris", "__cloneHandle"],
    ["__clonePppRangeCorrectionsHandle", "PppRangeCorrections", "__cloneHandle"],
    ["__cloneHorizonEarthModelHandle", "HorizonEarthModel", "__cloneHandle"],
    ["__horizonStationToPlain", "HorizonStation", "__toPlain"],
  ]) {
    if (!included(owner)) continue;
    requireMethod(text, path, owner, method);
    patched += `const ${local} = ${owner}.prototype.${method};\ndelete ${owner}.prototype.${method};\n`;
  }
  if (positioning)
    patched += `
function __normalizeHorizonStation(station) {
    __checkHandleEntry(station);
    if (station instanceof HorizonStation) {
        return __horizonStationToPlain.call(station);
    }
    if (station instanceof ItrfPositionM) {
        return { kind: "itrf", xM: station.xM, yM: station.yM, zM: station.zM };
    }
    if (station instanceof Wgs84Geodetic) {
        return { kind: "geodetic", latRad: station.latRad, lonRad: station.lonRad, heightM: station.heightM };
    }
    return station;
}

function __toOwnedHorizonEarthModel(value) {
    __checkHandleEntry(value);
    if (value == null) return undefined;
    if (value instanceof HorizonEarthModel) {
        return __cloneHorizonEarthModelHandle.call(value);
    }
    if (value instanceof TerrainGeoidModel) {
        return HorizonEarthModel.fromTerrainGeoidModel(value);
    }
    if (value instanceof GeoidGrid) {
        return HorizonEarthModel.wgs84GeoidGrid(value);
    }
    if (value instanceof Egm96FifteenMinuteGeoid) {
        return HorizonEarthModel.wgs84Egm96FifteenMinute(value);
    }
    return null;
}

function __extractHorizonEarthModel(options, explicitModel) {
    let fromOptions;
    let plain = options;
    if (options != null && typeof options === "object" && Object.prototype.hasOwnProperty.call(__options(options, "options"), "earthModel")) {
        fromOptions = options.earthModel;
        if (fromOptions != null && explicitModel != null) {
            throw new TypeError("pass earthModel either in options.earthModel or as an explicit argument, not both");
        }
        const model = __toOwnedHorizonEarthModel(fromOptions);
        if (model != null) {
            try {
                return { plain: __copyOptions(options, "earthModel"), model };
            } catch (error) {
                model.free();
                throw error;
            }
        }
    }
    if (explicitModel != null) {
        if (typeof explicitModel === "string") {
            if (explicitModel === "wgs84Egm96OneDegree" || explicitModel === "wgs84_egm96_one_degree") {
                return { plain, model: HorizonEarthModel.wgs84Egm96OneDegree() };
            }
            throw new TypeError("invalid earthModel " + JSON.stringify(explicitModel));
        }
        const owned = __toOwnedHorizonEarthModel(explicitModel);
        if (owned === null) {
            throw new TypeError("earthModel must be a HorizonEarthModel, TerrainGeoidModel, GeoidGrid, Egm96FifteenMinuteGeoid, or 'wgs84Egm96OneDegree'");
        }
        return { plain, model: owned };
    }
    return { plain, model: undefined };
}

`;
  if (orbits)
    patched += `
function __clonePropagationContext(context) {
    if (context == null) return undefined;
    _assertClass(context, PropagationContext);
    return __cloneContextHandle.call(context);
}

function __cloneAttitudeOrientation(orientation) {
    if (orientation == null) return undefined;
    _assertClass(orientation, Iers2010EarthOrientationProvider);
    return __cloneOrientationHandle.call(orientation);
}

`;
  if (positioning)
    patched += `
function __cloneRtklibSppOptions(options) {
    if (options == null) return undefined;
    _assertClass(options, RtklibSppOptions);
    return __cloneRtklibSppOptionsHandle.call(options);
}

`;
  if (orbits)
    patched += `
function __cloneNormalizedQrOptions(options) {
    if (options == null) return undefined;
    _assertClass(options, NormalizedQrOptions);
    return __cloneNormalizedQrOptionsHandle.call(options);
}

function __cloneOrbitParameterEstimator(estimator) {
    if (estimator == null) return undefined;
    _assertClass(estimator, OrbitParameterEstimator);
    return __cloneOrbitParameterEstimatorHandle.call(estimator);
}

`;
  if (positioning)
    patched += `
function __cloneHasMt1Context(context) {
    if (context == null) return undefined;
    _assertClass(context, HasMt1Context);
    return __cloneHasMt1ContextHandle.call(context);
}

`;
  patched += `
function __cloneGeometryQualityThresholds(thresholds) {
    if (thresholds == null) return undefined;
    _assertClass(thresholds, GeometryQualityThresholds);
    return __cloneGeometryQualityThresholdsHandle.call(thresholds);
}

`;
  if (positioning)
    patched += `
function __cloneBroadcastEphemeris(broadcast) {
    if (broadcast == null) return undefined;
    _assertClass(broadcast, BroadcastEphemeris);
    return __cloneBroadcastEphemerisHandle.call(broadcast);
}

function __clonePppRangeCorrections(corrections) {
    if (corrections == null) return undefined;
    _assertClass(corrections, PppRangeCorrections);
    return __clonePppRangeCorrectionsHandle.call(corrections);
}

function __extractPppRangeCorrections(config, explicitCorrections, label) {
    let fromConfig;
    let plain = config;
    if (config != null && typeof config === "object" && Object.prototype.hasOwnProperty.call(__options(config, label), "rangeCorrections")) {
        fromConfig = config.rangeCorrections;
        plain = __copyOptions(config, "rangeCorrections");
    }
    if (fromConfig != null && explicitCorrections != null) {
        throw new TypeError("pass rangeCorrections either on " + label + ".rangeCorrections or as an explicit argument, not both");
    }
    const chosen = explicitCorrections != null ? explicitCorrections : fromConfig;
    return {
        plain,
        corrections: chosen != null ? __clonePppRangeCorrections(chosen) : undefined,
    };
}

function __toOwnedRinexSppSource(source) {
    const owned = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);
    if (owned === undefined) return undefined;
    try {
        return new RinexSppSource(owned ?? source);
    } finally {
        owned?.free();
    }
}

`;
  if (orbits)
    patched += `
function __orientedStateSamples(samples) {
    if (!Array.isArray(samples)) {
        throw new TypeError("samples must be an array of OrientedPreciseEphemerisStateSample handles");
    }
    for (const sample of samples) {
        if (!(sample instanceof OrientedPreciseEphemerisStateSample) || !sample[__ptr]) {
            throw new TypeError("samples must contain live OrientedPreciseEphemerisStateSample handles" + __entryHint(sample));
        }
    }
    return samples;
}

`;
  patched += `
function __liveHandles(values, name, handleClass) {
    if (!Array.isArray(values)) {
        throw new TypeError(name + " must be an array of " + handleClass.name + " handles");
    }
    for (let i = 0; i < values.length; i++) {
        const value = values[i];
        if (!(value instanceof handleClass) || !value[__ptr]) {
            throw new TypeError(name + "[" + i + "] must be a live " + handleClass.name + " handle" + __entryHint(value));
        }
    }
    return values;
}

function __toOwnedEphemerisSource(source) {
    // A freed handle is refused by name where the call checks its arguments.
    if (source == null || !__handlePointer(source)) return undefined;
    if (source instanceof EphemerisSource) {
        return __cloneEphemerisSourceHandle.call(source);
    }
    const concrete = [
        Sp3,
        BroadcastEphemeris,
        PreciseEphemerisInterpolant,
        PreciseInterpolantArtifact,
        PreciseEphemerisSampleSource,
        Sp3Selection,
${
  positioning
    ? `        SsrCorrectedEphemeris,
        SbasCorrectedEphemeris,
        RinexSppSource,
`
    : ""
}        EphemerisFunctionSource,
        IonosphereSetSource,
    ].find(type => source instanceof type);
    if (concrete !== undefined) {
        return concrete.prototype.asEphemerisSource.call(source);
    }
    return undefined;
}

`;
  if (orbits)
    patched += `
function __packConstellationSeasonsInputs(lawsInput, trajectoriesInput) {
    if (!Array.isArray(lawsInput)) {
        throw new TypeError("laws must be an array of GnssAttitudeLaw handles or null/undefined");
    }
    const n = lawsInput.length;
    const isFn = typeof trajectoriesInput === "function";
    if (!isFn && !Array.isArray(trajectoriesInput)) {
        throw new TypeError("trajectories must be an array of OrbitAttitudeTrajectory handles or a factory function");
    }
    if (!isFn && trajectoriesInput.length !== n) {
        throw new TypeError("laws length (" + n + ") must match trajectories length (" + trajectoriesInput.length + ")");
    }
    const lawIndices = new Int32Array(n);
    const laws = [];
    const trajectories = [];
    for (let i = 0; i < n; i++) {
        const law = lawsInput[i];
        if (law == null) {
            lawIndices[i] = -1;
        } else {
            if (!(law instanceof GnssAttitudeLaw) || !law[__ptr]) {
                throw new TypeError("laws[" + i + "] must be a live GnssAttitudeLaw handle or null/undefined" + __entryHint(law));
            }
            lawIndices[i] = laws.length;
            laws.push(law);
        }
        const traj = isFn ? trajectoriesInput(i) : trajectoriesInput[i];
        if (!(traj instanceof OrbitAttitudeTrajectory) || !traj[__ptr]) {
            throw new TypeError("trajectories[" + i + "] must be a live OrbitAttitudeTrajectory handle" + __entryHint(traj));
        }
        trajectories.push(traj);
    }
    return { lawIndices, laws, trajectories };
}

function __normalizePredictionQualityOptions(options, explicitGrid) {
    let fromOptions;
    if (options != null && typeof options === "object") {
        fromOptions = __options(options, "options").grid;
    }
    if (fromOptions != null && explicitGrid != null) {
        throw new TypeError("pass grid either on options.grid or as an explicit argument, not both");
    }
    const chosenGrid = explicitGrid != null ? explicitGrid : fromOptions;
    let grid;
    if (chosenGrid != null) {
        _assertClass(chosenGrid, ReceiverGrid);
        grid = __cloneReceiverGridHandle.call(chosenGrid);
    }
    try {
        if (options == null) {
            return { plainOptions: undefined, grid };
        }
        if (typeof options !== "object") {
            return { plainOptions: options, grid };
        }
        const plain = __copyOptions(options, "grid");
        if (plain.sisreWeights instanceof SisreWeightSelection) {
            const fixed = plain.sisreWeights.fixedWeights;
            if (fixed === undefined) {
                plain.sisreWeights = "montenbruck2018";
            } else {
                try {
                    plain.sisreWeights = {
                        radial: fixed.radial(),
                        transverseNormalSquared: fixed.transverseNormalSquared(),
                    };
                } finally {
                    fixed.free();
                }
            }
        } else if (plain.sisreWeights instanceof SisreWeights) {
            plain.sisreWeights = {
                radial: plain.sisreWeights.radial(),
                transverseNormalSquared: plain.sisreWeights.transverseNormalSquared(),
            };
        }
        return { plainOptions: plain, grid };
    } catch (error) {
        if (grid?.[__ptr]) {
            grid.free();
        }
        throw error;
    }
}
`;
  for (const [signature, replacement] of [
    [
      "function solvePppAutoInitFloat(source, epochs, options, config, range_corrections) {",
      `function solvePppAutoInitFloat(source, epochs, options, config, range_corrections) {
    if (arguments[5] !== __sidereonInternalCall) {
        const owned = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);
        let clonedRc;
        try {
            const extracted = __extractPppRangeCorrections(config, range_corrections, "config");
            clonedRc = extracted.corrections;
            return solvePppAutoInitFloat(owned ?? source, epochs, options, extracted.plain, clonedRc, __sidereonInternalCall);
        } finally {
            owned?.free();
            if (clonedRc?.[__ptr]) clonedRc.free();
        }
    }`,
    ],
    [
      "function solvePppAutoInitFloatWithStrategy(source, epochs, options, config, strategy, range_corrections) {",
      `function solvePppAutoInitFloatWithStrategy(source, epochs, options, config, strategy, range_corrections) {
    if (arguments[6] !== __sidereonInternalCall) {
        const owned = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);
        let clonedRc;
        try {
            const extracted = __extractPppRangeCorrections(config, range_corrections, "config");
            clonedRc = extracted.corrections;
            return solvePppAutoInitFloatWithStrategy(owned ?? source, epochs, options, extracted.plain, strategy, clonedRc, __sidereonInternalCall);
        } finally {
            owned?.free();
            if (clonedRc?.[__ptr]) clonedRc.free();
        }
    }`,
    ],
    [
      "function solvePppAutoInitFixed(source, epochs, options, float_config, fixed_config, float_corrections, fixed_corrections) {",
      `function solvePppAutoInitFixed(source, epochs, options, float_config, fixed_config, float_corrections, fixed_corrections) {
    if (arguments[7] !== __sidereonInternalCall) {
        const owned = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);
        let clonedFloatRc;
        let clonedFixedRc;
        try {
            const extractedFloat = __extractPppRangeCorrections(float_config, float_corrections, "floatConfig");
            clonedFloatRc = extractedFloat.corrections;
            const extractedFixed = __extractPppRangeCorrections(fixed_config, fixed_corrections, "fixedConfig");
            clonedFixedRc = extractedFixed.corrections;
            return solvePppAutoInitFixed(owned ?? source, epochs, options, extractedFloat.plain, extractedFixed.plain, clonedFloatRc, clonedFixedRc, __sidereonInternalCall);
        } finally {
            owned?.free();
            if (clonedFloatRc?.[__ptr]) clonedFloatRc.free();
            if (clonedFixedRc?.[__ptr]) clonedFixedRc.free();
        }
    }`,
    ],
    [
      "function solvePppAutoInitFixedWithStrategy(source, epochs, options, float_config, fixed_config, strategy, float_corrections, fixed_corrections) {",
      `function solvePppAutoInitFixedWithStrategy(source, epochs, options, float_config, fixed_config, strategy, float_corrections, fixed_corrections) {
    if (arguments[8] !== __sidereonInternalCall) {
        const owned = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);
        let clonedFloatRc;
        let clonedFixedRc;
        try {
            const extractedFloat = __extractPppRangeCorrections(float_config, float_corrections, "floatConfig");
            clonedFloatRc = extractedFloat.corrections;
            const extractedFixed = __extractPppRangeCorrections(fixed_config, fixed_corrections, "fixedConfig");
            clonedFixedRc = extractedFixed.corrections;
            return solvePppAutoInitFixedWithStrategy(owned ?? source, epochs, options, extractedFloat.plain, extractedFixed.plain, strategy, clonedFloatRc, clonedFixedRc, __sidereonInternalCall);
        } finally {
            owned?.free();
            if (clonedFloatRc?.[__ptr]) clonedFloatRc.free();
            if (clonedFixedRc?.[__ptr]) clonedFixedRc.free();
        }
    }`,
    ],
  ]) {
    patched = adapter(patched, signature, replacement, `${path}: ${signature}`);
  }
  for (const [signature, fnName, operation] of [
    [
      "function assessPrediction(predicted, truth, satellites, span, options, grid) {",
      "assessPrediction",
      "assessPrediction ephemeris source adapter",
    ],
    [
      "function predictionContinuity(earlier, later, satellites, span, options, grid) {",
      "predictionContinuity",
      "predictionContinuity ephemeris source adapter",
    ],
  ]) {
    const p1 = fnName === "assessPrediction" ? "predicted" : "earlier";
    const p2 = fnName === "assessPrediction" ? "truth" : "later";
    patched = adapter(
      patched,
      signature,
      `${signature}
    if (arguments[6] !== __sidereonInternalCall) {
        const owned1 = ${p1} instanceof EphemerisSource ? null : __toOwnedEphemerisSource(${p1});
        let owned2 = null;
        let normalized;
        try {
            owned2 = ${p2} instanceof EphemerisSource ? null : __toOwnedEphemerisSource(${p2});
            normalized = __normalizePredictionQualityOptions(options, grid);
            return ${fnName}(owned1 ?? ${p1}, owned2 ?? ${p2}, satellites, span, normalized.plainOptions, normalized.grid, __sidereonInternalCall);
        } finally {
            owned1?.free();
            owned2?.free();
            if (normalized?.grid?.[__ptr]) {
                normalized.grid.free();
            }
        }
    }`,
      `${path}: ${operation}`,
    );
  }
  for (const signature of [
    "function sp3OrbitEvents(products, options) {",
    "function sp3ClockEvents(products, options) {",
  ]) {
    patched = adapter(
      patched,
      signature,
      `${signature}
    __liveHandles(products, "products", Sp3);`,
      `${path}: ${signature}`,
    );
  }
  for (const [signature, call, operation] of [
    [
      "function scoreOrbit(source, reference, satellites, options) {",
      "scoreOrbit(handle, reference, satellites, options)",
      "orbit source scoring",
    ],
    [
      "function scoreOrbitWithEarthOrientation(source, reference, satellites, options, orientation) {",
      "scoreOrbitWithEarthOrientation(handle, reference, satellites, options, orientation)",
      "orbit source scoring with Earth orientation",
    ],
    [
      "function scoreOrbitWithHermiteReference(source, reference, satellites, options, orientation) {",
      "scoreOrbitWithHermiteReference(handle, reference, satellites, options, orientation)",
      "orbit source hermite scoring",
    ],
    [
      "static fromOrbitSource(source, satellite, orientation) {",
      "OrbitAttitudeTrajectory.fromOrbitSource(handle, satellite, orientation)",
      "orbit source attitude",
    ],
  ]) {
    patched = adapter(
      patched,
      signature,
      `${signature}
    const concrete = [PredictedSp3, BroadcastOrbit, OrbitTrajectory].find(type => source instanceof type && source[__ptr]);
    if (concrete !== undefined) {
        const handle = concrete.prototype.asOrbitSource.call(source);
        try {
            return ${call};
        } finally {
            handle.free();
        }
    }${
      operation === "orbit source hermite scoring"
        ? "\n    orientation = __cloneAttitudeOrientation(orientation);"
        : ""
    }`,
      `${path}: ${operation}`,
    );
  }
  for (const [signature, call, operation] of [
    [
      "static compute(terrain, station, options, earth_model) {",
      "HorizonMask.compute(terrain, normalizedStation, extracted.plain, extracted.model, __sidereonInternalCall)",
      "HorizonMask.compute station and earthModel adapter",
    ],
    [
      "function horizonMask(terrain, station, options, earth_model) {",
      "horizonMask(terrain, normalizedStation, extracted.plain, extracted.model, __sidereonInternalCall)",
      "horizonMask station and earthModel adapter",
    ],
  ]) {
    patched = adapter(
      patched,
      signature,
      `${signature}
    if (arguments[4] !== __sidereonInternalCall) {
        const normalizedStation = __normalizeHorizonStation(station);
        const extracted = __extractHorizonEarthModel(options, earth_model);
        try {
            return ${call};
        } finally {
            if (extracted.model?.[__ptr]) extracted.model.free();
        }
    }`,
      `${path}: ${operation}`,
    );
  }
  patched = adapter(
    patched,
    "verdictForTarget(target) {",
    `verdictForTarget(target) {
        __checkHandleEntry(target);
        if (target instanceof ItrfPositionM) {
            target = Float64Array.of(target.xM, target.yM, target.zM);
        }`,
    `${path}: HorizonMask.verdictForTarget ItrfPositionM adapter`,
  );
  patched = adapter(
    patched,
    "function decodeCcsdsCds(bytes, implicit_p_field, agency_epoch_mjd) {",
    `function decodeCcsdsCds(bytes, implicit_p_field, agency_epoch_mjd) {
    __checkHandleEntry(implicit_p_field);
    if (implicit_p_field instanceof CcsdsCdsPField) {
        _assertClass(implicit_p_field, CcsdsCdsPField);
        implicit_p_field = implicit_p_field.toByte();
    }`,
    `${path}: decodeCcsdsCds CcsdsCdsPField adapter`,
  );
  patched = adapter(
    patched,
    "function decodeCcsdsCuc(bytes, implicit_p_field, agency_epoch) {",
    `function decodeCcsdsCuc(bytes, implicit_p_field, agency_epoch) {
    __checkHandleEntry(implicit_p_field);
    if (implicit_p_field instanceof CcsdsCucPField) {
        _assertClass(implicit_p_field, CcsdsCucPField);
        implicit_p_field = {
            agencyEpoch: implicit_p_field.agencyEpoch,
            coarseOctets: implicit_p_field.coarseOctets,
            fineOctets: implicit_p_field.fineOctets,
            agencyReservedBits: implicit_p_field.agencyReservedBits,
        };
    }`,
    `${path}: decodeCcsdsCuc CcsdsCucPField adapter`,
  );
  for (const signature of [
    "function lookAngleBatchAtInstants(satellites, station, instants) {",
    "function lookAngleBatchAtInstantsWithValidity(satellites, station, instants, ut1) {",
  ]) {
    patched = adapter(
      patched,
      signature,
      `${signature}
    __liveHandles(instants, "instants", ClockInstant);`,
      `${path}: ${signature}`,
    );
  }
  for (const [fnName, first, middleArgs] of [
    ["predictWithMedia", "source", "satellite, receiver_ecef_m, t_rx_j2000_s"],
    ["predictWithMediaSp3", "sp3", "satellite, receiver_ecef_m, t_rx_j2000_s"],
    ["predictWithMediaBroadcast", "broadcast", "satellite, receiver_ecef_m, t_rx_j2000_s"],
    ["predictBatchWithMedia", "source", "satellites, receivers_ecef_m, epochs_j2000_s"],
    ["predictBatchWithMediaSp3", "sp3", "satellites, receivers_ecef_m, epochs_j2000_s"],
    ["predictBatchWithMediaBroadcast", "broadcast", "satellites, receivers_ecef_m, epochs_j2000_s"],
    ["predictRangesWithMedia", "source", "requests"],
    ["emissionMediaBatch", "source", "satellites, emission_epochs_j2000_s, receiver_ecef_m"],
    ["observableMediaCorrections", "receiver", "elevation_rad, azimuth_rad, t_rx_j2000_s"],
  ]) {
    const signature = `function ${fnName}(${first}, ${middleArgs}, options, ionex) {`;
    const polymorphic = first === "source";
    const sourcePrep = polymorphic
      ? "const ownedSource = source instanceof EphemerisSource ? null : __toOwnedEphemerisSource(source);"
      : "const ownedSource = null;";
    const passedFirst = polymorphic ? "ownedSource ?? source" : first;
    patched = adapter(
      patched,
      signature,
      `${signature}
    if (arguments[${middleArgs.split(", ").length + 3}] !== __sidereonInternalCall) {
        ${sourcePrep}
        let extracted;
        try {
            extracted = __extractMediaPredictIonex(options, ionex);
            return ${fnName}(${passedFirst}, ${middleArgs}, extracted.plain, extracted.ionex, __sidereonInternalCall);
        } finally {
            ownedSource?.free();
            if (extracted?.ionex?.[__ptr]) extracted.ionex.free();
        }
    }`,
      `${path}: ${fnName} non-consuming media adapter`,
    );
  }
  patched = adapter(
    patched,
    "function observeFromBodySurface(observer, orientation, target, options, spk, spk_kernels) {",
    `function observeFromBodySurface(observer, orientation, target, options, spk, spk_kernels) {
    if (arguments[6] !== __sidereonInternalCall) {
        const extracted = __extractBodyTargetKernels(target, spk, spk_kernels);
        try {
            return observeFromBodySurface(observer, orientation, extracted.plain, options, extracted.spk, extracted.spkKernels, __sidereonInternalCall);
        } finally {
            if (extracted.spk?.[__ptr]) extracted.spk.free();
            if (extracted.spkKernels?.[__ptr]) extracted.spkKernels.free();
        }
    }`,
    `${path}: observeFromBodySurface non-consuming kernel adapter`,
  );
  if (positioning)
    patched += `
function __extractIonosphereSlot(iono) {
    __checkHandleEntry(iono);
    if (iono instanceof Ionex) {
        _assertClass(iono, Ionex);
        return { replaced: true, ionex: __cloneIonexHandle.call(iono), hadInline: true };
    }
    if (
        iono != null &&
        typeof iono === "object" &&
        !Array.isArray(iono) &&
        iono.kind === "ionex" &&
        Object.prototype.hasOwnProperty.call(iono, "ionex")
    ) {
        const inline = iono.ionex;
        const copy = Object.assign({}, iono);
        delete copy.ionex;
        if (inline == null) {
            return { replaced: copy, ionex: undefined, hadInline: false };
        }
        _assertClass(inline, Ionex);
        return { replaced: copy, ionex: __cloneIonexHandle.call(inline), hadInline: true };
    }
    return { replaced: iono, ionex: undefined, hadInline: false };
}

function __extractMediaPredictIonex(options, explicitIonex) {
    __checkHandleEntry(options);
    let inlineIonex;
    let hadInline = false;
    let plain = options;
    if (options != null && typeof options === "object" && !Array.isArray(options)) {
        const media = options.media;
        __checkHandleEntry(media);
        if (Object.prototype.hasOwnProperty.call(options, "ionosphere")) {
            const res = __extractIonosphereSlot(options.ionosphere);
            if (res.replaced !== options.ionosphere) {
                plain = Object.assign({}, options, { ionosphere: res.replaced });
            }
            inlineIonex = res.ionex;
            hadInline = res.hadInline;
        }
        if (
            media != null &&
            typeof media === "object" &&
            !Array.isArray(media) &&
            Object.prototype.hasOwnProperty.call(media, "ionosphere")
        ) {
            const res = __extractIonosphereSlot(media.ionosphere);
            if (res.hadInline && hadInline) {
                inlineIonex?.free();
                res.ionex?.free();
                throw new TypeError("MediaPredictOptions cannot specify ionex in both media.ionosphere and top-level ionosphere");
            }
            if (res.replaced !== media.ionosphere) {
                const mediaCopy = Object.assign({}, media, { ionosphere: res.replaced });
                plain = Object.assign({}, plain, { media: mediaCopy });
            }
            if (res.hadInline) {
                inlineIonex = res.ionex;
                hadInline = true;
            }
        }
    }
    if (explicitIonex != null) {
        if (hadInline) {
            inlineIonex?.free();
            throw new TypeError("pass ionex either in options or as an explicit argument, not both");
        }
        _assertClass(explicitIonex, Ionex);
        return { plain, ionex: __cloneIonexHandle.call(explicitIonex) };
    }
    return { plain, ionex: inlineIonex };
}

`;
  if (orbits)
    patched += `
function __extractBodyTargetKernels(target, explicitSpk, explicitSpkKernels) {
    __checkHandleEntry(target);
    let spk;
    let spkKernels;
    let plain = target;
    try {
        if (target != null && typeof target === "object" && !Array.isArray(target)) {
            if (
                (target.kind === "spk" || target.kind === "barycentricState") &&
                Object.prototype.hasOwnProperty.call(target, "kernel")
            ) {
                const inline = target.kernel;
                plain = Object.assign({}, target);
                delete plain.kernel;
                if (inline != null) {
                    if (explicitSpk != null) {
                        throw new TypeError("pass kernel either in target.kernel or as an explicit argument, not both");
                    }
                    _assertClass(inline, Spk);
                    spk = __cloneSpkHandle.call(inline);
                }
            }
            if (
                target.kind === "spkKernels" &&
                Object.prototype.hasOwnProperty.call(target, "kernels")
            ) {
                const inline = target.kernels;
                plain = Object.assign({}, plain);
                delete plain.kernels;
                if (inline != null) {
                    if (explicitSpkKernels != null) {
                        throw new TypeError("pass kernels either in target.kernels or as an explicit argument, not both");
                    }
                    _assertClass(inline, SpkKernels);
                    spkKernels = __cloneSpkKernelsHandle.call(inline);
                }
            }
        }
        if (explicitSpk != null && spk === undefined) {
            _assertClass(explicitSpk, Spk);
            spk = __cloneSpkHandle.call(explicitSpk);
        }
        if (explicitSpkKernels != null && spkKernels === undefined) {
            _assertClass(explicitSpkKernels, SpkKernels);
            spkKernels = __cloneSpkKernelsHandle.call(explicitSpkKernels);
        }
        return { plain, spk, spkKernels };
    } catch (error) {
        if (spk?.[__ptr]) spk.free();
        if (spkKernels?.[__ptr]) spkKernels.free();
        throw error;
    }
}

for (const [proto, methodName, argIndex] of [
${instantMethods.map(([owner, method]) => `    [${owner}.prototype, "${method}", 1],`).join("\n")}
]) {
    const orig = proto[methodName];
    proto[methodName] = function(...args) {
        __liveHandles(args[argIndex], "instants", ClockInstant);
        return orig.apply(this, args);
    };
}

`;
  patched += `
const __origExtendModernRecords = BroadcastEphemeris.prototype.extendModernRecords;
BroadcastEphemeris.prototype.extendModernRecords = function(records) {
    return __origExtendModernRecords.call(this, __liveHandles(records, "records", ModernBroadcastRecord));
};

const __origFromModernEphemerides = RinexNavFile.fromModernEphemerides;
RinexNavFile.fromModernEphemerides = function(records) {
    return __origFromModernEphemerides.call(this, __liveHandles(records, "records", ModernBroadcastRecord));
};
`;
  patched = adaptSourceParameters(patched, "RinexSppSource", "__toOwnedRinexSppSource");
  patched = adaptSourceParameters(patched, "EphemerisSource", "__toOwnedEphemerisSource");
  // The other classes that calls take by value: a call gets a copy of the handle.
  const copied = [
    "AirborneModel",
    "CartesianState",
    "DegradationParams",
    "ExactEpoch",
    "Ionex",
    "ObservationFilter",
    "OpmCovariance",
    "OpmKeplerian",
    "OpmSpacecraft",
    "PppCorrectionLookup",
    "PppCycleSlipConfig",
    "PppKinematicConfig",
    "PppKinematicMotionModel",
    "PppKinematicPositionProcessNoise",
    "PppKinematicProcessNoise",
    "PppKinematicState",
    "PppPhaseContinuity",
    "PppRaimConfig",
    "PppRangeCorrections",
    "PppReceiverAntennaOptions",
    "PppSatelliteClockCorrections",
    "PppTecConfig",
    "SignalPolicy",
  ].filter(
    (name) =>
      included(name) &&
      (orbits || name !== "CartesianState") &&
      (positioning || name !== "ExactEpoch"),
  );
  const taken =
    /(_assertClass\((\w+), (\w+)\);(?:(?!_assertClass)[\s\S]){0,160}?)\2\.__destroy_into_raw\(\)/g;
  const reached = new Set();
  patched = patched.replace(taken, (_, before, name, className) => {
    const copy = copied.includes(className);
    if (copy) reached.add(className);
    const value = copy ? `__copyHandles.get(${className}).call(${name})` : name;
    return `${before}__destroy${className}.call(${value})`;
  });
  const unreached = copied.filter((className) => !reached.has(className));
  if (unreached.length > 0) {
    throw new Error(`${path}: no call takes a ${unreached.join(", ")} by value`);
  }
  // The classes that calls take in an array: a call gets a copy of each handle.
  const copiedInArrays = [
    "BroadcastRecordJs",
    "ClockInstant",
    "ForceModel",
    "GnssAttitudeLaw",
    "GnssProductIdentity",
    "GroundStation",
    "Iers2010EopSample",
    "InertialPositionSample",
    "Ionex",
    "ModernBroadcastRecord",
    "OemCovariance",
    "OemSegment",
    "OemState",
    "OpmManeuver",
    "OrbitAttitudeTrajectory",
    "OrientedPreciseEphemerisStateSample",
    "PolarMotionSample",
    "PppPcvSample",
    "PppReceiverAntennaFrequency",
    "Sp3",
    "TrajectorySample",
    "VariationalEpoch",
  ].filter((name) => included(name) && (orbits || name !== "ClockInstant"));
  for (const className of copiedInArrays) {
    const signature = `if (!(jsValue instanceof ${className})) {
            return 0;
        }
        return jsValue.__destroy_into_raw();`;
    patched = replaceExactly(
      patched,
      signature,
      `if (!(jsValue instanceof ${className}) || !jsValue[__ptr]) {
            return 0;
        }
        return __destroy${className}.call(__copyHandles.get(${className}).call(jsValue));`,
      `${path}: ${className} in an array`,
    );
  }
  // Shared classes can have consumers in only one subject. Hide their
  // copy helpers even in the entry with no consuming call.
  const copiedClasses = [
    ...new Set([...copied, ...copiedInArrays, "ClockInstant", "CartesianState", "ExactEpoch"]),
  ];
  for (const name of copiedClasses) {
    const body = classBody(text, name);
    if (!body.includes("    __copyHandle(") && !body.includes("    clone(")) {
      throw new Error(`${path}: missing copy operation on ${name}`);
    }
  }
  patched += `
const __copyHandles = new Map([${copiedClasses.join(", ")}].map((handleClass) => {
    const copy = handleClass.prototype.__copyHandle ?? handleClass.prototype.clone;
    delete handleClass.prototype.__copyHandle;
    return [handleClass, copy];
}));
`;
  const tokens = [
    ["PropagationContext", "__propagationContextToken"],
    ["BiasSet", "__biasSetToken"],
    ["SpaceWeatherTable", "__spaceWeatherTableToken"],
    ["SbasIonoGrid", "__sbasIonoGridToken"],
  ].filter(([name]) => included(name));
  for (const [name, method] of tokens) requireMethod(text, path, name, method);
  const clones = ["ExactEpoch", "TimeScales", "ForceModel", "Omm", "Sgp4Satellite"].filter(
    included,
  );
  for (const name of clones) requireMethod(text, path, name, "clone");
  return (
    patched +
    `
const __tokens = {
    ${tokens.map(([name, method]) => `${name}: [${name}, ${name}.prototype.${method}]`).join(",\n    ")}
};
function __handleToken(value, name) {
    const [type, read] = __tokens[name];
    if (value instanceof type && value[__ptr]) return read.call(value);
}

const __clones = [${clones.join(", ")}].map(type => [type, type.prototype.clone]);
function __cloneValue(value) {
    if (!__handlePointer(value)) return undefined;
    for (const [type, clone] of __clones) {
        if (value instanceof type) return clone.call(value);
    }
}
`
  );
}

/** A parameter as the errors of the package name it: the glue has `epochs_unix_us`. */
const shownName = (name) =>
  name.replace(/^_/, "").replace(/_(\w)/g, (_, letter) => letter.toUpperCase());

// The generated glue reads `length` and `charCodeAt` of whatever stands in the
// place of a text. A number or an object then gives a wrong length, and the call
// ends in a memory error of the module. Refuse it by name before the call.
function patchTextArguments(text, path) {
  const calls = /passStringToWasm0\((\w+), wasm\.__wbindgen_malloc, wasm\.__wbindgen_realloc\)/g;
  const definition = "function passStringToWasm0(arg, malloc, realloc) {";
  const arrayDefinition = "function passArrayJsValueToWasm0(array, malloc) {";
  if (
    !calls.test(text) ||
    text.split(definition).length !== 2 ||
    text.split(arrayDefinition).length !== 2
  ) {
    throw new Error(`cannot check the text arguments in ${path}`);
  }
  // An array of texts is passed like any other array. Its parameter comment is
  // the only place in the glue that names the type of the elements.
  const withTextArrays = text
    .split(/(?=\/\*\*)/)
    .map((part) => {
      const names = [...part.matchAll(/@param \{string\[\][^}]*\} \[?(\w+)/g)].map((m) => m[1]);
      return names.reduce(
        (code, name) =>
          code.replaceAll(
            `passArrayJsValueToWasm0(${name}, wasm.__wbindgen_malloc)`,
            `passArrayJsValueToWasm0(${name}, wasm.__wbindgen_malloc, "${shownName(name)}")`,
          ),
        part,
      );
    })
    .join("");
  return withTextArrays
    .replace(
      calls,
      (_call, name) =>
        `passStringToWasm0(${name}, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc, "${shownName(name)}")`,
    )
    .replace(
      definition,
      `function passStringToWasm0(arg, malloc, realloc, name) {
    if (typeof arg !== "string") {
        throw new TypeError(\`\${name} must be a string, got \${arg === null ? "null" : typeof arg}\`);
    }`,
    )
    .replace(
      arrayDefinition,
      `function passArrayJsValueToWasm0(array, malloc, textsName) {
    if (typeof array !== "object" || array === null || !__isLength(array.length)) {
        const name = textsName === undefined ? "the argument" : textsName;
        throw new TypeError(\`\${name} must be an array, got \${array === null ? "null" : typeof array}\`);
    }
    if (textsName !== undefined) {
        for (let i = 0; i < array.length; i++) {
            if (typeof array[i] !== "string") {
                throw new TypeError(\`\${textsName}[\${i}] must be a string, got \${array[i] === null ? "null" : typeof array[i]}\`);
            }
        }
    }`,
    );
}

// The generated glue passes one argument after the other: it allocates a text or an array and
// takes the copy of a handle, and then looks at the next argument. If that one is refused, what
// was taken before stays in the memory of the module. All arguments of such a call are checked
// before the first is passed, and the error names the argument. A list and a value of an enum are
// checked in every call: the glue would cut their numbers to the width of the type, and a length
// that is none ends in a trap.
const ARGUMENT_CHECKS = `
function __textArgument(value, name) {
    if (typeof value !== "string") {
        throw new TypeError(\`\${name} must be a string, got \${value === null ? "null" : typeof value}\`);
    }
}

function __isLength(value) {
    return Number.isInteger(value) && value >= 0;
}

function __arrayArgument(value, name) {
    if (typeof value !== "object" || value === null || !__isLength(value.length)) {
        throw new TypeError(\`\${name} must be an array, got \${value === null ? "null" : typeof value}\`);
    }
}

function __kindOf(value) {
    return value === null ? "null" : typeof value;
}

// An enum object has the name of each value under the value.
function __enumArgument(value, name, values, enumName) {
    if (typeof value !== "number") {
        throw new TypeError(\`\${name} must be a \${enumName} value, got \${__kindOf(value)}\`);
    }
    if (values[value] === undefined) {
        throw new RangeError(\`\${name} must be a \${enumName} value, got \${value}\`);
    }
}

function __enumTuplesArgument(rows, name, ...columns) {
    __arrayArgument(rows, name);
    for (let i = 0; i < rows.length; i++) {
        __arrayArgument(rows[i], \`\${name}[\${i}]\`);
        for (let j = 0; j < columns.length; j++) {
            __enumArgument(rows[i][j], \`\${name}[\${i}][\${j}]\`, ...columns[j]);
        }
    }
}

// Whether a list is a typed array of the parameter, which holds nothing else. TypedArray.set
// would cut the numbers of another list to the width of the parameter.
function __holdsOnly(values, name, arrayClass) {
    if (values instanceof arrayClass) return true;
    __arrayArgument(values, name);
    // The same class of another realm.
    return ArrayBuffer.isView(values) && values[Symbol.toStringTag] === arrayClass.name;
}

function __integersArgument(values, name, arrayClass, min, max) {
    if (__holdsOnly(values, name, arrayClass)) return;
    for (let i = 0; i < values.length; i++) {
        const value = values[i];
        if (typeof value !== "number") {
            throw new TypeError(\`\${name}[\${i}] must be a number, got \${__kindOf(value)}\`);
        }
        if (!Number.isInteger(value) || value < min || value > max) {
            throw new RangeError(\`\${name}[\${i}] must be an integer from \${min} to \${max}, got \${value}\`);
        }
    }
}

function __textsArgument(values, name) {
    __arrayArgument(values, name);
    for (let i = 0; i < values.length; i++) __textArgument(values[i], \`\${name}[\${i}]\`);
}

function __handlesArgument(values, name, handleClass) {
    __arrayArgument(values, name);
    for (let i = 0; i < values.length; i++) _assertClass(values[i], handleClass, \`\${name}[\${i}]\`);
}

function __numberArgument(value, name) {
    if (typeof value === "bigint" || typeof value === "symbol") {
        throw new TypeError(\`\${name} must be a number, got \${typeof value}\`);
    }
}

function __bigintArgument(value, name) {
    if (typeof value !== "bigint") {
        throw new TypeError(\`\${name} must be a bigint, got \${value === null ? "null" : typeof value}\`);
    }
}

function __bigintsArgument(values, name) {
    if (__holdsOnly(values, name, BigInt64Array)) return;
    for (let i = 0; i < values.length; i++) {
        const value = values[i];
        __bigintArgument(value, \`\${name}[\${i}]\`);
        if (value < -9223372036854775808n || value > 9223372036854775807n) {
            throw new RangeError(\`\${name}[\${i}] must be between -9223372036854775808n and 9223372036854775807n, got \${value}n\`);
        }
    }
}
`;

const INTEGER_ARRAYS = new Map([
  ["Uint8Array", [0, 255]],
  ["Int8Array", [-128, 127]],
  ["Uint16Array", [0, 65535]],
  ["Int16Array", [-32768, 32767]],
  ["Uint32Array", [0, 4294967295]],
  ["Int32Array", [-2147483648, 2147483647]],
]);

/** The check of a parameter of the type `plain`, if that type has an enum. */
function enumCheck(plain, name, shown, enums) {
  const words = plain.match(/\w+/g) ?? [];
  if (!words.some((word) => enums.has(word))) return undefined;
  if (enums.has(plain)) return `__enumArgument(${name}, "${shown}", ${plain}, "${plain}")`;
  const labelled = plain.match(/^(\w+) \| string$/)?.[1];
  if (enums.has(labelled)) {
    return `if (typeof ${name} !== "string") __enumArgument(${name}, "${shown}", ${labelled}, "${labelled}")`;
  }
  const columns = plain.match(/^\[(\w+(?:, \w+)*)\]\[\]$/)?.[1].split(", ");
  if (columns?.every((column) => enums.has(column))) {
    const values = columns.map((column) => `[${column}, "${column}"]`);
    return `__enumTuplesArgument(${name}, "${shown}", ${values.join(", ")})`;
  }
  throw new Error(`no check for the parameter ${name} of type ${plain}`);
}

const INTEGER_LIST = /(?<!function )passArray(?:8|16|32|64)ToWasm0\((\w+), /g;
const isAdapted = (code, name) => new RegExp(`^ *(?:const|let) ${name}\\b`, "m").test(code);

function argumentChecks(doc, code, classes, enums) {
  const types = [...doc.matchAll(/@param \{([^\n]*)\} \[?(\w+)/g)].map((found) => found.slice(1));
  // Without a text, an array or a copied handle, a refused argument keeps nothing in the
  // memory, and only the enums are checked here.
  const copies = /pass(?:String|Array\w+)ToWasm0\(|__copyHandles\.get\(/.test(code);
  const checks = [];
  for (const [type, name] of types) {
    // An adapter reads this one out of the options and has checked it.
    if (isAdapted(code, name)) continue;
    const plain = type.replace(/^readonly /, "").replace(/(?: \| (?:null|undefined))+$/, "");
    const handleClass = code.match(new RegExp(`_assertClass\\(${name}, (\\w+), `))?.[1];
    const passed = code.match(new RegExp(`(pass(?:String|Array\\w+)ToWasm0)\\(${name}, `))?.[1];
    const element = plain.match(/^(\w+)\[\]$/)?.[1];
    const shown = shownName(name);
    const checkEnum = enumCheck(plain, name, shown, enums);
    if (checkEnum !== undefined) {
      checks.push(plain === type ? `${checkEnum};` : `if (!isLikeNone(${name})) ${checkEnum};`);
      continue;
    }
    if (!copies) continue;
    let check;
    if (handleClass !== undefined) check = `_assertClass(${name}, ${handleClass}, "${shown}")`;
    else if (passed === "passStringToWasm0") check = `__textArgument(${name}, "${shown}")`;
    else if (passed === "passArrayJsValueToWasm0" && classes.has(element)) {
      check = `__handlesArgument(${name}, "${shown}", ${element})`;
    } else if (passed !== undefined && code.includes(`_malloc, "${shown}")`)) {
      check = `__textsArgument(${name}, "${shown}")`;
    } else if (passed === "passArray64ToWasm0" && plain === "BigInt64Array") {
      check = `__bigintsArgument(${name}, "${shown}")`;
    } else if (passed !== undefined && INTEGER_ARRAYS.has(plain)) {
      const [min, max] = INTEGER_ARRAYS.get(plain);
      check = `__integersArgument(${name}, "${shown}", ${plain}, ${min}, ${max})`;
    } else if (/^passArray(?:8|16|32|64)ToWasm0$/.test(passed ?? "")) {
      throw new Error(`no range for the list ${name} of type ${type}`);
    } else if (passed !== undefined) check = `__arrayArgument(${name}, "${shown}")`;
    else if (plain === "bigint") check = `__bigintArgument(${name}, "${shown}")`;
    else if (plain === "number") check = `__numberArgument(${name}, "${shown}")`;
    if (check === undefined) continue;
    checks.push(
      code.includes(`isLikeNone(${name})`) ? `if (!isLikeNone(${name})) ${check};` : `${check};`,
    );
  }
  return checks;
}

function patchArgumentChecks(text, path) {
  const definition =
    /function _assertClass\(instance, klass\) \{\n {4}if \(!\(instance instanceof klass\)\) \{\n.*\n {4}\}\n\}/;
  if (!definition.test(text)) throw new Error(`cannot check the handle arguments in ${path}`);
  const classes = new Set(
    [...text.matchAll(/^(?:export )?class (\w+)/gm)].map((found) => found[1]),
  );
  const enums = new Set(
    [...text.matchAll(/^(?:export )?const (\w+) = Object\.freeze\(\{$/gm)].map((found) => found[1]),
  );
  if (enums.size === 0) throw new Error(`no enum in ${path}`);
  const named = text
    .replace(
      definition,
      `function _assertClass(instance, klass, name = "the argument") {
    if (!(instance instanceof klass) || !instance[__ptr]) {
        throw new TypeError(\`\${name} must be a live \${klass.name} handle\` + __entryHint(instance));
    }
}`,
    )
    .replace(
      /_assertClass\((\w+), (\w+)\);/g,
      (_, name, klass) => `_assertClass(${name}, ${klass}, "${shownName(name)}");`,
    );
  const checked = named
    .split(/(?=\/\*\*)/)
    .map((part) => {
      const end = part.indexOf("*/");
      const code = part.slice(end + 2);
      const taken = code.split("__copyHandles.get(").length - 1;
      if (end < 0) return part;
      const checks = argumentChecks(part.slice(0, end), code, classes, enums);
      const handles = checks.filter((check) => check.includes("__handlesArgument("));
      const values = checks.filter((check) =>
        /__(?:array|integers|bigints|enum|enumTuples)Argument\(/.test(check),
      );
      if (checks.length < 2 && handles.length === 0 && values.length === 0) return part;
      const first = code.search(
        /^ *(?:(?:const|let|var) (?:ptr|len)\d|if \(!isLikeNone\(\w+\)\) \{|_assert(?:Class|Num|Boolean|BigInt)\(|(?:const ret = )?wasm\.\w+\()/m,
      );
      if (first < 0) {
        if (taken > 0 || handles.length > 0 || values.length > 0) {
          throw new Error(`${path}: no place for ${checks[0]}`);
        }
        return part;
      }
      const place = code.slice(first).match(/^ */)[0];
      const copies = /pass(?:String|Array\w+)ToWasm0\(|__copyHandles\.get\(/.test(code);
      const self =
        copies && /wasm\.\w+\(this\.__wbg_ptr/.test(code)
          ? ['_assertClass(this, this.constructor, "this");']
          : [];
      const added = [...self, ...checks].map((check) => `${place}${check}\n`).join("");
      return part.slice(0, end + 2) + code.slice(0, first) + added + code.slice(first);
    })
    .join("");
  for (const part of checked.split(/(?=\/\*\*)/)) {
    const lists = [...part.matchAll(INTEGER_LIST)].map(([, name]) => [
      name,
      "(?:integers|bigints)",
    ]);
    const ofEnums = [...part.matchAll(/@param \{([^\n]*)\} \[?(\w+)/g)]
      .filter(([, type]) => type.match(/\w+/g)?.some((word) => enums.has(word)))
      .map(([, , name]) => [name, "enum(?:Tuples)?"]);
    for (const [name, kind] of [...lists.filter(([name]) => !isAdapted(part, name)), ...ofEnums]) {
      if (!new RegExp(`__${kind}Argument\\(${name}, `).test(part)) {
        throw new Error(`${path}: ${name} is passed without a check of its value`);
      }
    }
  }
  const guarded = replaceExactly(
    checked,
    "const ret = Object.getOwnPropertyNames(arg0);",
    "const ret = __inputNames(arg0);",
    path,
  );
  return patchHandles(
    catchHandleReads(inlineInputReads(guarded, path), path) + ARGUMENT_CHECKS,
    path,
  );
}

// Both loaders look for sidereon_bg.wasm in their own directory. Only the
// CommonJS loader and its declarations need to move out of the Node build.
const webWasm = process.argv[2] ? `${node}/web/sidereon_bg.wasm` : `${web}/sidereon_bg.wasm`;
const nodeWasm = `${node}/sidereon_bg.wasm`;
if (!readFileSync(webWasm).equals(readFileSync(nodeWasm))) {
  throw new Error(`${webWasm} and ${nodeWasm} differ, cannot share one WebAssembly file`);
}

const webDeclarations = patchDeclarations(`${web}/sidereon.d.ts`);
const nodeDeclarations = patchDeclarations(`${node}/sidereon.d.ts`);
const nodePath = `${node}/sidereon.js`;
const webPath = `${web}/sidereon.js`;
const patchedNodeJs = patchArgumentChecks(
  patchTextArguments(patchOrbitAdapters(patchNodePathAdapters(nodePath), nodePath), nodePath),
  nodePath,
);
const patchedWebJs = patchArgumentChecks(
  patchTextArguments(patchOrbitAdapters(readFileSync(webPath, "utf8"), webPath), webPath),
  webPath,
);

const wasmDeclarations = [`${web}/sidereon_bg.wasm.d.ts`, `${node}/sidereon_bg.wasm.d.ts`].map(
  (path) => [path, memoryDeclarations(readFileSync(path, "utf8"), path)],
);
writeFileSync(`${web}/sidereon.d.ts`, webDeclarations);
writeFileSync(`${web}/sidereon.d.cts`, nodeDeclarations);
for (const [path, types] of wasmDeclarations) writeFileSync(path, types);
writeFileSync(`${web}/sidereon.cjs`, patchedNodeJs);
writeFileSync(webPath, patchedWebJs);
// The generated .gitignore excludes every file. Override it for npm so that
// nested entries are packed, without extra copies of the package metadata.
writeFileSync(`${web}/.npmignore`, "README.md\nLICENSE\npackage.json\n");
