# Changelog

## [Unreleased]

## [4.19.0] - 2027-01-02

### Added

- Previously all imports loaded the complete WebAssembly file. Use `@neilberkman/sidereon/orbits` for orbit calculations or `@neilberkman/sidereon/positioning` for GNSS positioning to load a smaller file. The existing package import keeps the full API. Compressed with gzip, the files are 4.4 MB for orbits, 5.6 MB for positioning and 8.5 MB for the full API. The npm download grows from 10.6 MB to 22.6 MB because it includes all three.
- TypeScript distinguishes handle classes from different entries, including in inputs that also accept records. Copies made with `structuredClone` or sent by `postMessage` could select unrelated data or empty defaults. Handle checks now reject these copies and handles from other loader instances with a `TypeError`. Load the same SP3 or RINEX navigation bytes in each entry, or make both calls through one full instance.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.19.0 releases.
- The full WebAssembly file shrinks from 23.0 MB to 22.1 MB.
- Use objects with named fields for records and options. Arrays, bare `Map` and `Set` inputs can now raise `TypeError` where they previously selected defaults. Documented lists and tuples still work.
- SP3 system and satellite limits, force scales and satellite clock series accept objects, maps and sets of pairs. Both pair slots are required. Unknown options in entries now raise `TypeError`.
- `null` and `undefined` normally omit options and named values, including satellite event thresholds, `additionalForces` and IONEX mapping fields. Null can still disable SP3 checks (`orbitClass`/`speedBound`, `residualToleranceM`, `holdOutToleranceM`, `orbitResidualTolerance`), the `gapFit` and `productDisagreementBoundM` tests of `sp3OrbitEvents` or media ionosphere corrections, delete RINEX header fields or supply scenario data.

### Fixed

- Failed conversions of individual handles, malformed pairs and oversized sparse inputs could prevent reuse or disposal. When decoding records, including scenarios, throwing getters and iterators now propagate their exceptions or report the cause in a `TypeError`.
- Iterable options use the first `Symbol.iterator` read. A missing or null method selects the object form where supported. Malformed iterators and detached typed arrays can report different errors. Numeric lists can bypass an overridden typed array length.

## [4.18.0] - 2026-12-31

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.18.0 releases.
- Node and browsers now share one WebAssembly file. The package download shrinks from 19.7 MB to 10.8 MB and the unpacked size from 58.0 MB to 34.6 MB. Direct imports from `pkg-node/` no longer work. In Node, use `import * as sidereon from "@neilberkman/sidereon"` or `const sidereon = require("@neilberkman/sidereon")`.
- `new DegradationParams()` and `DegradationParams.defaultParams()` give the case in which the degradation parameters are not applied: `epsFcM` is 8, where it was 0. ICAO Annex 10 (Volume I, Appendix B, 3.5.5.6.2) adds 8 m to the UDRE sigma for a receiver that applies SBAS corrections without these parameters, so the former default was too small for everybody who did not compute the terms. It is also the default of `degradation` in `SbasErrorModel.fromStore` and `sbasSigmaFltM`. Default protection levels get larger: for UDREI 5 `sbasSigmaFltM` gives 8.91 m, where it gave 0.91 m. If you know that your terms are zero, pass `DegradationParams.none()`, which keeps the former numbers. If you compute the terms, set all of them, `epsFcM` too: left out it is 8, also with `rssUdre` true.
- `sbasSigmaFltM` gives `undefined` only for a UDREI without a variance, 14 and 15, and throws a `RangeError` for a sigma beyond the range of a double. The `RangeError` of `new DegradationParams(...)` for invalid terms states the rule: `deltaUdre` has to be positive, the other terms non-negative, all finite.
- The delays and variances of `SbasIonoGrid` and `SbasCorrectionStore` and position solves with such a grid take less time.

### Fixed

- `sbasSigmaFltM` (4.16.0 and 4.17.0) and `SbasErrorModel.fromStore` (0.15.0 to 4.17.0) combine the degradation terms as RTCA DO-229 and ICAO Annex 10 do. With the values of `DegradationParams.none()` these sums do not change.
  - With `rssUdre` false `epsFcM`, `epsRrcM`, `epsLtcM` and `epsErM` are added to the UDRE sigma. Their sum was combined with it as a root sum square, and the sigma was too small: 1.35 m instead of 1.91 m for UDREI 5 and one term of 1 m.
  - `deltaUdre` multiplies the UDRE sigma, with `rssUdre` false and true. It multiplied the variance. If you passed the square of the broadcast factor, pass the factor itself now.
  - `epsIonoM` is added to the GIVE sigma of each grid point, before the interpolation and the obliquity factor. It was added after both, which is too small by up to the obliquity factor where the message has `RSS_iono` 0. Where it has `RSS_iono` 1, the old sigma could be too small or too large, and the new one is an upper bound.
- `sbasSigmaFltM` gives every sigma within the range of a double. It was `undefined` where the square of a term is beyond that range, as for `epsFcM` 1e200.
- `SbasErrorModel.fromStore` multiplies the ionospheric sigma of GLONASS satellites by 1.0384, the squared ratio of the highest GLONASS L1 carrier to that of GPS. It was up to 3.8 % too small. Pierce point and obliquity factor are those at the height of the receiver, no longer those on the ground. A receiver at or above the ionospheric shell, 350 km, is refused.
- The delays and variances of `SbasIonoGrid` and `SbasCorrectionStore` (`slantDelayM`, `slantVarianceM2`, `slantVarianceWithModelM2`, `slantVarianceDo229M2`, `ionoSlantDelayM`, `ionoSlantVarianceM2`, `ionoSlantVarianceWithModelM2`, `ionoSlantVarianceDo229M2`) and `SbasErrorModel.fromStore` take the same grid points, those that ICAO Annex 10 (3.5.5.5.4) and DO-229 select from the IGP mask. The delays followed RTKLIB since 4.4.0, and the error model took the nearest points with a delay, whatever their distance, and with three points extrapolated outside their triangle, so a sigma could be too small. Position solves with an SBAS ionosphere grid change with them.
  - Between 55 and 85 degrees of latitude the corrections can change, by metres.
  - Between 75 and 85 degrees they are interpolated from two points at 75 and two at 85 degrees, each pair to the longitude of the pierce point. There are corrections beyond 85 degrees, up to 55 degrees from a cell of 10 by 10 degrees where there is none of 5 by 5, and in the cells across 180 degrees of longitude.
  - There is no delay and no variance, and the error model is refused with a `RangeError`, where a selected point is "do not use" or had no delay so far, where a selected point is not monitored and the other three cannot be used, where the mask has only three points of the cell, the pierce point is outside their triangle and no cell of 10 by 10 degrees holds it, and where only a larger cell holds the pierce point. There is no variance, and the error model is refused, where a point that is used has no valid GIVE variance. Position solves leave such a satellite out as `"sbasIonoUncovered"`.
  - Where the same points up to 75 degrees, four or three, are selected as before with the same entries, delays and variances are the same to the last bit. A point that two bands have is read from its latest entry; it was read from the lower band.
  - For `new SbasIonoGrid(...)` and a plain `sbasIono` object the points given are the mask. Points whose coordinates are not multiples of 5 degrees are not selected any more.
- `dybAxes` and `dyb` of the attitudes are orthonormal for every direction of the Sun. With the Sun nearly along the radial direction the Y axis was not perpendicular to D: by up to 1e-13 where the Sun was 1e-3 rad off, more the closer it was, and by any amount below 1e-15 rad. Below 1e-3 rad the Y axis moves by about 1e-16 divided by the angle in radians. For very short and very long vectors the axes were not unit vectors.
- `dybAxes` and the attitudes have these axes for every Sun that is not exactly along the radial direction. Where the product of the unit vectors rounded to zero, `dybAxes` threw for such a Sun as degenerate geometry, and `dyb` was `undefined`. `dybAxes` also threw for nonzero vectors shorter than about 1e-162 m.
- `nominalYaw`, `gnssAttitude`, `gnssAttitudeWithTurnTiming`, their batch forms and the attitude providers give orthonormal body axes for a velocity nearly parallel to the position. They were off by up to about 1e-8, and by up to about 1e-7 with the Sun exactly radial and an angle of 1e-8 rad. For such a Sun the yaw, which is undefined there and decided by rounding, can change. Orbits, whose velocity is never that close to radial, keep their results.
- `stationTideDisplacement` and `stationTideDisplacementBatch` refuse a displacement beyond the range of a double with a `TideError` of the kind `"INVALID_INPUT"` and the field `"displacement"`. It was infinite.
- `dopRtklib` gives zero for every DOP where one is beyond the range of a double, as for other geometries without a DOP. Some were infinite for satellites all within about 1e-308 rad of the horizon and for azimuths equal to within about 1e-313 rad. `tryDopRtklib` refused these geometries before.
- `reliabilityDesign` and `reliabilityAraim` give finite numbers or an error. With a noncentrality near the end of the range of a double the bias, the bias-to-noise ratio and the external effect were infinite. Results within the range are given now, and others are refused with an error of the kind `"INVALID_RELIABILITY_PARAMETER"`, and `reliabilityAraim` with `"invalidAllocation"`.
- `araimSatelliteIsmModelAddV30` refuses range errors and a bias outside [0, 1e30] m and a probability that is neither 0 nor in [1e-100, 1) with an error of the kind `"invalidIsm"`. It gave a model with these values, for a range error above about 1e154 m with an infinite effective sigma. `araim` refused such a model, but `reliabilityAraim` took one with an invalid bias or probability.

## [4.17.0] - 2026-12-30

### Added

- `locateSourceBatch(sensors, arrivalTimesS, propagationSpeedMS, options?)`: `locateSource` for many events with one sensor array. `arrivalTimesS` has one number array or `Float64Array` per event. The result has one row per event, `{ ok, solution, error, detail }`, with the solution of the single call, bit for bit, or its error: `error` is the text, `detail.name` the class of the exception and `detail.kind` the cause. An event that cannot be solved does not touch the other rows.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.17.0 releases.
- `locateSource`, `sourceDop` and `sourceCrlb` take less time, with the same results to the last bit.

### Fixed

- A plain array of numbers in the place of a `Uint8Array`, `Int8Array` or `Int32Array` throws a `RangeError` for a number that is no integer or that the typed array cannot hold. The error names the parameter and the index: `dates[0] must be an integer from -2147483648 to 2147483647, got 4294969316`. The number was cut before, so that `leapSecondsBatch([2 ** 32 + 2020, 1, 1])` gave the leap seconds of 2020 and a bit of 257 or 1.5 was read as 1. This holds for `leapSecondsBatch`, `lnavTow`, `lnavSubframeId`, `lnavParity`, `lnavParityValid`, `lnavDecode`, `autocorrelation`, `crossCorrelation`, `correlationAt`, `correlateAgainst` and every function that reads the bytes of a file or a message. Another typed array, such as a `Float64Array`, is checked in the same way. That refuses the chips of a code in a `Buffer` or a `Uint8Array`, where -1 stands as 255: `autocorrelation(b)` and the other three functions read it as -1 before. Write `new Int8Array(b.buffer, b.byteOffset, b.length)` for such a `b`. Lists of numbers that fit give the same results as before.
- An element of such a list that is no number throws a `TypeError` with its index: `dates[1] must be a number, got null`. `null`, `undefined`, `false` and `""` counted as 0, `true` as 1 and `"5"` as 5. Write the numbers instead, or `values.map(Number)`. An object such as `new Number(1)` is refused too, here and in the place of an enum.
- A list of bigints, such as the epochs of `sunMoonEci`, `gcrsToTeme` or `propagate`, throws a `RangeError` with the index for one that does not fit in 64 bits: `[2n ** 64n + 5n]` was read as `[5n]`, and `2n ** 64n - 5n` in a `BigUint64Array` as -5. An element that is no bigint throws a `TypeError` with its index in every function. In ten functions, among them `sunMoonEci`, `sunMoonEcef` and the `propagate` and `groundTrack` of a `Tle`, such a refused list stayed in the memory of the module.
- What is no list in the place of a list throws a `TypeError` that names the parameter, also where it is the only list of a function: a number was read as an empty list there. An object with a negative or fractional length is no list; a negative one ended in `RuntimeError: unreachable`.
- Every parameter that takes a value of an enum refuses another number with a `RangeError` that names the parameter and the enum: `system must be a GnssSystem value, got 4294967296`. Many of them cut the number to 32 bits, so that `gnssSystemLetter(2 ** 32)` and `gnssSystemLetter(NaN)` gave `"G"` and `gnssSystemLetter(1.5)` gave `"R"`; an optional one also read the first number after its last value as not stated. For a number that no value has, these threw an `Error` with the text `invalid enum value passed`, and the others a `RangeError` in several wordings.
- What is no number throws a `TypeError` in the place of an enum: `system must be a GnssSystem value, got string`. `"1"` and `true` were read as 1 and `null` as 0. `undefined` and `null` stay valid where the parameter is optional, and so does a label where the parameter takes one. Write the value of the enum, such as `GnssSystem.Glonass`.
- The errors for a wrong text, number, bigint, list or handle name the parameter as JavaScript writes it: `epochsUnixUs must be an array, got number`. They had the spelling of the declarations, `epochs_unix_us`. Code that reads the name out of such a message has to look for the new one. The errors from inside the module keep their names, as in `invalid time model tow_s: must be finite`.

## [4.16.0] - 2026-12-29

### Added

- `metadata.ionosphereModels` of a position solution: the ionosphere model that corrected each system. The last solution of an unresolved fault has it as well.
- `residualRmsM` of a position solution: the root mean square of its residuals.
- `klobucharGps20040101()`: the GPS coefficients that RTKLIB takes where it has none.
- `visibleFromSatellitesOutcomes` and `visibleOutcomes` of a `Constellation`: one outcome per satellite, with the error of one that has no state.
- `stationCoverage` of a `CoverageGrid`: for each station the visible satellites, the largest elevation, and the satellites without a look angle with their errors.
- `validateSolution` checks a finished `SppSolution` against the limits of a solve, and `validateSolutionValues` the position, the residuals and the dilution of precision of a solution of another origin.
- `validateSp3MergeOptions` checks the options of `mergeSp3` without products.
- `SignalPolicy.rtcmDefault()`: the codes that `sppInputsFromRtcmMsm` takes without a policy.
- `referenceRangeKm` of `satelliteVisualMagnitude` can be left out: 1000 km, the range of a standard magnitude.
- `solveSpp`, `solveSppBatch`, `solveSppWithFde`, `dgnssCorrections` and `dgnssSolve` as functions over any ephemeris source: `Sp3`, `Sp3Selection`, `BroadcastEphemeris`, samples and interpolants, SSR-corrected and SBAS-corrected ephemerides, an `EphemerisSource`, and the two sources below. The methods of `Sp3` and `BroadcastEphemeris` stay.
- `EphemerisFunctionSource`: a function of the caller as an ephemeris source. It gets the satellite and the time and returns position, clock and, where known, velocity, group delay, relativistic clock term and variance. An exception it throws ends the call and is thrown as it is.
- `IonosphereSetSource`: an ephemeris source with ionosphere coefficients of the caller for GPS, BeiDou, Galileo, QZSS and NavIC, which a solve takes where its request states none.
- `solveStatic`, `solveVelocity`, `solveWithExactEpoch`, `solveStaticReferenceStationRinex`, `sppInputsFromRinexObs`, `sppInputsFromRtcmMsm`, `solveSppFromRinexObs`, `solvePppFloat` and `solvePppFixed`, with their variants with corrections, take every ephemeris source. The first two and the PPP functions took an `Sp3`.
- `solveSpp` takes a `strategy` or a `solver`, and `solveRtkFloat`, `solveRtkFixed`, `solvePppFloat` and `solvePppFixed` a strategy as their last argument: `"reference"`, the default, or `"canonical"`, for position solves also `"ownedDeterministic"`. `describeEstimationStrategy` gives the operation order and the residual tests of a strategy, `ambiguityIdPolicy` how the integers of a solve are formed and accepted.
- `solveDopplerVelocity`: the velocity from Doppler rows, each with its own carrier, at a known position.
- `solveWithFallback` takes the inputs of the broadcast solve as its last argument, `broadcastRequest`.
- `solution` of a `DgnssSolution`: the corrected position with dilution of precision, covariance, rejected satellites and UT1 mark.
- `ut1Degraded` of a `StaticSolution`.
- `residualDiagnostics`: the weighted sum of squares, the normalized residuals and the chi-square test of the residuals of a fit.
- `gnssVisible`, `gnssVisibilitySeries`, `gnssPasses`, `gnssDopAtEpoch`, `gnssDopSeries`, `gnssDopSeriesWindow`, `pppFdeFloatEpoch`, `solvePppFloatEpochWithRaim`, `solveKinematicPpp` and `correctKinematicState` take every ephemeris source. They took an `Sp3`.
- `satellites` in the options of `gnssVisible`, `gnssVisibilitySeries` and `gnssPasses`: the satellites to look at. An `EphemerisFunctionSource` does not list its satellites, so these three and the DOP functions need them there.
- `observableStatesAtJ2000S`, `observableStatesAtSharedJ2000S`, `sampleEphemeris`, `predictRanges`, `predictRangesWithMedia` and `emissionMediaBatch` as functions over any ephemeris source. The methods of `Sp3`, `BroadcastEphemeris` and `PreciseEphemerisInterpolant` stay.
- `transmitTimeSatelliteState` and `pseudorangeTransmitState`: the state of a satellite when it sent the signal, from the geometry or from a measured pseudorange.
- `observableMediaCorrections`: the ionosphere and troposphere delay for a direction, without a satellite.
- `geometryCofactor`, `geometryCofactorFromDesignRows`, `positionCovarianceFromGeometry` and `errorEllipseFromGeometry`: the accuracy that a geometry gives, without a solve. With them `lineOfSightFromAzElDeg`, `ecefToEnuRotation` and `rotateCovarianceEcefToEnuM2`.
- `sagnacRotateEcefM` and `sagnacRangeFirstOrderM`: the rotation of the Earth during the flight of a signal, for a position and for a range.
- `codeMinusCarrier`, and `dopplerShiftAt` for `TimeScales` of the caller.
- `withSsrBiases` of a `PppCorrectionLookup`: the code and phase biases of an SSR store for the observations of a precise point position, with a report for each and the arcs of the phase biases in a `PppPhaseContinuity`. `withObservationBiases` takes biases of the caller, and `ssrCodeBiasM`, `phaseBiasM`, `ssrCodeBiasEnabled` and `phaseBiasEnabled` give what a lookup has.
- `ssrBiasExclusions` of a `PppFloatSolution` and a `PppFixedSolution`: the observations that were left out because a bias is missing.
- `prepareRtkCycleSlips`, `prepareDualFrequencyRtkCycleSlips` and `smoothRtkCode`: the handling of cycle slips and the code smoothing of an RTK arc on their own. They give epochs that `solveRtkArc` and the other arc solves take.
- `applyRtkElevationMask`, `rtkReferenceSatellites` and `rtkDoubleDifferences`: the satellites above a mask, the reference satellite of each system, and the double differences of one epoch.
- `startRtkFilter` and `updateRtkEpoch`: the sequential RTK filter one epoch at a time. The state is a plain object, also the `finalState` of an arc solution.
- `receiverAntennaCorrections` of `solveRtkFloat`, `solveRtkFixed` and `solveMovingBaseline`.
- An `RtkFloatSolution` has its residuals, the covariances of baseline and ambiguities, `ambiguityIds` and `status`. An `RtkFixedSolution` has the integers in cycles and metres, the residuals and their root mean squares, `search`, `residualValidation` and `floatSolution()`, and a `MovingBaselineSolution` has all of it in `solution()`.
- The `search` of an RTK solution has the order, the float values, the covariance and the offsets of the ambiguities, and what the search for a part of them gave. The float solution of an arc has `baselineCovarianceM2`.
- `updateTight`, `updateTightRecorded` and `updateTightTimeSync` of a `GnssInsFilter`: tight updates over any ephemeris source. `updateTightSp3` and `updateTightBroadcast` with their variants stay for one kind each.
- `linearizeErrorState`, `errorStateTransitionMatrix`, `errorStateProcessNoise` and `predictErrorStateCovariance`: the error-state model of the inertial filter as matrices.
- `correctFusionStateEkf` and `correctFusionStateUkf`: one correction of a state with the innovation, design matrix and covariance of the caller. `applyErrorState` and `josephCovarianceUpdate` are their parts.
- `fusionCovarianceIsPositiveSemidefinite` and `reprojectFusionCovariance`: the check of a covariance of any size, and its repair where rounding made it invalid.
- A `RinexNavFile` gives its content: `header`, `entries` with the kind and the lines of every block, `records`, `glonassRecords`, `sbasRecords`, `ionosphereFrames` and `navicNequickFrames`. A block that was not decoded says why.
- A `RinexNavFile` can be built and edited: `new RinexNavFile({ version })`, `setHeader`, `retainEntries`, and `pushRecord`, `pushGlonassRecord`, `pushSbasRecord`, `pushSystemTimeOffset`, `pushEarthOrientation`, `pushIonosphereFrame` and `pushNavicNequickFrame`. An entry that the version of the file cannot hold is refused when it is added, and the message names the field. `without([...])` of a `BroadcastRecordJs`, a `GlonassRecordJs` and an `SbasRecordJs` gives a copy without the fields that are named so.
- `header`, `glonassFrequencyChannels`, `selectRecordAt`, `selectByIssueAt` and `stateByIodeAt` of a `BroadcastEphemeris`, and `retain`, which keeps the records that a function accepts.
- `evaluateBroadcastOrbit` and `evaluateBroadcastClock` for broadcast parameters that are not part of a record, with `broadcastConstants`, `broadcastClockBiasS`, `relativisticClockCorrectionS`, `broadcastEccentricAnomaly` and `isBeidouGeo`. `orbit` of a `BroadcastEvaluation` has the values on the way to the position.
- `clockSAtInstant` of a `RinexClock`: the clock at an instant in the time scale of the file,
  which `clockSAtGpsSeconds` reaches for GPS and QZSS time only.
- `satelliteCoverage`, `clockRecord` and `clockRecordsAt` of an `Sp3`: where each satellite has positions and clocks, and the records with a clock but without a position.
- `comparePositionSeries`: any ephemeris source less a series of reference states. `checkSampleContinuity`: the check of `checkContinuity` for samples that are not in a product.
- `influencingViolations` in the continuity verdict of a merge: every finding that a window rests on, with its sources.
- `sp3PreciseEphemerisPositioningAccuracySamples`: the variances with which a solve weights a product. `sp3EcefStateToEci`: the inertial state of an Earth-fixed state sample.
- `receiverClockPhaseDeviations`: the receiver clock offsets of an observation file as phases for the Allan deviations.
- `header`, `clockReference`, `sourceLines` and `skippedLines` of a `BiasSet`: what the file states about itself, the observables its satellite clocks refer to, and its lines, those that were not read with the reason. `slopeReference` of a `BiasRecord` is the time that a value with a slope refers to.
- `receiverCodeOsbSeconds` and `receiverCodeDsbSeconds` of a `BiasSet`: the code biases of a receiver, for a whole system or for one satellite.
- `setSinexHeader` and `setDcbMeta` of a `BiasSet`: what `toBiasSinex` and `toCodeDcb` need of a set that was read from the other format.
- `ionosphereFreeCoefficients`: the factors of an ionosphere-free combination.
- `parseCrinexStream` and `encodeCrinexStream`: a Compact RINEX file as records, with the values of every satellite.
- `editHeader` of a `RinexObs` changes the station records of its header and says what they were.
- `detectClockJumps`, `multipathCombinationM` and `multipathArcRmsM`: clock jumps with a stated threshold, and the multipath of series that are not in a file.
- `RtcmStreamDecoder` decodes an RTCM 3 stream from the chunks in which it arrives.
- `queryCodeBias`, `queryPhaseBias`, `codeBiasM` and `phaseBiasM` of an `SsrCorrectionStore`: the biases of a signal with their status and the reason for it. `queryPhaseBias` of a `PppPhaseContinuity` compares a phase bias with the arc in use. `ssrSignalKey` and `rinexSignalCode` name the signals.
- `vtec`, `ingestVtec` and `evaluateVtec` of an `SsrCorrectionStore`: its ionosphere model, with a check of its age. `new SsrCorrectionStore(tag, { maxStalenessS, maxVtecStalenessS })` states the longest ages.
- `sbasUdreVarianceM2`, `sbasGiveVarianceM2`, `sbasSigmaFltM`, `sbasSigmaTropoM` and `sbasSigmaAirMultipathM`: the parts of the SBAS error model. `singleFrequencyGroupDelayS` of an `SbasCorrectedEphemeris`: the group delay of the broadcast record behind a state.
- `selectIonexAtInstant` and `selectIonexOverInstantRange`. `selectIonex` and `selectIonexOverRange` take a fraction of a second, which they refused.
- `simulateScenarioWithSource` and `simulateScenarioWithIonex`: a scenario over any ephemeris source and over an `Ionex` product that the caller holds, each with the identity that the scenario declares for it. `scenarioSourceTranscriptFingerprint` and `ionexContentFingerprint` give these identities.
- Limits for the size of a result: `maxEpochs` in the new last argument of the scenario functions, `maxSamples` of `replica`, `gnssVisibilitySeries`, `gnssPasses` and `gnssDopSeriesWindow`, `maxRows` as the last argument of `sampleEphemeris`, `sampleSp3Ephemeris` and `sampleBroadcastEphemeris`, and `maxEpochs` as that of `compareWindowToSp3`. A longer series throws before it is computed.
- `propagateMinutes`, `propagateJd` and their `WithDecayLatch` forms of a `Tle` and an `Sgp4Satellite`: SGP4 at minutes since the epoch and at split Julian dates. `propagateOutcomes`, `propagateMinutes` and `propagateMinutesOutcomes` of a `Constellation` do so for a fleet. An `Sgp4Satellite` has every other method of a `Tle` too, such as `lookAngles`, `groundTrack` and `visibilitySeries`.
- `Sgp4Satellite.fromElements` and `Sgp4Satellite.from3Line`, `clone` and `lines` of an `Sgp4Satellite`, and `satellite` of a `Tle`.
- Every function that takes satellites for SGP4 takes a `Tle`, an `Sgp4Satellite`, as from an OMM, or both in one array: `new Constellation(satellites, ids?)`, `propagateBatch`, `lookAngleBatchAtInstants`, `visibleFromSatellites`, `coverageLookAngles`, the closest-approach functions and the source fits of reduced orbits.
- `encodeTle`, `tleLineChecksum`, `encodeTleCatalogNumber` and `decodeTleCatalogNumber`: the lines of elements, and the five characters of a catalog number, with the Alpha-5 form.
- `encodeOmmJsonArray` and `encodeOmmCsvArray`: several messages as one text. The forms with `DiscardingComments` drop comments, which the others refuse.
- `eq2mee` and `mee2eq`: equinoctial and modified equinoctial elements into each other. `absoluteFromRelative`: the state of a deputy from its relative state, the inverse of `relativeState`.
- `findTcaConjunctionsWithPropagatedCovariance`, `tcaCollisionProbabilityWithPropagatedCovariance` and `screenTcaConjunctionsWithPropagatedCovariance`: collision probabilities with covariances that are propagated to the closest approach. `screenStateVectorCatalog` and `screenCatalogPairs`: pairs of state vectors at one epoch that come close.
- `fitReducedOrbitSource`, `fitPiecewiseReducedOrbitSource`, `sampleReducedOrbitSource`, and `driftSource` of a `ReducedOrbit` and a `PiecewiseOrbit`: reduced orbits over an `Sp3`, a `Tle` or an `Sgp4Satellite`. `maxSteps` limits the samples.
- `fitReducedOrbitWithValidity`, `fitPiecewiseReducedOrbitWithValidity`, `fitReducedOrbitSourceWithValidity`, `fitPiecewiseReducedOrbitSourceWithValidity`, and `positionWithValidity`, `positionVelocityWithValidity`, `driftWithValidity` and `driftSourceWithValidity` of both orbits: the policy for epochs outside the UT1 table. `timeScale` of both orbits, and `segments` of a `PiecewiseOrbit`.
- `ClockInstant` converts to and from calendar time, day of the year, GNSS week and seconds of the week, Julian date, seconds since J2000 and unix time: `fromCalendar`, `fromDayOfYear`, `fromGnssWeekTow`, `fromJ2000Seconds`, `fromWholeJ2000Seconds`, `fromUnixSeconds`, `fromUnixMicroseconds` and `fromUnixNanoseconds` with the `to` form of each, and `toJulianDate`. The unix forms count in the time scale of the instant; those with `Utc` in the name, such as `toUtcUnixSeconds`, count in UTC from an instant in any scale.
- `tcgJd`, `tcgFraction`, `tcgJdSplit`, `tcbJd`, `tcbFraction` and `tcbJdSplit` of `TimeScales` and `Instant`, and `ttToTcgJd`, `tcgToTtJd`, `tdbToTcbJd` and `tcbToTdbJd`: the coordinate times TCG and TCB.
- `TimeScales.fromCalendarWithTables` takes a calendar time in any time scale, and `TimeScales.fromUtcUnixNanoseconds` whole nanoseconds in UTC. `ttInstant`, `tdbInstant`, `tcgInstant` and `tcbInstant` give the instant in one scale, and `timeScales` of an `Instant` its time scales.
- `withUt1Validity` of `TimeScales`: time scales outside the UT1 table that the functions accept. `checkUt1Coverage` of `TimeTables`, and `check` and `coversJdTt` of a `Ut1Coverage`, check a time against the table before a computation.
- `labelStatesTime`: whether an epoch label and a count of seconds since J2000 are the same instant.
- `polarMotion` as the last argument of `gcrsToItrs`, `itrsToGcrs`, their `WithTables` and `WithValidity` forms, `sunMoonEcef`, and the conversions of `TimeScales` to and from the ITRS. It is one pole, or a list with one for each epoch, and zero where it is left out.
- `gcrsToTeme` and `gcrsToTemeWithTables`, also a method of `TimeScales`: the inverse of `temeToGcrs`.
- `gcrsToTrueOfDateMatrix`, `meanOfDateToItrsMatrix` and `gcrsToTopocentric` of `TimeScales`, and `itrsToTopocentric`.
- `apparentGeocentric`, `topocentricApparent`, `geocentricEcliptic` and `moonPhaseDeg`: the apparent place of a body from the centre of the Earth and from a station, its ecliptic longitude and latitude, and the phase angle of the Moon. All but `geocentricEcliptic` have a form with `Spk` in the name for a kernel.
- `sunElevationDeg`, `findSunElevationCrossings` and `findSunElevationCrossingsWithValidity`: the elevation of the Sun, and the times at which it passes an elevation, by default those of sunrise and sunset.
- `sunMoonEciAt` and `sunMoonEcefAt` for one epoch, `sunMoonEcefWithValidity`, and `observeBarycentricStateWithValidity`.
- `statusWithModel`: the eclipse status with a chosen figure of the Earth and without the Moon.
- `spkSegmentState`: the state of one segment of a kernel by itself.
- `EventFinder` searches a function of the caller in a window of time: `findCrossings`, `findExtrema` and `findStateChanges`. `bisectCrossing`, `bisectCrossingByIterations` and `signChangeBracketed` refine one crossing between two times.
- `ForceModel.fromOptions`: the force of the `forceModel` options of a propagation as a handle. `stateDerivative` gives the rates of a state under a force, and `differenceQuotientPartials` the derivatives of the acceleration of a force or of a function of the caller.
- `solidEarthTideCorrections`, `solidEarthTideCorrectionsForBodies` and `poleTideCorrection`: the changes of the gravity coefficients by the tides. The options of both tides take their constants, such as `muEarthKm3S2`, and those of the solid tide `frequencyDependent`.
- `stateAt` of a `DenseOutput`: the state at a time between the steps. `stats` of a `PropagationResult`: the accepted and rejected steps and the evaluations of the forces.
- `crossings` of a `Geofence`: where a sequence of positions without uncertainty enters and leaves.
- `broadcastIonosphereDelay`: the delay by the Klobuchar or the Galileo model, with one call for both and the time as a `ClockInstant`. `galileoEffectiveIonisationLevel`: the ionisation level of the Galileo model.
- `glonassSlotForNumber` and `galileoPrnForGsat`: the slot of a GLONASS satellite and the PRN of a Galileo satellite from their numbers.
- `productCatalog`, `analysisCenters`, `productTypes`, `productConvention`, `noOpenMirrors`, `requireOpenMirror` and `defaultSample`: the centers with their products, archives and issues. `productDateFromGpsWeek` and `productGpsWeek` convert a date.
- `ultraIssueCandidates`, `latestUltraIssue`, `latestUltraSp3` and `ultraSp3Locations`: the issues of ultra-rapid orbits and their addresses. `gimDateCandidates` and `predictedDayOffset`: the dates to try for an ionosphere map.
- `resolveFirstPublished`: the first of a list of products, of any center and family, that an archive listing has.
- `stationObservationFile`, `spaceWeatherFilename`, `spaceWeatherArchiveUrl`, `spaceWeatherCacheRelpath` and `spaceWeatherSource`: names and addresses of station observations and space weather.
- `terrainTileIndex`, `skadiTileId`, `parseSkadiTileId`, `skadiBand`, `skadiArchiveUrl`, `skadiSource`, `dtedTileFilename`, `dtedBlockDir` and `dtedCacheRelpath`: names and addresses of terrain tiles. `hgtToDted` converts an SRTM tile to DTED.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.16.0 releases.
- Every solve of single-frequency rows gives another position than before where `corrections` is left out: it corrects the ionosphere and the troposphere, as the solves of observation files do. It corrected neither. This holds for `Sp3.solveSpp`, `solveBroadcast`, `solveSppBatch`, `solveWithExactEpoch`, `solveWithFallback`, `solveSppSbas`, `solveSppWithSsrExactEpoch`, `solveStatic`, `fde`, `sppRobustFdeDriver`, `solveRtklib`, `solveSppWithPlacementPseudoranges` and `solveSppWithDopplerVelocity`, and not for `dgnssSolve`. Over an `Sp3`, which has no ionosphere coefficients, such a request without `klobuchar` throws. Mean difference of single-frequency positions at three stations: 19.8 m, 20.2 m and 14.1 m. State `corrections: { ionosphere: false, troposphere: false }` for the old result. A request with `pseudorangeCode: "ionosphereFree"` has to state `ionosphere: false`: its codes hold no ionosphere delay, and the solve refuses to subtract one.
- Without `klobuchar`, or with eight zeros in it, a solve takes the GPS coefficients of the broadcast product it goes over. It took RTKLIB's coefficients of 2004-01-01, by about 6 m in position by day. Without coefficients in either place, as over an `Sp3` product, a solve with the ionosphere corrected throws, unless every observed system has its own. This holds for `solveRtklib` and for rows assembled from files too. State `klobuchar: klobucharGps20040101()` for the old result.
- Without `galileoNequick`, Galileo satellites are corrected with NeQuick-G where the broadcast product has Galileo coefficients, in solves of rows and of files: `galileoIonosphere` is `"broadcast"` by default. They took the GPS coefficients. Positions of a station with GPS and Galileo move by 0.5 m on average at night. The solve takes longer, about 4 ms more for an epoch with 7 Galileo satellites. State `galileoNequick: "gpsKlobuchar"` in a request or `galileoIonosphere: "gpsKlobuchar"` for files for the old result.
- BeiDou satellites take the BeiDou coefficients of the broadcast product also where `beidouKlobuchar` has eight zeros, and those of GPS if the product has none. A solve took RTKLIB's coefficients of 2004-01-01 for the zeros. State `beidouKlobuchar: klobucharGps20040101()` for these. Every solve except `solveRtklib` puts the BeiDou coefficients into the model of the BeiDou interface document, with its own geometry and the delay on B1I. It put them into the GPS form of the model. Positions from BeiDou alone move by 0.6 m to 2 m on average by day. No option gives the old form.
- QZSS and NavIC satellites take the QZSS and NavIC coefficients of the broadcast product inside the area these are for. They took those of GPS, which still correct them elsewhere. A solve of these satellites needs no GPS coefficients inside the area. The set of a QZSS `LNAV` frame of RINEX 4.02 states no area and is not used.
- The precise solve of `solveWithFallback` takes the ionosphere coefficients of the broadcast product of the call where the request states none, as its broadcast solve does.
- `signalPolicy` of `RinexSppOptions` replaces the codes of the systems it names and keeps the default codes of the others. It left the systems out that it did not name. Malformed and repeated codes, a system without a code and one that is there twice throw. Use `satellites` to leave a system out.
- `withSystem` of a `SignalPolicy` throws a `RangeError` for an empty list, a repeated code and what is no pseudorange code of the system. An empty list left the system out, and other codes matched nothing. To leave systems out, name the others over `new SignalPolicy()`.
- `seasonGeometry` refuses `limit`, `scanStepS`, `timeToleranceS` and `shadowPasses`, and `predictionContinuity` refuses `sisreWeights`, unless they have their default. Neither reads them. `gnssTurnSeasons` refuses `limit`, `earth` and `shadowPasses` in the same way.
- A weight is needed for every used satellite where `raim`, `raimForSolution` and `fde` take weights by satellite. One without had the weight 1. `"bySatellite"` without weights and an empty list or map throw a `TypeError`; in `fde` an empty list meant unit weights. State `weightsMode: "unit"` for equal weights.
- A GLONASS slot that is twice in `glonassChannels` throws. The last entry applied.
- A limit that is stated both in the request and in `validation` is accepted if both are the same value. It threw.
- `baseSatellitePositionsM` and `roverSatellitePositionsM` of an RTK epoch that are stated as an empty map throw. They were read as left out. The epochs of returned arcs leave them out where `satellitePositionsM` holds for both receivers; they had empty maps.
- An ambiguity that an epoch, a state or `ambiguityIds` of an RTK solve names twice throws, and the message names it. One of the two was taken for both.
- `solveRtkArc`, `solveStaticRtkArc`, `solveWideLaneFixedRtkArc` and the solves of RINEX arcs throw for a satellite that the base or the rover of one epoch names twice, and the message names it. They took the last of the two observations.
- The PPP solves throw for an epoch that names an ambiguity twice, or a satellite twice without two signals, and `solveVelocityLeastSquares` for a satellite named twice. The satellite was weighted twice. Two signals of a satellite have an `ambiguityId` each and different `signals` or carrier frequencies.
- `gnssDopAtEpoch`, `gnssDopSeries` and `gnssDopSeriesWindow` throw a `RangeError` for a satellite that `satellites` names twice. It counted twice in the number of satellites and in the DOP. Name each satellite once.
- `raimFdeDesign` and `reliabilityDesign` throw for two rows with one `id`, and `reliabilityAraim` and `sbasProtectionLevels` for a satellite that the geometry names twice. The protection level of such a geometry came out too small. Give every row an `id` of its own.
- `gnssDopSeries` throws a `RangeError` for options that the DOP cannot take, such as an elevation mask out of range. It left out every epoch.
- A coarse search (`coarseSearchSeeds`) with QZSS or NavIC alone goes on after a start that leads outside the area of the ionosphere coefficients. That start ended the search.
- `restoreState` of a `GnssInsFilter` leaves the filter as it was if it throws. A part of the state could be replaced.
- `toBiasSinex` of a CODE product with receivers names the DOMES number as the reason why it throws. The reason was `cannot fit format`.
- The weights of the PPP solves are `codeSigmaM` and `phaseSigmaM`, standard deviations in metres, or `codeWeight` and `phaseWeight`, their inverses. Stating both for the code or the phase throws. They were `code` and `phase`, which held the inverses. Write `codeWeight` and `phaseWeight` for these; the defaults, 1 and 100, stay.
- `propagateWithDecayLatch` returns a `DecayLatchPropagation` with one result per epoch: `NaN` and an entry in `errors` for an epoch at or after the decay, and the states of the others. It threw at the first failure and gave none. Look at `errors` where the exception was caught.
- `screenTcaCatalog` lists a satellite whose TLE lines cannot be read in `errors`, with its index and the reason, and screens the others. It threw for the whole catalog.
- `visibleFromSatellites`, `visible` of a `Constellation`, and `tryVisibleMask`, `tryAccessCounts` and `maxElevationDeg` of a `CoverageGrid`, with their variants, throw the error of a satellite without a state. They left it out as if it were below the elevation. Use the new `visibleFromSatellitesOutcomes`, `visibleOutcomes` and `stationCoverage` to keep the others.
- A `GnssInsFilter` needs `imuSpec`. Without it the filter took the noise of a MEMS sensor. State `"mems"` for that.
- The step and the tolerance of the season, Moon phase, eclipse, transit and planetary event searches can be left out: a step of 1 day, or 1800 s for transits, and a tolerance of 1 s. So can `imuCapacity` and `checkpointCapacity`, 256 and 64, and both tolerances of `outlierReject`, 0.5 m and 5 ns; one without the other throws. All were required.
- The threshold of the integer ratio test is 0, which turns the test off, or at least 1. Values between them throw: the ratio is never under 1, so they accepted every result. State 0 for that. The RTK solves refused 0.
- `repairRinexObs` reads `sortRecords`: with `false` the epochs keep the order of the file, and an epoch that is there twice becomes one, where it is first. It sorted them in both cases. Files with event or cycle slip records are put in order and joined too, between two such records.
- `repairRinexNav` refuses the options that are for observation files: `fileStamp`, `setInterval`, `setTimeOfLastObs`, `setObsCounts` and `dropEmptyRecords`. It ignored them.
- The message frame time of a GLONASS record is written in the unit of the version: seconds of the UTC day in RINEX 2 and of the UTC week in 3 and 4. It was written as it was, so the 300600 s of a Wednesday went into a RINEX 2 file, which has 41400 s there. The same holds for SBAS records between RINEX 2.10, with seconds of the GPS day, and later versions, and a `BroadcastEphemeris` reads the time of a 2.10 file so.
- `solveSpp` of an `Sp3`, `solveSppBatch` and every other solve of one epoch take the fraction of the second from `epoch` where the label is the instant of `tRxJ2000S` in its own scale, as `solveBroadcast` did. They solved at `tRxJ2000S`, which holds the time to 0.1 microseconds, so that positions change by less than a millimetre. Leave `epoch` out to solve at `tRxJ2000S`.
- `hasBroadcastContext` of a `RinexSppSource` is `true` for a navigation product as its ephemeris. It was `false`.
- `dgnssApply` and the differential solve match corrections by satellite: a rover row `G5` takes the correction of `G05`. It was dropped.
- `galileoNequickDelay` converts its civil time from the stated `TimeScale` to Galileo System Time. The numbers went into the model as they were, in every scale. Pass `TimeScale.Gst` with the same numbers for the delay as before; for a time in UTC the delay changes by at most about 0.06 %.
- `ssrBiasExclusions` of a kinematic PPP solution are `PppSsrBiasExclusion` objects: `transmitTimeFailure` has a `kind` with its values, and `application` the whole report of the observation. They were the texts `transmitTimeFailureMessage` and `applicationMessage`, and the interface `PppKinematicSsrBiasExclusion` is gone. Read `transmitTimeFailure?.kind` and `application?.codeStatus` or `phaseStatus`.
- The physical signal of an SSR bias record is a text such as `"GPS 1C"`. It was a debug text of the engine.
- `correctKinematicState` leaves the state as it was if it throws. The state could be partly corrected.
- `buildRinexRtkArc`, `buildDualFrequencyRinexRtkArc`, `solveStaticRinexRtkBaseline` and `solveWideLaneFixedRinexRtkBaseline` take every ephemeris source. They took an `Sp3`.
- A tight update of a `GnssInsFilter` that throws leaves the filter and the history as they were. They could be partly updated.
- A call copies the options and the lookups that it gets as handles: `PppRaimConfig`, `PppCycleSlipConfig`, `PppTecConfig`, `PppCorrectionLookup`, `PppRangeCorrections`, `PppReceiverAntennaOptions`, `PppSatelliteClockCorrections`, `PppKinematicConfig` and its parts, `ExactEpoch`, `CartesianState`, `ObservationFilter`, `SignalPolicy`, `AirborneModel`, `DegradationParams`, and the parts of an `Opm`, and `Ionex`. The caller can use them again and frees them. A call used them up, so a second one with the same handle threw.
- A navigation file is not written if its version has no place for a value that a record states, and the error names the field. `encodeRinexNav`, `toRinexString` and `pushModernEphemeris` left such a value out or wrote it into another field: the status flags, the L1-L2 delay, the accuracy index and the health flags of GLONASS before version 3.05, a group delay of another system, a fit interval that the message does not have. State the version that holds it, or write `record.without(["status_flags"])`.
- `systemTimeOffsets` and `earthOrientations` of a `RinexNavFile` have the `system` of the frame, and `satellite` is `null` where the frame names only a system. It was a satellite with the number 0, such as `"J00"`.
- `ModernBroadcastRecord.toRinex` throws for a `toc` or a `toe` that contradicts the epoch of the clock. It wrote one of the two.
- `nmeaWriteGga` refuses a value that is not finite, a time or a coordinate out of range, more than 9 decimals and a sentence above 1024 bytes.
- Every position solve over an `SbasCorrectedEphemeris` takes the ionosphere grid of its satellite where the request corrects the ionosphere and states neither coefficients nor a grid, and the grid is usable at the receive time. Only `solveSppSbas` did; the other solves of rows threw for missing coefficients. In `solveWithFallback` the solve on broadcast does so, and the precise solve does not. Satellites outside of the grid are left out, so that a solve can have too few. `metadata.ionosphereModels` shows `"sbasGrid"`. State the coefficients for a solve without the grid.
- `sppInputsFromRinexObs`, `solveSppFromRinexObs` and `sppInputsFromRtcmMsm` over an `SbasCorrectedEphemeris` take that grid too, before the coefficients of the navigation product. They took the coefficients. An assembled row then has the grid as `sbasIono`, a handle that the caller frees, and no coefficients. State a `galileoIonosphere` other than `"broadcast"` for the coefficients.
- `solveSppSbas` keeps the broadcast models where the request states ionosphere coefficients, as `solveSpp` over an `SbasCorrectedEphemeris` does. It took a usable grid before them. Leave `klobuchar`, `beidouKlobuchar` and `galileoNequick` out for the grid; without a usable grid the solve takes the coefficients of the navigation product.
- `sbasProtectionLevels` and `SbasErrorModel` take an Earth radius of 6378.1363 km for the slant of the ionosphere error, as the corrections of an `SbasIonoGrid` do. They took 6371 km. The slant factor at an elevation of 5 degrees is 3.04064, where it was 3.03918. No option gives the old result.
- A handle of another class, a freed one or a value that is none throws a `TypeError` that names the argument and, in an array, the index, such as `precise[1] must be a live Sp3 handle`. It was an `Error` such as `expected instance of Sp3`, without a name. All arguments are checked before the first handle or array is copied; what was copied before stayed in the memory of the module.
- TypeScript declarations: a parameter that a call can leave out is declared with a question mark. Such parameters had the type `T | null | undefined` and had to be written, as in `fitTle(samples, undefined)`, also where only optional ones follow, as in `new SsrCorrectionStore(undefined)`. The functions themselves have not changed.
- The broadcast argument of `solveWithFallback` is any ephemeris source. It was a `BroadcastEphemeris`.
- **Breaking.** `findTcaCandidates`, `findTcaConjunctions`, `screenTcaCandidates` and `screenTcaConjunctions` take one argument for each satellite: a `Tle`, an `Sgp4Satellite` or `{ line1, line2 }`. They took two lines each. Write `findTcaCandidates({ line1, line2 }, secondary, ...)` instead of `findTcaCandidates(line1, line2, ...)`.
- A source or a truth in another time scale than a `ReducedOrbit` or a `PiecewiseOrbit` throws a `RangeError`. Its labels were read in the time scale of the orbit, which shifted the drift by the difference. Fit the orbit in the time scale of the source.
- The errors of `relativeState` and `cwPropagate` name the state and the value that they refuse, such as `chief: zero position vector`. They held a debug text such as `ZeroPosition`.
- A call copies the handles that it gets in an array, and the caller frees them: the `Sp3` products of `mergeSp3`, `selectSp3` and `solveWithFallback`, the `Ionex` products of `selectIonex`, the records of `encodeRinexNav`, the stations of `coverageLookAngles`, the samples of the orbit fits and of the Earth orientation providers, the epochs of `propagateVariational`, the models of a `CompositeForceModel`, the parts of an `Oem` and an `Opm`, the parts of the receiver antenna options, and the instants and samples of the orbit scoring. A call used them up, so a second one with the same handle threw. Code that did not free them has to do so now.
- `observe`, `observeSpkBody`, `observeBarycentricState`, `sunMoonGcrsAt` and their forms with `WithValidity` take the epoch as unix microseconds, an `Instant` or `TimeScales`. The first three took only microseconds, and `sunMoonGcrsAt` only an `Instant`. The argument is named `epoch` in errors; it was `epochUnixUs`.
- An error of `nmeaWriteGga` for a coordinate names `latDeg` or `lonDeg` in the `field` of its `detail`. It named neither.

## [4.15.0] - 2026-12-28

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.15.0 releases.
- Process noise of `propagateCovariance`, `transportCovariance` and the covariance propagation with a context needs `qRadialKm2S3`, `qTransverseKm2S3` and `qNormalKm2S3` together. A missing component was read as 0, and `{}` as no noise at all. State 0 for a component without noise, and leave `processNoise` out for none.
- `codeOsbSeconds`, `phaseOsbCycles`, `codeDsbSeconds` and `codeBiasModelM` of a `BiasSet` count the epoch in the time scale of the product when `timeScale` is left out. They took GPS time, so a product in another scale gave `unsupportedScale`. A product that declares no usable scale needs a stated `timeScale`, and the call without it throws a `TypeError`. State `"gpst"` for the old behavior.
- `galileoNequickDelay` takes the `TimeScale` of its civil time as a required argument, after `second` and before `frequencyHz`. The documentation called the time both UTC and Galileo System Time. The model takes the date and the second of the day in the stated scale and does not convert them, so the delay for the same numbers is the same as before. Pass `TimeScale.Gst` or `TimeScale.Utc`, whichever the time is in.
- `BiasRecord.target` is `"G01"` for a satellite and `"GPS"` for a system, with the station behind a colon if the record states one: `"G01:ALGO"`, `"GPS:ALGO"`. It was a debug text such as `Satellite(GnssSatelliteId { .. })`.
- The height of a station is required: `altitudeM` of `GroundStation`, `altitudeKm` of the stations of the observation and almanac functions, and `altitudeKm` of `itrsToTopocentricSkyfield`. It was 0 when left out. Pass 0 for a station on the ellipsoid.
- Other values that were read as 0, as an empty text or as `false` when left out are required, and the call without them throws a `TypeError`: `satelliteClockDriftMS` of a range rate in a tight fusion update, `tow` of `lnavEncode` and with it the options object, `hardBodyRadiusKm` of `tcaCollisionProbability`, `sigmaUireM`, `sigmaAirM` and `sigmaTropoM` beside `sigmaFltM` in a row of `SbasErrorModel`, both `alpha` and `beta` of stated Klobuchar coefficients, `t0J2000S` of a point of an SBAS ionosphere grid, and the fields of constellation records and NAVCEN statuses that the type declarations list as required.
- An empty list of observations is passed to the position solve and to `fde`, which answer with a `PositioningError` for too few satellites. It was a `TypeError`, and in `solveSppBatch` one empty epoch refused all of them. Such an epoch now fails alone, with its error in `error(i)`.
- Every pass search throws a `RangeError` for an end before the start. `findExactPasses`, `findExactPassesBatch`, `exactPasses` and `exactPassOutcomes`, with their variants under a UT1 policy, and all searches of an `Sgp4Satellite` answered with an empty list. Equal ends are a window of one instant without a pass in every search; `findPasses` of a `Tle` and `passes` and `passOutcomes` of a `Constellation` refused them.
- `mergeSp3` throws for `outlierReject` with `combine` `"mean"`, the default, or `"median"`. It had no effect there. Leave it out, or choose `"precedence"`; mean and median leave out outliers by `positionToleranceM` and `clockToleranceS`.
- A pass search throws for elements that SGP4 refuses, and for a satellite without any SGP4 state in the window, as after a decay. It returned an empty list. The `cause` in the `detail` of the error names the refused element as `field`, such as `element.eccentricity`, or has the field `elements`, the SGP4 error in `reason` and its code in the new `sgp4Code`. `findExactPassesBatch`, `passOutcomes` and `exactPassOutcomes` give this error in the entry of the satellite and keep the passes of the others.
- `screenTcaCandidates` and `screenTcaConjunctions` name the secondary that fails: the message begins with `secondary 3: `, and the `detail` of the error has the `secondaryIndex` and the `cause`, with the `code` of an SGP4 error. The message named no satellite. They and `findTcaCandidates` and `findTcaConjunctions` throw a `TcaError` with a `detail`; it was an `Error` without one. For a satellite that SGP4 refuses, `screenTcaCatalog` keeps the hits of the others. It screens all pairs of its catalog, and a TLE that cannot be read ends its call too.
- A solve refuses an `epoch` that is another instant than `tRxJ2000S` with a `RangeError`. `solveBroadcast` solved without it, and the other solves and `fde` did not read it. The label can be in the time scale of the ephemeris, GPS time, UTC, BeiDou time or TAI, so the rows of `sppInputsFromRinexObs` are accepted as before. State the matching label, or leave `epoch` out. `sppInputsFromRtcmMsm` refuses such a pair from its callback, and a precise ephemeris sample, state sample or accuracy sample whose `epoch` is another second than its `instant` is refused too, where `instant` applied alone.
- The PPP functions refuse a `civil` time that is another instant than `tRxJ2000S` in the same way, and `pppCorrections` the date and time of its epochs. The orbits took one of the two times; the tides, the antenna calibrations and the start solution took the other. State the matching time.
- `passes` and `exactPasses` of a `Constellation` throw if the search of one satellite fails. The `cause` in the `detail` of the error has the `satelliteIndex` and the `cause` of that satellite, with the `sgp4Code` if there is one. They left the satellite out without a word. To keep the passes of the others, use `passOutcomes` and `exactPassOutcomes`.
- Rise and set, transits, Moon phases, seasons, eclipses, eclipse seasons, visibility and DOP series, ephemeris samples and `compareWindowToSp3` throw for an end before the start. Those that did not returned an empty result. Equal ends are one instant everywhere; `eclipseSeasons` refused them and now returns the season under way, and the eclipse searches, which could return an eclipse with its maximum at that instant, find none. `constellationSeasonsSerial` gave the error in the entry of each satellite, and an empty list without satellites. It now throws a `SeasonError` for the whole call.
- A position solve over a broadcast product that corrects the ionosphere without `beidouKlobuchar` takes the BeiDou coefficients of the product for BeiDou satellites. It took those of GPS in `klobuchar`, and still does if the product has none. State `beidouKlobuchar` with the values of `klobuchar` for the old result.
- A Klobuchar set of eight zeros in a navigation file, in the header or a RINEX 4 frame, counts as not transmitted, for GPS, BeiDou, QZSS and NavIC. The latest earlier frame with coefficients gives the set, then the header, and otherwise there is none. `ionoCorrections`, `ionoCorrectionsAt`, `parseRinexIonoCorrections` and the `iono` of `repairRinexNav` returned the zeros, and `sppInputsFromRinexObs` and `sppInputsFromRtcmMsm` passed them on, with which a solve takes coefficients of 2004. BeiDou now takes the GPS coefficients there. State `beidouKlobuchar` with eight zeros for the old result. The zeros of a Galileo set stay as they are.
- A list or map that is stated and empty throws a `TypeError` where leaving it out means all or the default, so that a selection that comes out empty does not look like a search without a result. Leave it out, or state `null` or `undefined`.
  - `systems` of the visibility, pass and DOP functions, and `satellites` of the DOP functions: the result was empty or counted no satellite.
  - `satellites` and `signalPolicy` of `RinexSppOptions`: no epoch was assembled or solved.
  - An `ObservationFilter` and a `SignalPolicy` without a system: `observationValues`, `carrierPhaseRows` and `pseudoranges` returned no row. The list of codes of one system may still be empty.
  - `satellites` of `sp3OrbitEvents`, `sp3ClockEvents` and `broadcastEvents`, as an array or in `{ kind: "satellites" }`: the report was empty.
  - `systems` of the options of `RtklibRelpos`: no satellite was used.

## [4.14.0] - 2026-12-27

### Added

- `orbitResidualTolerance` of `sp3OrbitEvents`: the hold-out tolerance that follows the orbit of the satellite, as in the continuity checks.
- `UntestedReason.ToleranceAboveMaximum` and `UntestedReason.NoOrbitLimits`: spans in which `sp3OrbitEvents` could not judge the hold-out residual.
- `totalTimeoutMs` of the product download defaults: the time after which the download of one address should be given up, with all its attempts, redirects and waits, even if data still arrives.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.14.0 releases.
- `sp3OrbitEvents` judges the hold-out residual by `orbitResidualTolerance`, no longer by a flat 1 m. A stated `holdOutToleranceM` is used as a flat tolerance instead, and `null` for either still leaves the check out. For the nearly circular GNSS orbits the tolerance is lower than 1 m, so smaller discontinuities are found, and an event can begin and end a few samples farther out. A satellite without built-in orbit limits, such as one of SBAS or NavIC, is listed as untested, until limits are stated in `orbitResidualTolerance` or a flat tolerance in `holdOutToleranceM`. At a spacing of 1800 s the interpolation error is too large for the check for most satellites, and those spans are listed as untested as well.
- TypeScript declarations: every parameter that was `any` has its own type, and so have the results and properties whose shape is fixed. The compiler reports a misspelled property, a missing one or a value of the wrong type. The names, shapes and defaults that the functions accept are the same as before. Code that passed or read such a value under another type may need a change to compile.
- TypeScript declarations: `FusionConfig`, `FusionState` and the other fusion interfaces list their properties and have no index signature. `ImuSampleInput` is a union of a rate sample and an increment sample.
- TypeScript declarations: an optional property of an argument accepts `null`, as the functions do. The functions still refuse `null` for `additionalForces`, for the properties of `gapFit` except `fit`, for the numbers in the options of `sp3ClockEvents`, `clockSeriesJumps` and `broadcastEvents`, and for the data of `leastSquares` (`a`, `b`, `m`, `n`, `degree`, `t`, `y`). In a constellation record, status or report given as an argument, the properties with a default are optional.

### Fixed

- A value that is not a string in the place of a text, or in an array of texts, throws a `TypeError` that names the parameter, in every function. Such a call ended in `RuntimeError: memory access out of bounds` or in an error about ownership, or read another object as an empty list.
- `pppEstimateCodeSlantTec` and `pppEstimatePhaseSlantTec` return a plain object. They returned a `Map`, so that every declared property read as `undefined`.
- TypeScript declarations of results that did not match the values: `solveRtkArc`, `solveStaticRtkArc`, `solveWideLaneFixedRtkArc`, `fixWideLaneRtkArc`, `prepareIonosphereFreeRtkArc`, `buildRinexRtkArc` and `buildDualFrequencyRinexRtkArc` list all their properties, `gravityEcefMps2` returns a `Float64Array`, and an absent `ut1Degraded` of a corrected SSR state and absent values of `Sp3.recordAccuracy` and `Sp3.recordAccuracyCodes` are `undefined`, not `null`. `buildPppLookup` and its variants no longer list `ut1Validity` and `stationTideConstants`, which they refuse.
- `predictWithMedia` and its variants take `null` for `carrierHz`, `lightTime`, `sagnac` or `extrapolate` beside `prediction`, and for `troposphere` or `ionosphere` beside `media`. They refused it. The value in `prediction` or `media` applies, and without one `ionosphere: null` turns the ionosphere off, as it does alone.
- TypeScript declarations: the `kind` of a decoded MSM message is `"msm1"` to `"msm7"`, an absent `igsSsrVersion` or `iodCrc` of a decoded SSR message is `undefined`, and a precise ephemeris sample, a state sample or the accuracy of a sample given as an argument has `epoch` or `instant`, with `clockS` and `clockEvent` optional.
- `sp3OrbitEvents`: in products with a spacing of 900 s, the Galileo satellites E14 and E18 had maneuvers that never took place. Their orbits have an eccentricity of 0.16, and the interpolation alone leaves up to 20 m there. These spans are now listed as untested.

## [4.13.1] - 2026-12-27

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.13.1 releases.
- Scenario results identify the engine as `4.13.1:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.13.1`.
- `fitTle` accepts a fraction of any sign and size in an epoch. It refused a fraction outside `[0, 1)`.

### Fixed

- `fitTle`: the epoch in the fitted TLE could be up to 12 hours off without an error. It was wrong when the whole part of the split Julian date of the fit epoch was neither a midnight (`.5`) nor a noon (`.0`): 6 hours early with `2461208.25`, 6 hours late with `2461208.75`, close to 12 hours just beside a midnight. The fit epoch is the time of a sample or `epochJd` of the options. `TleFit.omm` and the other elements were right, so SGP4 with that TLE gave positions for the wrong time. An affected fit shows it: `stats.tle_rms_position_km` was thousands of kilometers for a low orbit. The epoch is now right for every split.
- `temeToGcrsPositionCovariance` and the conjunction functions take a time less than a rounding error before a midnight, such as `(2461209.0, 0.49999999999999994)`, as that midnight. They refused it as out of range.

## [4.13.0] - 2026-12-26

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.13.0 releases.
- Scenario results identify the engine as `4.13.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.13.0`.

### Fixed

- `TleFit.omm`: the epoch of a message made from fitted elements states a whole second if the split Julian date of the elements is the one nearest to that second. With a split from midnight it was up to 8 ps beside the second for one whole second in eight, and for half of those in the second before. The epoch is now the shortest decimal that stands for the split Julian date, or the nearest femtosecond where that takes more than 15 digits. SGP4 with a message read back from its text can change. Where the epoch has whole microseconds, the message gets the epoch split that python-sgp4 makes of it, less than a microsecond from the fitted one, and B\* as stated. With more digits it is read as a TLE, with B\* rounded to five digits.

## [4.12.0] - 2026-12-25

### Added

- `"cacheFailed"` in `ProductSourceOutcome`: the caller's own cache cannot be read, locked or written. It stops the source list in `catalogSourceAction` and ends every walk, as before. A `switch` over all outcomes does not cover it.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.12.0 releases.
- Scenario results identify the engine as `4.12.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.12.0`.
- `acquisitionFailureOutcome` gives `"cacheFailed"` for `"cache_read_failure"` and `"cache_write_failure"`, which were `"rejected"`.
- `candidateWalkStep`: a rejected attempt (wrong checksum or content, refused redirect, final refusal of an FTP server, any other HTTP status) no longer ends the walk if an earlier source answered that it does not have the candidate. The walk goes on to the next candidate and asks both sources there. The same holds without network access if the cache lacks the candidate for an earlier source and none before failed. Without a product the first failure is the result. The walk ended there before, so a second source could cost a center the older products of the first one. A rejection at the first source, or without such an answer before it, still ends the walk. The rule of `catalogSourceAction` for one exact product is unchanged.

## [4.11.0] - 2026-12-25

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.11.0 releases.
- Scenario results identify the engine as `4.11.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.11.0`.

## [4.10.0] - 2026-12-25

### Added

- `report` in every SP3 continuity verdict (`Sp3.continuityVerdict` and `Sp3MergeReport.continuityVerdict`): the whole report of the same check, as `checkContinuity` and the `continuity` getter of a merge report return it. A caller who also wants the counts, `attested` and every sample that was not judged does not run the check again. `allDefects` and `allSplices` stay. Both verdicts keep the TypeScript type `WindowContinuityVerdict`; `violations` and `splices` of its `report` are optional there, because only the verdict of a merge has them.
- `orbitResidualTolerance` in `verifyContinuity` of a merge and as the last argument of `checkContinuity` and `continuityVerdict`: `baseM`, `boundFactor`, `maximumM`, `systems`, `satellites` and `builtInLimits` of the tolerance that follows the orbit. Only one tolerance for every sample could be stated before, with `residualToleranceM`; the two cannot both have a value. A system or satellite stated twice, such as `G` and `gps`, is refused.
- The reason `"outOfRange"` in the detail of `ContinuityOptionsError`, for orbit limits outside their range and a `maximumM` below `baseM`.
- `candidateWalkStep` defines a walk over several candidates of a product at an ordered list of sources. If one source does not have a candidate and another one fails with its login, a timeout, its connection or HTTP status 408, 429 or 5xx, the walk goes on to the next candidate and does not ask the failed source again. If no candidate gives a product, the result is the first failure. The rule of `catalogSourceAction` for one exact product is unchanged.
- `acquisitionFailureKinds`, `acquisitionFailureFromStatus`, `acquisitionFailureOutcome` and `acquisitionFailureIsOwnHost` for the 22 names of the failures of a fetch, with the types `AcquisitionFailureKind`, `AcquisitionFailure` and `TransportFailureDetail`.
- The source outcome `"loginFailed"`: HTTP status 401 or 403 of a source that takes credentials, missing or unreadable credentials, or a web page from the login host in the place of the product. `catalogSourceAction` and `summarizeCatalogSources` treat it as `"rejected"`, which stood for a failed login before.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.10.0 releases.
- Scenario results identify the engine as `4.10.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.10.0`.
- The property `report` of the type `WindowContinuityVerdict` is required. TypeScript code that writes such an object itself, for example for a test, has to add it to compile.
- The type `CenterAbsenceReason` has the name of every failure of a source. TypeScript code that handles every reason without a default, such as a `switch` or a `Record` over the type, no longer covers every value and may not compile. The same holds for `ProductSourceOutcome` with `"loginFailed"`. A failure without a name of its own is `"unclassified_failure"`; `centerAbsenceIsFailure` still reads `"unclassified"`.

### Documentation

- `precedenceScope` and `baseM` describe products that alternate between a source with a coarser and one with a finer spacing: which order needs no setting, and which `baseM` serves for the other, with its price.

## [4.9.0] - 2026-12-24

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.9.0 releases.
- Scenario results identify the engine as `4.9.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.9.0`.
- The continuity checks choose the built-in orbit limits of a Galileo satellite by the orbit its samples show, not by its number alone. If the samples of E14 or E18 show one orbit without published limits, no sample passes, and those without a finding are untested with the reason `"no_orbit_limits"`.
- The largest eccentricity in the limits of the eccentric orbits of E14 and E18 goes by the date: 0.17 until the end of 2026, as before, 0.176 until the end of November 2027, and 0.21 from then on. From December 2027 both are judged at 300 s and no longer at 600 s.
- The error texts for a missing issue are "no issue at or before target" and "no available issue at or before target"; they named ultra-rapid issues. The error codes are unchanged.

### Fixed

- The documentation of `CommonIssuePlan`, `UltraIssue` and `sp3ContentStartConvention` named only ultra-rapid centers. Every center whose catalog entry lists issues takes part and needs an issue, the near-real-time center `wum_nrt` with its hourly issues included. Which centers are asked is unchanged.
- The TypeScript type `ExactProductIdentityInput` lacked the publisher `"WUM"` and the class `"near_real_time"`, so TypeScript refused the identity of a `wum_nrt` product that `sp3MergeInputIdentity` accepts and returns. The error for an unknown publisher now names `WUM` too.
- The TypeScript type `RtcmDeparture` names the kinds `"orderExceedsDegree"` and `"recordsShort"`, and `ContinuityDefect` the kind `"unusable_sample"` with `sampleIndex` and `reason`.
- `RtcmDeparture` of the kinds `"orderExceedsDegree"` and `"recordsShort"` had only a text. It now has `messageNumber` with `layerIndex`, `degree` and `order`, or with `declared` and `read`.

## [4.8.0] - 2026-12-24

### Added

- Every receiver solve that takes an SPP request accepts the limits and the coarse search of `solveSpp`: `maxPdop`, `maxGdop`, `minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM`, `validation` and `coarseSearchSeeds`. `solveStatic` has one set of them for all epochs, in its options or in the epochs. `sppPolicy` of the PPP auto-init options holds those of the code solutions that start the solve.
- Decisions for fetching products, without any network access: `productRequestTarget`, `resolveProductRedirect` and `maxProductRedirects` check addresses and redirects and state which credentials a request may carry; `catalogSourceAction` and `summarizeCatalogSources` decide the order of sources and describe a fetch without a product; `centerAbsenceIsFailure` separates failed centers from missing products; `CommonIssuePlan` finds the newest ultra-rapid issue that all, or a given number, of several centers have.
- `GnssProductIdentity`: `withFormatVersion`, `withoutFormatVersion`, `isSatisfiedBy`, `isServedByCached`, `cacheLookupAlternatives` and `cacheProductRelpath`; `productCacheLayoutRoot`.
- `points` of the result of `StatePropagator.propagateTo` and `propagateToWithContext`: the state at the end of every accepted step with `denseOutput: true`. Dormand–Prince 8(5,3) has no continuous solution, so `dense` stays `undefined` for it.
- `BrowserExactProductCache.prune({ maxAgeMs, maxTotalBytes, dryRun })` removes entries by age and total size and reports each one. Commits now record their time. Entries of 4.7.0 and earlier have none: they are never removed by age and are the first to go for the size limit.
- `extrapolatedSats` of `SppSolution`, `StaticSolution` and the Doppler velocity solution, and `pppExtrapolatedSats(source, epochs)`: the satellites whose state a solve took from outside the records of a precise product.
- `withExtrapolate(true)` and `extrapolate` on `Sp3` and the precise sample sources, interpolants and artifacts, and the option `extrapolate` of the prediction functions, for states up to 900 s outside the records.
- `untested` of the report of `checkContinuity` and of the continuity report of a merge, and `influencingUntested` of a window verdict, name the samples that were not judged, with the reason.
- `subproblem` (`"minpackLmpar"`, the default, or `"scipy"`) selects the trust-region step in `solveStatic`, `fitTle`, `locateSource`, the broadcast fits and the trajectory fit.
- `minAmbiguityEpochs` of the RTK arcs, 2 by default: the least number of epochs of a part that a cycle slip or a gap has cut off. The observations of a shorter part are left out unless an epoch or a constellation needs them. The cycle-slip policy `"none"` does not look for slips.
- `productRequestDefaults()`, `exactCacheDefaults()` and `isRetryableProductStatus(status)` give the engine's number of attempts, times and repeatable HTTP statuses for product requests and the exact cache.
- `missingCelestialPole` of `IgsErpFile.toIers2010EopSamples` and `toIers2010Provider`: `"keep"`, `"zero"` or `"skipRow"` for days without `dX`/`dY`. `"keep"` is also a policy for missing fields of the other Earth orientation files.
- `coarseGeoidUndulation`, `coarseGeoidUndulationsRad`, `coarseGeoidUndulationsDeg`, `coarseOrthometricHeightM` and `coarseEllipsoidalHeightM` read the built-in 30-degree geoid grid.
- `ObservationFilter.all()`, the filter that keeps every observation.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.8.0 and `trust-region-least-squares` 0.15.0 releases.
- Scenario results identify the engine as `4.8.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.8.0`.
- The WebAssembly module is larger: 21.8 MB, where it was 20.1 MB in 4.7.0.
- Times are converted by one set of engine functions, exact and rounded once. Results that differ from 4.7.0:
  - An epoch labelled `:60` (a leap second) in an SP3 or RINEX clock file was given one second early in `...J2000Seconds` outputs, merge reports and samples. It is now the second after `:59`: `:60.25` gives the J2000 second of the following midnight plus `0.25`. The label itself is kept, and an epoch taken from a file and passed back still names it.
  - J2000 seconds converted to a split Julian date (precise samples, bias lookups, broadcast comparison), Unix microseconds given to SGP4 (close approaches, decay) and the rounding of IONEX epochs before J2000 that lie halfway between two seconds (now the later second) can differ in the last bits. An orbit fitted to samples with such epochs moves by micrometres.
  - `TimeScales` and `Instant` getters `ttJdSplit`, `ut1JdSplit` and `tdbJdSplit` keep the fraction from 0 to below one day; whole days are carried into the whole part.
  - `Instant.fromUtc` rounds a second such as `59.9999996` to the next minute instead of refusing it, except in the last minute before a leap second. It refuses years outside 0 to 9999 and a time that rounds to the year 10000.
  - Split Julian dates whose parts have a day to carry are accepted by `TimeScales.fromSplitJulianDate`, the troposphere functions and precise samples.
  - `galileoNequickDelay` refuses calendar fields out of range, such as hour 25, instead of carrying them.
- `terrain` lookups accept the interpolation `"nearest_posting"` beside `"nearest"` in every function. `dynamicsModel: null` in RTK update options and `warmStart: null` in moving-baseline options count as not given.
- `solveBroadcast` (every overload) and `solveSppSbas` check each solution against the engine's default limits, as `solveSpp` does: a receiver radius, a residual RMS or a geometry outside them throws a `PositioningError` with the kind `SOLUTION_REJECTED`. 4.7.0 returned such solutions. State wider limits to accept them. Accepted solutions are the same, and the text of an error starts with `SPP solve failed:`, as from `solveSpp`.
- `GnssExactProductSet`: An expected identity without a format version now accepts the one available identity that is equal in every other field. Such a set was refused before.
- Defaults follow the engine, so that every function and language package uses the same value. State the old value to keep a former result.

  | Option | 4.7.0 | Now |
  |---|---|---|
  | method of `propagateCovariance` without `integrator` | Dormand–Prince 5(4) | automatic, Dormand–Prince 8(5,3); it refuses `relTol` and `initialStepS` |
  | method of a stated `integrator: "dp54"` in state and variational propagation and in orbit fits | Dormand–Prince 8(5,3) | Dormand–Prince 5(4), so that a stated `relTol` and `initialStepS` take effect, also in `propagateState`; leave `integrator` out for 8(5,3) |
  | `forceModel` of the precise-orbit fits (`fitSp3PreciseOrbit`, `fitPreciseEphemerisSampleOrbit` and their variants) | `"two_body"` | `"earthPhaseA"`, as `gapFit.fit` of `sp3OrbitEvents` already had |
  | `skyfieldCompat` of `temeToGcrs`, `gcrsToItrs` and their variants | `true` | `false`, up to 4e-8 m apart |
  | `applyTroposphere` of `prepareIonosphereFreeRtkArc` and of `ionosphereFree` in a structured wide-lane configuration | `false` | `true`, as the flat configuration and the solve from RINEX already had |
  | the arguments of `Sp3.checkContinuity`, each one that is not given | no check of its kind | the speed bound of MEO satellites, the residual check with a tolerance that follows the orbit; `null` turns a check off. `checkContinuity("leo")` now also checks residuals and `checkContinuity(undefined, 1)` also speeds |
  | `troposphereModel` of the single-point, static and RINEX solves | `"rtklib"` | `"saastamoinenNiell"`: 24.25 m at 5° of elevation (was 27.84 m), 13.28 m at 10° (13.97 m), 4.77 m at 30° (4.85 m), 2.39 m in the zenith (2.43 m). Fixes move up by 0.2 to 0.5 m. `"saastamoinenNiell"` without stated `met` takes the standard atmosphere at the height of the receiver, also where the model was stated before; 4.7.0 took the values at sea level. State `met: { pressureHpa: 1013.25, temperatureK: 288.15, relativeHumidity: 0.5 }` for the delays of 4.7.0 |
  | weather of a PPP solve with `tropo.enabled` that states none | the values at sea level, at any height | the standard atmosphere at the height of the receiver. At 956 m the height error of a static solution falls from −31 mm to −19 mm with `estimateZtd`, and from −0.96 m to 0.09 m without it. State `pressureHpa: 1013.25`, `temperatureK: 288.15` and `relativeHumidity: 0.5` for the former solution |
  | `met` of the rows of `sppInputsFromRinexObs` and `tropo` of `PppKinematicConfig.measurement` where no weather is stated | the values at sea level | left out |
  | `BroadcastEphemeris.selectionPolicy` | `RtklibNearestReference` | `LatestUsable`, the usable record sent last. Over 25 June 2020 the RMS difference of the GPS orbits at one station from final orbits falls from 1.402 m to 1.382 m |
  | `earthRotation` of the Doppler velocity | `"rtklibResdop"` | `"rangeDerivative"`, which has the right sign: 2 to 12 mm/s in the range rate of a GPS satellite, about 10 mm/s in the velocity at 224 m/s |
  | `varianceModel` of the SBAS ionosphere grid | `"rtklibAgeScaled"` | `"do229"`: 0.2994 m² for GIVEI 5 in the zenith at any age, where it was 0 m² at age 0. A satellite whose cell has no finite GIVE variance is left out |
  | ionosphere correction of `solveSppSbas` that is not stated | off | on where the store holds a usable grid; a stated `true` or `false` holds |
  | `cycleSlip` of `solveRtkArc`, `solveStaticRtkArc`, the single-frequency RINEX baselines, `fixWideLaneRtkArc` and `wideLane` in a structured configuration | no search for slips; `"none"` states it now | `"splitArc"`. In 10,800 simulated static arcs, two thirds of them with slips, the integers are right in 8198 (was 3079) and wrong in 48 (346) |
  | cycle slips in `solveWideLaneFixedRinexRtkBaseline` and in `solveWideLaneFixedRtkArc` with one flat configuration | `"dropSatellite"`, fixed | `cycleSlip`, by default `"splitArc"` |
  | wide-lane estimate of the same two calls | at least 2 epochs, 0.5 cycles, an arc with fewer epochs is an error; fixed | `wideLaneOptions`, by default `minEpochs: 10`, `toleranceCycles: 0.5`, `skipShortFragments: true`. State `minEpochs: 2`, `skipShortFragments: false` and `cycleSlip: { policy: "dropSatellite" }` for the former solve |
  | `minAmbiguityEpochs` of the RTK arcs, an option since this version | every part was kept, also one of a single epoch | 2; `1` states the former solve |
  | `options` of `fixWideLaneRtkArc` and of `wideLane` in a structured configuration | had to be stated | the same defaults as above |
  | tolerance of the residual check of `checkContinuity`, `continuityVerdict` and `verifyContinuity` | 1.0 m | 0.2 m and the largest interpolation error of the orbit at the sample. A sample that would need more than 1 m is not judged; a stated number judges every satellite |
  | troposphere of the code solutions that start a PPP solve | off | that of the PPP solve, with its weather; `sppTroposphere: false` states the former start |
  | method of the trust-region orbit fits without a stated one | Dormand–Prince 5(4) | Dormand–Prince 8(5,3): at most 0.3 mm for one-day GPS arcs |
  | `subproblem` of the nonlinear fits | SciPy's step | `"minpackLmpar"`. Positions move by up to 8e-9 m, by up to about 0.5 mm with robust weights, reduced orbits by 7 mm, and located sources by up to 0.07 m where the sensors determine them poorly. TLE fits of a geostationary orbit move by up to 1 m and take 4 evaluations instead of 26 to 35 |
  | `EcksteinHechlerTerms` | `Orekit` | `Published`: 60.0 m RMS from numerical integration over a day, against 70.7 m. Positions move by about 21 m at eccentricity 0.001 and 107 m at 0.005 |
  | force model of `estimateDecay` | `"two_body"` | `"two_body_j2"`; the decay time of circular orbits of 200 to 350 km changes by −34 % to +63 % |
  | Earth figure of the eclipse seasons | sphere | WGS84 ellipsoid. The ends of a season move by up to 1.0 h for GPS, 1.9 h for geostationary orbits and 35 h for a sun-synchronous orbit at 700 km. The shadow functions without a model argument keep the sphere |
  | `method` of the collision probability | `"foster_equal_area"` | `"alfano_2005"`. For probabilities of 1e-3 or more the median change is 3 %; for long thin covariances it can be 100 % |
  | geoid of `geoidUndulation`, `geoidUndulationsRad`, `geoidUndulationsDeg`, `orthometricHeightM` and `ellipsoidalHeightM` | 30-degree grid | EGM96 1-degree grid: 20.3 m RMS and up to 78.1 m apart. The `coarse` functions read the former grid |
  | missing LOD, `dX` and `dY` in Earth orientation files | 0 | missing. The provider takes a missing LOD from UT1 and refuses epochs next to a day without `dX`/`dY`, as in most IGS files; `"zero"` states the former values, up to about 0.45 mas off |
  | `dynamics` and `glonassAmbiguityMode` of `RtklibRelpos` | `true` and `"fixAndHold"`, which the filter refused | `false` and `"off"` |
  | wait for the lock of the exact cache in `withLock` | 30 s | 30 minutes, as the holder may be downloading |

- `estimateResidualIonosphere` of the static float PPP solves gives one receiver clock. The observations do not separate a common shift of the clocks, the ionosphere states and the ambiguities, so that a solve reported `converged` with a shift that depended on the start, up to 8 km over four starts of one arc, or failed. The states now sum to zero over the arcs that common epochs connect, and the clocks hold their mean. The position is the same to 0.1 mm where the arc determines it. The variance factor and the scaled covariances count one more degree of freedom. An arc whose satellite motion does not determine the position is refused as singular geometry.
- The fixed PPP solves refuse `estimateResidualIonosphere: true`, and a float solution that estimated these states, with an error that names `estimateResidualIonosphere` or `floatSolution.residualIonosphereM`. The shift moves the ambiguities, so that they are not integers. The solves failed in the integer search or returned fixed ambiguities that the start had moved.
- A solve no longer returns a fix outside the default limits: a geocentric radius from 6,344,752 m to 8,378,137 m, a residual RMS up to 10 km and a geometry of full rank. This now also holds for `solveWithExactEpoch`, the placement, Doppler, fallback, static and DGNSS solves. State wider limits to accept such a fix. The text of a `dgnssSolve` error in the rover solution starts with `rover solve: SPP solve failed:`.
- `predict`, the prediction batches and the state and interpolation functions of precise products throw for an epoch before the first or after the last record of the satellite. They extrapolated by up to 900 s without saying so, with errors that can reach decimetres. State `extrapolate: true` or `withExtrapolate(true)` for the former states. Positioning solves still extrapolate and name the satellites.
- An empty selection selects nothing: `satellites: []` and `systems: []` in the DOP functions, `systems: []` in merges, an empty `ObservationFilter`, and an empty map of codes. They meant all. `null` and `undefined` mean all, and a system named with an empty list of codes in an `ObservationFilter` means all its codes. An empty preference list in `signalPolicy` leaves the system out.
- A field of the integrator options that the method does not read is refused by name unless it has its default value: `relTol` and `initialStepS` with Dormand–Prince 8(5,3), and `absTol`, `relTol`, `minStepS` and `maxStepS` with RK4. They had no effect. Remove the field, set `absTol`, or state Dormand–Prince 5(4), which reads all of them.
- `attested` of a continuity report is `false` when a sample was not judged. The first and the last sample beside a gap are not judged where they lie outside the nodes of their prediction, whatever the tolerance.
- `glonassAmbiguityMode: "off"` of `RtklibRelpos` uses GLONASS observations and leaves their ambiguities float. It resolved them as `"on"` does, which still gives those results.
- `coarseSearchSeeds` above 10,000 is refused. A coarse search that finds no solution reports the limit that refused a fix instead of the error of the last start.
- `CoverageGrid.visibleMask` and `accessCounts` throw for a threshold that is not finite, as `tryVisibleMask` and `tryAccessCounts` do. They counted no satellite as visible.
- `tropo` of the PPP configurations needs `pressureHpa`, `temperatureK` and `relativeHumidity` together or none of them, and names the missing one. A single one was completed with the values at sea level.
- `denseOutput: true` with an explicit Dormand–Prince 8(5,3) returns the accepted steps in `points`. It was refused.
- NeQuick-G in exact arithmetic takes about 0.4 of the time of 4.7.0, with the same results.
- `muKm3S2` is accepted by `propagateCovariance` with `forceModel: "two_body_j2"`. Every propagation and orbit fit refuses it with a `TypeError` for an Earth Phase A or B force model, which has its own gravitational parameter, unless it states that value; it was ignored there. The same holds for an orbit fit without a `forceModel`, whose default has its own value too.
- `orbitFitOptionsTrustRegion()` returns `integratorOptions` with the automatic selection in place of `integrator: "dp54"`: its fits use Dormand–Prince 8(5,3). Where a caller states both, the automatic selection holds.
- `integratorOptions.denseOutput` throws a `TypeError` in orbit fits and in `gapFit.fit` of `sp3OrbitEvents`; it was ignored.
- The `integrator` argument of `propagateVariational` may be `null`, which selects the method automatically.

### Fixed

- An unknown, misspelled or misplaced property of an options object is refused with a `TypeError` that names it, in every function and at every depth. Most functions ignored it, so that `{ maxPDOP: 3 }` or `{ minledgersamples: 5 }` had no effect. Data records (observations, samples, stations, messages, elements) may still have further properties; a misspelled optional field of a record has no effect. The types of `propagateState` and of `OrbitFitOptions.integratorOptions` no longer allow arbitrary properties.
- A known option that the chosen mode does not use is refused with a `TypeError` that names it. A value that states what happens anyway, the default of the option, `null` and `undefined` are accepted. These were ignored:
  - Force models: a component, `reKm`, `j2`, degree or order that the `kind` does not have; two names of one value that state different values, such as `muKm3S2` and `twoBodyMuKm3S2`; `muKm3S2` of a propagation beside another one in `forceModel` or with `twoBody: false`; a component stated as `false` that the `kind` always has, such as `thirdBody: false` with `"earth_phase_a"`; `moonEclipse: true` with `ShadowFunction.Conical`, which has no shadow of the Moon and switches it off; a gravitational parameter of a body that is off; `zonal.maxDegree` beside `j2` to `j6`, and a coefficient of a zonal degree that is not selected; `areaM2` or `massKg` beside `areaToMassM2Kg`; forms of the drag coefficient that give different values; `drag.spaceWeather` beside a separate source of space weather. A component stated as `false` or `"none"` leaves the choice to its second name: `{ solarRadiationPressure: false, srp }` applies `srp`.
  - The scale of a loss (`fScale`, `fScaleM`, `fScaleS`) with the linear loss; in `fitTle`, `velocityWeightS` with `useVelocity: false` and a second choice of the epoch that names another time.
  - `linearSolve` and the tolerances of `solverOptions` in an orbit fit with `estimator: "normalizedQr"`.
  - PPP: `estimateZtd` and `estimateTropoGradients` of `tropo` with `enabled` off, and its weather and `vmf1` where `enabled` is not stated; `sppInitialGuess` and `sppTroposphere` beside `initialGuess`; `sppMet` where `sppTroposphere` is not stated; `stationTideConstants` where `solidEarthTide` is not stated.
  - RTK: `satellite` or `references` with another reference `mode`; `elevationWeighting` with the RTKLIB stochastic model; `partialMinAmbiguities` without `partialAmbiguityResolution`; the filter settings of `updateOpts` in static solves, and the two prior sigmas in static solves from RINEX files; `reference`, `wavelengthsM` and `offsetsM` in the final step of a wide-lane solve; `carrier` with `enableCarrierRtk: false`.
  - Positioning: the data and the model of a correction that is off and not stated. For `corrections.ionosphere` these are `klobuchar`, `beidouKlobuchar`, `galileoNequick`, `sbasIono`, `nequickGArithmetic` and, in the RINEX options, `galileoIonosphere`; for `corrections.troposphere` they are `met` and `troposphereModel`. They are accepted where the switch is stated as `false`. `systems` without the system of one of the `satellites` in the DOP functions; `troposphereModel` and `nequickGArithmetic` in the options of `solveStatic`, and `nequickGArithmetic` in those of `solveSppBatch`, when no epoch applies the correction and one does not state it; `varianceOptions` of `raim` without `weightEntries`; `cn0ScaleM2` with the variance model `"elevation"`, except for `sigmas`, `weightVector` and `weightEntries` where an entry has its own C/N0.
  - Positioning: `klobuchar`, `beidouKlobuchar` and `galileoNequick` beside `sbasIono`; `met` with `troposphereModel: "rtklib"`; `nequickGArithmetic: "fast"` in a solve that does not evaluate NeQuick-G.
  - `precedenceScope: "satellite_arc"` of `mergeSp3` unless `combine` is `"precedence"`. `sp3MergeInputIdentity` still accepts it, because it is part of the identity.
  - `directionOfEnergy` `"high"` of `lambertBattin` with `nrev` 0, where there is one transfer.
  - `polarMotion` of `observe` for the Sun and the Moon; `alpha` of a sidereal template other than `"ewma"`; averaging factors with an octave or full tau grid; geofence uncertainty fields of another `kind`; `frame.reference` with `"enu"`; sensor values beside `imuSpec.preset`.
- `solveStatic` has one `withGeodetic`, `robust`, `qzssClock`, `troposphereModel`, `nequickGArithmetic`, `coarseSearchSeeds` and set of limits for all epochs. One that its options leave out is taken from the epochs that state it. Different stated values are refused with a `TypeError`, among the epochs and between an epoch and the options; the options replaced those of the epochs, and `robust` of the first epoch was used for all. An epoch without the troposphere or the ionosphere correction does not count for the model of that correction.
- `null` counts as not stated in every options object. `method: null` selected Dormand–Prince 5(4) in `propagateCovariance`, `StatePropagator` and the other propagations, where a missing `method` selects 8(5,3). `null` still turns off a check of `checkContinuity`, `continuityVerdict` and `verifyContinuity`.
- An integer argument that is not a whole number or does not fit its type throws a `RangeError` that names it. `Instant.fromUtc(2020.9, 1, 1)`, `isOk(2 ** 32)` and `isOk(NaN)` were cut or wrapped to another value.
- A `coarseSearchSeeds`, a `numSamples` of `replica`, an `epochs.count` of a scenario, a harmonic order of `Ecom2SolarRadiationPressure.parameterNames`, or a window with a step so small that the result needs more memory than the module can have throws a `RangeError`. It ended the call with a trap, and repeated traps made the module unusable.
- `muKm3S2` of zero or below in a request of `propagateState` or `propagateCovariance` is refused with a `RangeError`.
- `referenceSensor` other than 0 without `mode: "tdoa"` is refused by the source localization functions. It was ignored.
- `solveBroadcast` and `solveSppSbas` apply `maxPdop` and `coarseSearchSeeds`, which they accepted and ignored. A solution above `maxPdop` is refused, and a coarse search can start the solve from another position. An invalid value throws a `RangeError`, and a `coarseSearchSeeds` that is negative or not a whole number a `TypeError`.
- `Sp3.solveSppBatch` solves each epoch with the `maxPdop`, `coarseSearchSeeds` and `withGeodetic` it states. They were accepted and ignored there. An epoch may now state `maxGdop`, `minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM` and `validation` too, which were refused. An option stated for the whole batch replaces that of the epochs, as before.
- `solveStatic` applies `maxPdop` and `coarseSearchSeeds`, which it accepted in an epoch and ignored.
- The default pass search, without a positive `timeToleranceS`, finds dips below the mask between two maxima, or a maximum and an end of the window, in `findPasses`, `findExactPasses`, their batch and `WithValidity` forms, `visibilitySeries` and the pass functions of `Constellation`. Two passes were given as one, and a pass that ended before a second one still open at the end of the window was missing. From latitude 0 and longitude 0 with a mask of 10°, the six hours from 2026-12-23 00:00 UTC lacked the pass of COSMOS 2476 from 1,936 to 14,312 s. For satellites whose rate at apogee is at most six revolutions per day it also finds dips and short passes beside a maximum that lies between two of its samples, and the right culmination of a pass that reaches such a maximum. All other passes keep their bits. Dips and passes of at most 0.5 s can still be missed, and with a positive tolerance those between two samples.
- With a positive `timeToleranceS`, the same pass functions give the crest as culmination where it lies in the first or last sampling step of a pass, with its maximum elevation. They gave the start or the end of the pass, or a lower maximum, mostly for a pass open at the start of the window with its crest soon after. A crest within a second of an end of the window can still be given about half a second off. All other culminations keep their bits.
- The type of `preprocessing` in `RtkArcConfig` is `RtkArcPreprocessing`. It did not allow the labels of `cycleSlip`.
- The robust setting `outerTolM: 0` is refused by the fault-detection functions with a `RangeError`, as in every other solve. It was accepted there.
- `propagateState` and `propagateStateWithSpaceWeather` accept `method`, which their types declare. They refused it with a `TypeError`.
- A sample or a query at an `:60` epoch of an SP3 or RINEX clock product has its own place, one second after `:59`, in precise samples, look angles, orbit fits, orbit scoring and merges. A merge of a product with both seconds was refused. Continuity checks measure elapsed time across a leap second.
- Samples at fractional seconds in `preciseEphemerisSamplesFromCubicClockSamples` keep the time they state. They were moved to the whole second at or before it.
- `parseNavcen` counts an active `UNUSUFN` notice without a time as an outage, and no longer a forecast (`FCST...`), which `parseNavcenAt` applies in its interval.
- `"saastamoinenNiell"` and the PPP solves correct receivers from 5000 m below the ellipsoid to 84,852 m above it. Below −100 m and above 10,000 m the delay was zero, about 7 m of height at the Dead Sea.
- `slantDelayM` of `SbasIonoGrid`, `ionoSlantDelayM` of `SbasCorrectionStore` and the SBAS protection levels return at once for a longitude of many turns. They took off one turn at a time: 1e10 rad took seconds and 1e155 rad did not end.
- The lighting ratio of a satellite in the overlapping shadows of the Earth and the Moon is 0. It could be negative, down to −10.
- `solveRtkArc` carries on through an epoch with fewer than three double differences. Whether such an epoch failed depended on rounding.
- Drag has a density at high latitudes between about 108 and 119 km for a daily `Ap` above about 200, where it fell towards zero or ended the propagation with an error.

## [4.7.0] - 2026-12-22

### Added

- `nequickGArithmetic: "exact" | "fast"` (`NequickGArithmetic`) selects how NeQuick-G is evaluated, on `nequickGStecTecu` and `nequickGDelayM` (`NequickGEval`), on the requests of every solve that can evaluate it (`SppRequest`, `FdeRequest`, each epoch of a batch), on `StaticSolveOptions`, on `SppBatchOptions` for a whole batch, and on the RINEX options (`RinexSppOptions`) or the solve options of `solveSppFromRinexObs`. The default `"exact"` gives the exact value of the published equations for the given inputs, rounded once. `"fast"` takes about a fifth of the time. Its largest error found in a million random rays from the ground to navigation satellites is about `2e-12` relative and `3e-11` TECU; rare special rays have larger errors, up to `7e-3` relative and 0.5 TECU. An unknown value throws a `TypeError`, as does the option inside a nested object that would ignore it, such as `corrections`. Without NeQuick-G in the solve the option has no effect, and assembled RINEX and RTCM rows do not carry it. Follows the core `NequickGArithmetic`.
- Terrain horizon masks (`terrain_horizon`): `horizonMask`, `HorizonMask`, `HorizonStation`, `HorizonEarthModel`, `HorizonCoveragePolicy`, `HorizonVerdict`, and typed `HorizonMaskError` details, covering ITRF, geodetic, and terrain-surface stations, strict and allow-unknown coverage policies, per-sector status, limiting points, target verdicts, and geoid-gap reporting over `MmapTerrain` stores.
- Geoid grids, readers, interpolators, and frame checks (`geoid`): `GeoidGrid` readers (`fromProjGtx`, `fromProjGtxWithUnit`, `fromNgsBin`, `fromNgsBinWithReference`, `fromIsg`, `fromSamples`, `newCellCentered`), `egm96Grid`, `projGtxNodata`, `ngsBinNodata`, `ngsBinNodataNeg`, `GeoidInterpolation` (`Bilinear`, `BilinearProjFused`, `NgsBiquadratic`, `NgsIntgSpline`), the direct calls `undulationBiquadraticRad`, `undulationBiquadraticDeg`, `undulationNgsIntgRad` and `undulationNgsIntgDeg`, `GridRegistration`, `GridRowOrder`, `GeoidLengthUnit`, `geoidLengthUnitToMetersFactor`, grid layout getters (`registration`, `latMinDeg`, `lonMinDeg`, `dlatDeg`, `dlonDeg`, `nLat`, `nLon`, `nodeLatMinDeg`, `nodeLatMaxDeg`, `nodeLonMinDeg`, `nodeLonMaxDeg`), `GeoidReference`, `GeoidGrid.reference` / `withReference` / `setReference`, frame/datum helpers (`geoidReferenceFrameParseLabel`, `geoidReferenceFrameDisplay`, `geoidReferenceFrameMatches`, `geoidReferenceFrameFromTerrestrialFrame`, `geoidVerticalDatumParseLabel`, `geoidVerticalDatumDisplay`), no-data inspection (`hasNodata`, `nodataCount`, `isNodata`, `sampleM`, `undulationOrGapRad`, `undulationOrGapDeg`, `orthometricHeightOrGapRad`, `orthometricHeightOrGapDeg`, `ellipsoidalHeightOrGapRad`, `ellipsoidalHeightOrGapDeg`), and frame-checked height conversions (`checkFrameCompatibility`, `undulationCheckedRad`, `undulationCheckedDeg`, `orthometricHeightCheckedRad`, `orthometricHeightCheckedDeg`, `ellipsoidalHeightCheckedRad`, `ellipsoidalHeightCheckedDeg`).
- Geodesic ellipsoids, polygons, and polylines (`geodesic`): `GeodesicEllipsoid` (`wgs84`, `grs80`, `sphere`, `direct`, `inverse`, `polygon`, `polyline`, `polygonAreaPerimeter`, `polygonAreaPerimeterWith`, `polylineLength`, `polygonWithHolesAreaPerimeter`, `polygonWithHolesAreaPerimeterWith`), `GeodesicPolygon` (including `addPoint`, `addEdge`, `compute`, `computeWith`, `testPoint`, `testPointWith`, `testEdge`, `testEdgeWith`), and WGS84 convenience calls (`geodesicPolygonAreaPerimeter`, `geodesicPolygonAreaPerimeterWith`, `geodesicPolylineLength`, `geodesicPolygonWithHolesAreaPerimeter`, `geodesicPolygonWithHolesAreaPerimeterWith`).
- Tectonic plate motion models (`frame_catalog`): `TectonicPlate`, `tectonicPlateCode`, `tectonicPlateName`, `tectonicPlateFromName`, `PlateMotionModel` (`Itrf2014Pmm`, `Itrf2020Pmm`, `Itrf2020PmmRotationOnly`), `plateMotionModelProvenance`, `plateMotionModelReferenceFrame`, `itrf2014PmmPoles`, `itrf2020PmmPoles`, `itrf2020PmmOriginRateBias`, `plateMotionPoles`, `plateRotationPole`, `plateMotionOriginRateBias`, `plateVelocity`, `plateVelocityEnu`, `plateDisplacement`, `propagatePositionOnPlate`, and `transformBetweenEpochs`.
- NMEA 0183 extensions (`nmea`): `parseNmeaMessage`, `parseNmeaMessages`, `parseNmeaMessagesStr`, `NmeaMessageParseResult`, `nmeaGnsModeForSystem`, and writers `nmeaWriteGns`, `nmeaWriteHdt`, `nmeaWriteThs`, `nmeaWriteRot`, `nmeaWriteVtg`, `nmeaWriteGst`, and `nmeaWriteProprietary`, supporting `GNS`, `HDT`, `THS`, `ROT`, and pass-through proprietary sentences.
- GNSS almanacs (`gnss_almanac`) and IGS Earth rotation files (`igs_erp`): `GnssAlmanac`, `AlmanacRecord`, `AlmanacFormat`, `AlmanacHealth`, `semicircleToRad`, `semNominalInclinationSemicircles`, `resolveWeekRollover`, `decodeGpsAlmanacHealth`, and `decodeQzssAlmanacHealth` for SEM and YUMA reading, writing, construction, and satellite-state evaluation; `IgsErpFile`, `ErpUt1Convention`, `erpUt1ConventionFull`, `erpUt1ConventionIsTaiReferenced`, `erpUt1ConventionHasZonalTidesRemoved`, `ErpLodConvention`, `erpLodConventionHasZonalTidesRemoved`, `igsErpArcsecToRad`, `ErpZonalTidePolicy`, `ErpOutOfRangePolicy`, `lunisolarFundamentalArguments`, `zonalTideUt1rCorrection`, `zonalTideUt1sCorrection`, `ut1rTermCount`, `ut1sTermCount`, and `PolarMotionSample`. `IgsErpFile.toIers2010EopSamples` and `toIers2010Provider` refuse a file whose adjacent records are out of order or more than 37 days apart.
- Earth orientation and leap-second file parsers, custom time tables, and catalog entries (`eop`, `frames`, `earth_orientation`, `data`): `parseFinals2000a`, `parseFinalsIau1980`, `parseEop20C04`, `parseEop14C04`, `parseLeapSecondsList`, `parseIersLeapSecondDat`, `parseTaiUtcDat`, `FinalsTable`, `C04Table`, `LeapSecondFile`, `TimeTables`, `TimeScales`, `EopFlag`, `FinalsValueSource`, `CelestialPoleConvention`, `MissingFieldPolicy`, `C04Series`, `LeapSecondFileFormat`, `Instant.timeScalesWithTables`, `gcrsToItrsWithTables`, `itrsToGcrsWithTables`, `temeToGcrsWithTables`, `PolarMotionSeriesEarthOrientationProvider`, `Iers2010EarthOrientationProvider.newWithLeapSeconds`, `Iau2006Rotation.fromUtcWithLeapSeconds` / `interpolateEopUtc` / `interpolateEopUtcWithLeapSeconds`, `PropagationContext.withPolarMotionSeriesProvider`, and `EarthOrientationProduct` catalog helpers (`earthOrientationProductCode`, `earthOrientationProductFromCode`, `earthOrientationFilename`, `earthOrientationArchiveUrl`, `earthOrientationCacheRelpath`).
- Split-Julian-date almanac calls (`almanac`): `AlmanacTimeScale`, `almanacTimeScaleLabel`, `seasonsJd`, `seasonsSpkJd`, `moonPhasesJd`, `moonPhasesSpkJd`, `moonPhaseDegJd`, `moonPhaseDegSpkJd`, `lunarSolarEclipsesJd`, and `lunarSolarEclipsesSpkJd` in TT or TDB. The calls without an SPK kernel take only dates within two centuries of J2000.0, TT Julian dates 2378495.0 to 2524595.0, and refuse others.
- Catalog-wide conjunction screening and SGP4 metadata (`tca`, `sgp4`): `screenTcaCatalog`, `defaultCatalogGridMemoryBytes`, `Tle.opsmode` / `elementSet` / `epochJd`, and `Sgp4Satellite.opsmode` / `elements` / `elementSet` / `epochJd`.
- Navigation records, SPP placement/Doppler options, and SBAS ionospheric variance models (`rinex_nav`, `spp`, `sbas`): `BroadcastSelectionPolicy`, `BeidouSppSignal`, `beidouSppSignalFrequencyHz`, `BroadcastGroupDelaysJs.tryBeidouCodeDelayM` / `beidouIonosphereFreeCodeM` / `beidouIonosphereFreeDelayM`, `BroadcastRecordJs.statedTransmissionTimeSow`, `GlonassRecordJs.knownMessageFrameTimeS`, `SbasRecordJs`, `parseRinexSbasRecords`, `RinexNavFile.systemTimeOffsets` / `earthOrientations`, `BroadcastEphemeris.selectionPolicy` / `setSelectionPolicy` / `beidouSppSignals` / `setBeidouSppSignals` / `beidouIonosphereFreeCodeAt` / `sbasRecords` / `sbasRecordCount`, `solveSppWithPlacementPseudoranges`, `DopplerEarthRotation`, `solveSppWithDopplerVelocityWithOptions` (and matching methods on `Sp3` and `BroadcastEphemeris`), `SbasIonoVarianceModel`, `SbasIonoGrid`, `SbasCorrectionStore.ionoGridHandle` / `ionoSlantVarianceM2` / `ionoSlantVarianceWithModelM2` / `ionoSlantVarianceDo229M2`, and `SbasIonoGridInput.varianceModel`.
- LAMBDA iteration limits and relative-positioning troposphere toggle (`ils`, `relpos`): `maxLambdaSearchIterations`, `lambdaIlsSearchWithOptions` with typed `LambdaSearchError` (`ITERATION_LIMIT_EXCEEDED`), and `RelposOptions.hydrostaticTroposphere`.
- Selective Eckstein-Hechler zonal terms (`analytic`): `EcksteinHechlerTerms`, `ecksteinHechlerTermsLabel`, `EcksteinHechlerPropagator.newWithTerms` / `fromMeanElementsWithTerms` / `terms`, `ecksteinHechlerMeanElementsWithTerms`, and `ecksteinHechlerOsculatingElementsWithTerms`.
- Bounded linear least squares, NNLS, dense QP, and nonlinear TRF options (`linear_least_squares`, `trls`): `lsqLinearBvls`, `nnls`, `nnlsWithOptions`, `solveDenseQp`, `BvlsStatus`, `QpStatus`, `BvlsResult`, `NnlsResult`, `QpResult`, `TrustRegionSubproblem`, `FiniteDiffScaling`, and `subproblem` / `diffStep` / `diffStepScaling` on `leastSquares` and `leastSquaresDropOne`. Results are exact for the given doubles and rounded once: parameters, residuals and cost of `lsqLinearBvls` and parameters and residual norm of `nnls` are those of the exact minimizer, with dependent columns the one of least norm. A start changes the work and not the result, except where `maxIter` or a fixed limit of work ends a solve: `lsqLinearBvls` then returns `BvlsStatus.IterationLimit` for `maxIter`, and the other cases throw a `LinearLeastSquaresError`. `solveDenseQp` returns solution, objective and multipliers of the exact minimizer, multipliers that are not unique with the least norm, and decides infeasible, unbounded and nonconvex problems exactly. If the constraints have no common point, often by rounding as with `x = 0.1`, `y = 0.2` and `x + y = 0.3`, all equalities and inequalities are relaxed by `QpOptions.tolerance`, and the result has the status `QpStatus.Relaxed` (`qpStatusLabel` `"relaxed"`); a tolerance of 0 refuses every contradiction with `INFEASIBLE`.
- Troposphere models and ZWD helpers (`tropo`): optional `model` on `tropoZenithDelay` (`TropoModelInput`: `"saastamoinen"` or `{ kind: "zwdAltitudeScaled", profile? }` with `ZwdProfileInput` and `ZwdAltitudeClampInput`), optional `model` on `tropoMappingFactors` (`MappingModelInput`: `"niell"` or `{ kind: "vmf1", ah, aw }`), and standalone `zwdZenithWetDelay` and `tropoZwdDelayXyz` (with `ZwdSlantOptionsInput` and `ZwdEpochInput`).
- Full-precision pass times, look angles at instants, and RTKLIB-epoch atmospheric delays (`sgp4`, `passes`, `tropo`, `ionex`): `ExactSatellitePass`, `FleetExactPass`, `LookAngle`, `Tle.findExactPasses` / `findExactPassesWithValidity` / `lookAngleAtInstant` / `lookAngleAtInstantWithValidity` / `lookAngleArcAtInstants` / `lookAngleArcAtInstantsWithValidity`, `Sgp4Satellite.findPasses` / `findPassesWithValidity` / `findExactPasses` / `findExactPassesWithValidity` / `lookAngleAtInstant` / `lookAngleAtInstantWithValidity` / `lookAngleArcAtInstants` / `lookAngleArcAtInstantsWithValidity`, `Constellation.exactPasses` / `exactPassOutcomes` / `exactPassOutcomesWithValidity` / `lookAngleArcsAtInstants` / `lookAngleArcOutcomesAtInstants` / `lookAngleArcOutcomesAtInstantsWithValidity`, standalone `findExactPasses`, `findExactPassesWithValidity`, `findExactPassesBatch`, `findExactPassesBatchWithValidity`, `lookAngleAtInstant`, `lookAngleAtInstantWithValidity`, `lookAngleBatchAtInstants`, `lookAngleBatchAtInstantsWithValidity`, `passInstantToUtcEpoch`, `tropoMappingFactorsAtRtklibEpoch`, `tropoSlantDelayAtRtklibEpoch`, `Ionex.slantDelayAtRtklibEpoch`, `Ionex.slantDelayWithPolicyAtRtklibEpoch`, `IonexSelection.slantDelayAtRtklibEpoch`, `ionexSlantDelayAtRtklibEpoch`, and `ionexSlantDelayWithPolicyAtRtklibEpoch`.
- Split-TT time scales and TEME-to-GCRS covariance transforms (`frames`, `tca`): `TimeScales.fromTtSplit`, `TimeScales.fromTtSplitValidated`, `TimeScales.temeToGcrsMatrix`, `temeToGcrsMatrix`, and `temeToGcrsPositionCovariance`, rotating TEME position covariances into GCRS for `tcaCollisionProbability`, `findTcaConjunctions`, `screenTcaConjunctions`, and `screenTcaCatalog`.
- Time format codecs (`time_formats`, `rinex_clock`): ISO 8601 and RFC 3339 parsing and formatting (`parseIso8601`, `formatIso8601`, `formatIso8601FullPrecision`, `formatIso8601WithOptions`, `ClockInstant.parseIso8601` / `toIso8601` / `toIso8601FullPrecision` / `toIso8601WithOptions`, `Iso8601DateTime`, `Iso8601DateFormat`, `Iso8601Separator`, `Iso8601UtcSuffix`, `Iso8601Error` with byte `position`, `iso8601GuaranteedFractionalDigits`, `iso8601LeapSecondGuaranteedFractionalDigits`, `iso8601MaxFixedFractionalDigits`); GPS coordinate seconds/days and two-part Modified Julian Dates (`GpsCoordSeconds`, `GpsCoordDays`, `ModifiedJulianDateSplit`, `gpsEpochJd`, `gpsEpochMjd`, `gpsEpochJdn`, `ClockInstant.fromGpsCoordSeconds` / `gpsCoordSeconds` / `fromGpsCoordSecondsSplit` / `gpsCoordSecondsSplit` / `fromGpsCoordDays` / `gpsCoordDays` / `fromMjdSplit` / `mjdSplit`); and CCSDS 301.0-B-4 Day Segmented and Unsegmented binary time codes (`CcsdsCdsTime`, `CcsdsCdsPField`, `CdsDayWidth`, `cdsDayWidthMaxDays`, `cdsDayWidthOctets`, `CdsSubmillisResolution`, `cdsSubmillisResolutionOctets`, `decodeCcsdsCds`, `encodeCcsdsCds`, `CcsdsCucTime`, `CcsdsCucPField`, `decodeCcsdsCuc`, `encodeCcsdsCuc`, `CcsdsTimeError`, `ccsdsEpochMjd`, `ccsdsEpochJd`, `ccsdsAgency1950EpochMjd`, `ClockInstant.fromCcsdsCds` / `toCcsdsCds` / `fromCcsdsCuc` / `toCcsdsCuc`).
- Batch and media-corrected observable predictions, direct DTED terrain constructors, and DGNSS GLONASS channels (`observables`, `terrain_store`, `dgnss`): `predictBatch`, `predictWithMedia`, `predictWithMediaSp3`, `predictWithMediaBroadcast`, `predictBatchWithMedia`, `predictBatchWithMediaSp3`, `predictBatchWithMediaBroadcast`, `PredictBatch`, `MediaPredictedObservables`, `PredictMediaBatch`, `MmapTerrain.fromDtedTileList`, `MmapTerrain.fromDtedTree`, and `DgnssSolveRequest.glonassChannels`.
- Body-fixed frames, IAU WGCCRE 2015 orientation, binary PCK, lunar PA/ME frames, ellipsoids, surface geometry, and surface observers (`body_frames`): frame-tagged `BodyFixedFrame`, `BodyFixedPositionKm`, `BodyFixedStateKm`, `BodyInertialPositionKm`, `BodyInertialStateKm`, `BodyOrientation`, and typed `BodyFrameError` (rejecting mismatched frames/centers); IAU WGCCRE 2015 rotational models (`IauBody`, `iauBodyAll`, `iauBodyNaifId`, `iauBodyFromNaifId`, `iauBodyName`, `iauBodyFrameName`, `iauBodyRadiiKm`, `iauBodyIsRetrograde`, `iauBodyFrame`, `IauOrientationAngles`, `iauOrientationAngles`, `iauOrientation`, `iauOrientationByNaifId`); NAIF DAF/PCK Types 2, 3, and 20 (`BinaryPck`, `BinaryPckKernels`, `DafPck`, `PckSegmentDescriptor`, `PckTransform`, `PckError`, `parseDafPck`); lunar Principal-Axis and Mean-Earth frames for DE421 and DE440 (`MoonFrameSeries`, `naifMoonId`, `moonMeanRadiusKm`, `moonPaDe421FrameId`, `moonMeDe421FrameId`, `moonPaDe440FrameId`, `moonMeDe440Me421FrameId`, `moonFrameSeriesPaFrameId`, `moonFrameSeriesMeFrameId`, `moonFrameSeriesMeToPaEulerArcsec`, `moonPaToMeMatrix`, `moonMeToPaMatrix`, `moonPaToMePosition`, `moonMeToPaPosition`, `moonPaToMeState`, `moonMeToPaState`, `moonPaToMeOrientation`, `moonMeToPaOrientation`, `moonPaOrientationFromPck`, `moonMeOrientationFromPck`, `moonPaOrientationFromKernels`, `moonMeOrientationFromKernels`); and surface geometry and observers (`BodyEllipsoid`, `PlanetocentricPosition`, `PositiveLongitudeSense`, `positiveLongitudeSenseForIauBody`, `positiveLongitudeSenseSign`, `PlanetographicPosition`, `planetocentricToBodyFixed`, `bodyFixedToPlanetocentric`, `planetocentricSurfaceToBodyFixed`, `planetographicToBodyFixed`, `bodyFixedToPlanetographic`, `SubPointMethod`, `SubPointResult`, `subObserverPointOnBody`, `IlluminationAngles`, `surfaceIlluminationAngles`, `BodySurfaceObserver`, `LocalEnuBasis`, `BodySurfaceLookAngle`, `BodySurfaceObservation`, `BodyObserveError`, `observeFromBodySurface`).
- RINEX 4 BeiDou-3 CNAV-1/2/3 and NavIC L1 navigation records (`rinex_nav`, `core_error`, `positioning_error`): `ModernBroadcastRecord`, `ModernBroadcastEvaluation`, `ModernNavMessage`, `modernNavMessageRinexToken`, `modernNavMessageFromRinex`, `BeidouSatelliteType`, `beidouSatelliteTypeCode`, `beidouSatelliteTypeFromCode`, `beidouSatelliteTypeReferenceAxisM`, `NavMessagePreference`, `navMessagePreferenceLabel`, `beidouSppSignalLabel`, `RinexNavFile.modernEphemerides` / `pushModernEphemeris` / `fromModernEphemerides`, `BroadcastEphemeris.empty` / `messagePreference` / `setMessagePreference` / `modernRecordCount` / `modernRecords` / `extendModernRecords` / `selectModernRecordAt` / `selectModernByIssueAt` / `singleFrequencyGroupDelayS`, and typed `MISSING_BROADCAST_GROUP_DELAY` / `RtklibSppError` (`"missingGroupDelay"`) error details.
- Expanded SPK segment evaluation (`spk`): `Spk` and `SpkKernels` now evaluate state vectors from NAIF SPK segment types 1, 5, 8, 9, 12, 13, 14, 15, 17, 18 (subtypes 0 and 1), and 19 (subtypes 0, 1, and 2) in both little- and big-endian DAF kernels.
- Expanded option surfaces across IONEX, emission media, positioning, PPP corrections, SP3 continuity, and numerical astrodynamics: optional trailing `heightM` on `Ionex.slantDelay`, `Ionex.slantDelayWithPolicy`, `ionexSlantDelay`, `ionexSlantDelayWithPolicy`, and `IonexSelection.slantDelay`, and `heightM` in each `IonexSlantRequest`; full `EmissionMediaOptions` (`EmissionMediaTroposphereOptions` with custom `met` and `mapping`, and `EmissionMediaIonosphereOptions` supporting `ionex` with `policy`, `klobuchar`, and `galileoNequickG`); `robust` and `qzssClock` on `DgnssSolveRequest` for `Sp3.dgnssSolve`; `minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM`, and nested `validation` (`SolutionValidationOptionsInput`) on `SppRequest` and `SppBatchOptions` (refused on policy-less `SppInputRequest` / `SppNoPolicyRequest` paths); offline clock-datum code biases via `PppCorrectionOptions.codeBias` (`PppCodeBiasOption`), `buildPppLookupWithCodeBias`, `buildPppLookupWithValidityAndCodeBias`, and `PppCorrectionLookup.fromCorrections` (`PppCorrectionLookupOptions.codeBiasEnabled` / `codeBias`); explicit maximum speed bounds via `Sp3SpeedBoundInput` on `Sp3.checkContinuity` / `Sp3.continuityVerdict` and `Sp3ContinuityOptions.explicitMaxSpeedMS` on `mergeSp3`; `method` and `integrationSelector` on `CovariancePropagationRequest` (`propagateCovariance`); `muKm3S2` and `integratorOptions` on `NumericalDecayRequest` (`estimateDecay`, `estimateDecayWithContext`, `estimateDecayWithSpaceWeather`, `estimateDecayWithSourceAndContext`); non-consuming `spaceWeather` (`SpaceWeatherSourceInput` / `OrbitFitSpaceWeatherInput`, supporting table, `{ table, policy }`, and fixed values) and `propagationContext` (`PropagationContext`) handles on `OrbitFitOptions`; and `SpaceWeatherSourceInput` / optional `policy` (`SpaceWeatherPolicyInput`) support across `OrbitParameterFitOptions` (`OrbitParameterFitInput.spaceWeather` and `setSpaceWeather`), `StatePropagator` (`StatePropagatorOptions.spaceWeather` and `setSpaceWeather`), and `propagateStateWithSpaceWeather`.
- `atmosphereDensity` takes the 3-hour magnetic history as an optional last argument `apArray`: seven Ap values as `SpaceWeatherTable.apArrayAt` and `SpaceWeatherTable.apHistoryAt` return them. With it NRLMSISE-00 follows the history instead of the daily `ap`; without it the model uses `ap` alone, as before. Values that are negative or not finite, or a count other than seven, throw an `Error` with `detail.field = "ap_array"`.
- Label functions for the new enums: `almanacFormatLabel`, `almanacHealthLabel`, `beidouSatelliteTypeLabel`, `broadcastSelectionPolicyLabel`, `bvlsStatusLabel`, `c04SeriesLabel`, `celestialPoleConventionLabel`, `dopplerEarthRotationLabel`, `eopFlagLabel`, `erpLodConventionLabel`, `erpOutOfRangePolicyLabel`, `erpUt1ConventionLabel`, `erpZonalTidePolicyLabel`, `finalsValueSourceLabel`, `finiteDiffScalingLabel`, `geoidInterpolationLabel`, `leapSecondFileFormatLabel`, `missingFieldPolicyLabel`, `modernNavMessageLabel`, `plateMotionModelLabel`, `sbasIonoVarianceModelLabel`, and `trustRegionSubproblemLabel`.
- New TypeScript declarations for arguments, results and error details: `SppRequestArgument`, `SppInputRequestArgument`, `DtedTileListEntryInput`, `PredictOptions`, `AppliedMediaCorrections`, `MediaPredictIonosphereOptions`, `ObservableMediaOptionsInput`, `MediaPredictOptionsInput`, `AlmanacSplitJd`, `AlmanacSplitJdInput`, `AlmanacSeasonKind`, `AlmanacMoonPhaseKind`, `AlmanacEclipseKind`, `SeasonEventJd`, `MoonPhaseEventJd`, `EclipseEventJd`, `GeodesicPolygonOptions`, `GeodesicPolygonResult`, `GeodesicPolygonWithHolesResult`, `GeodesicRingInput`, `HelmertRatesPlain`, `OriginRateBias`, `PlateRotationPole`, `TerrestrialDisplacementM`, `PlateVelocityEnu`, `TerrestrialState`, `IlsResult`, `LambdaSearchOptions`, `LambdaSearchErrorDetail`, `InterpolatedEopUtc`, `Iso8601ParseOptionsInput`, `Iso8601PrecisionInput`, `Iso8601FormatOptionsInput`, `Iso8601ErrorDetail`, `CdsEpochInput`, `CdsEpochValue`, `CdsSubmillisInput`, `CdsSubmillisValue`, `CucEpochInput`, `CucEpochValue`, `CucAgencyEpochInput`, `CcsdsCucPFieldInput`, `CcsdsCucPFieldDecodeResult`, `CcsdsTimeErrorDetail`, `NmeaParseOptions`, `NmeaChecksumState`, `NmeaTimeObject`, `NmeaTimeInput`, `NmeaCoordinateObject`, `NmeaGns`, `NmeaHdt`, `NmeaThs`, `NmeaRot`, `NmeaProprietarySentence`, `NmeaMessageBody`, `NmeaMessage`, `ParsedNmeaMessage`, `NmeaGnsWriteRequest`, `NmeaHdtWriteRequest`, `NmeaThsWriteRequest`, `NmeaRotWriteRequest`, `NmeaVtgWriteRequest`, `NmeaGstWriteRequest`, `NmeaProprietaryWriteRequest`, `NmeaErrorDetail`, `SbasPositionClock`, `RinexNavEpoch`, `RinexSystemTimeOffset`, `RinexEarthOrientation`, `ModernNavWeekTowInput`, `ModernNavWeekTow`, `KeplerianElementsInput`, `ClockPolynomialInput`, `BeidouCnavParametersInput`, `NavicL1ParametersInput`, `ModernNavParametersInput`, `BeidouCnavParametersValue`, `NavicL1ParametersValue`, `ModernNavParametersValue`, `ModernBroadcastRecordInput`, `TcaCatalogEntryInput`, `TcaWindowInput`, `TcaCatalogScreeningOptions`, `TcaCatalogHit`, `TcaCatalogSatelliteError`, `TcaCatalogStageCounts`, `TcaCatalogScreeningReport`, `ConjunctionErrorCause`, `TcaErrorDetail`, `UtcCivilInstantInput`, `ScaleInstantInput`, `GnssSystemLike`, `AlmanacParseOptions`, `AlmanacWriteOptions`, `GpsAlmanacHealth`, `QzssAlmanacHealth`, `AlmanacRecordFields`, `AlmanacRecordObject`, `AlmanacRecordInput`, `AlmanacState`, `AlmanacErrorDetail`, `BodyFixedFrameDescriptor`, `DafFileRecordInfo`, `NearestPointResult`, `BodyObserveOptionsInput`, `BodyTargetInput`, `BodyFrameErrorDetail`, `PckErrorDetail`, `BodyObserveErrorDetail`, `DopplerEarthRotationLike`, `SppDopplerObservation`, `DopplerVelocityOptions`, `ErpZonalTidePolicyLike`, `ErpOutOfRangePolicyLike`, `ErpEvalOptions`, `ErpCorrelations`, `ErpNutationOffset`, `IgsErpHeader`, `IgsErpRecord`, `ErpValue`, `ZonalTideCorrection`, `ErpErrorDetail`, `FleetExactPassOutcome`, `FleetExactPassValidatedOutcome`, `FleetLookAngleValidatedOutcome`, `GeoidReferenceFrameKind`, `GeoidReferenceFrame`, `GeoidReferenceFrameInput`, `GeoidVerticalDatumKind`, `GeoidVerticalDatum`, `GeoidVerticalDatumInput`, `GeoidReferenceData`, `GeoidReferenceInput`, `GeoidGridSpec`, `GeoidErrorDetail`, `GeoidLookupErrorDetail`, `HorizonEarthModelKind`, `HorizonStationKind`, `HorizonStationObject`, `HorizonStationInput`, `HorizonEarthModelInput`, `HorizonMaskOptions`, `HorizonLimitingPoint`, `UnknownHorizonReason`, `HorizonSectorStatus`, `HorizonSector`, `HorizonMaskErrorDetail`, `LeastSquaresStart`, `BvlsOptions`, `NnlsOptions`, `QpConstraintBlock`, `QpConstraint`, `LinearLeastSquaresErrorDetail`, `QpErrorDetail`, `MissingFieldPolicyLike`, `FinalsConversionOptions`, `C04ConversionOptions`, `Ut1Entry`, `LeapSecondEntry`, `LeapSecondTableSummary`, `Ut1CoverageSummary`, `ResolvedScalarValue`, `ResolvedPairValue`, `FinalsRow`, `C04Row`, `LeapSecondFileEntry`, `LeapSecondExpiresDate`, `LeapSecondExpirationStatus`, `EopFileErrorDetail`, `OpsMode`, `OrbitFitOptionsErrorDetail`, `SbasIonoVarianceModelLike`, `SbasIgpRecord`, `SbasUnavailableIgpRecord`, `SbasIonoGridPlain`, `TrustRegionSubproblemLike`, `FiniteDiffScalingLike`, `DiffStepInput`, and `LeastSquaresRequest`. `FdeRequest` also declares `epoch`, which is not read.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.7.0 and `trust-region-least-squares` 0.14.0 releases.
- Scenario results identify the engine as `4.7.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.7.0`.
- `allowedHosts()` includes the IERS, USNO, and IANA Earth-orientation archive hosts (`datacenter.iers.org`, `hpiers.obspm.fr`, `maia.usno.navy.mil`, `data.iana.org`).
- Eclipse penumbra and solar-radiation-pressure shadow fractions follow the core apparent-disc occultation fix.
- `rtklibMaxsat()` increases from `204` to `221` to include BeiDou PRNs C47–C63, expanding `RtklibRelpos` state and covariance vectors accordingly.
- TLE assumed-decimal decoding of `B*` and the second mean-motion derivative scales with portable `libm::pow(10.0, exp)`, changing exponent `-5` by 1 ULP across `Tle`, `Omm`, and `Sgp4Satellite`.
- Non-SGP4 ephemeris types (including type 4 / SGP4-XP) are refused by SGP4 element-set bridges and propagators (`Tle`, `Omm`, `Sgp4Satellite`, and `screenTcaCatalog`).
- Post-decay semi-major-axis rebounds are rejected by `Tle.propagateWithDecayLatch` as well as pass, visibility, coverage, and TCA screening.
- BeiDou ionosphere-free broadcast SPP (`solveSpp`, `solveBroadcast`, `solveWithFallback`, `solveSppSbas`, `solveSppWithSsrExactEpoch`, `Sp3.dgnssSolve`) accounts for the B3I broadcast clock datum (shifting positions, clocks, residuals, covariances, differential code corrections, and scenario fingerprints), retains the precise SP3 clock datum when SP3 clocks are used with broadcast context, and applies the 14 s GPST/BDT offset during exact-epoch BeiDou broadcast record selection in `BroadcastEphemeris`.
- Default LAMBDA iteration budget increases from `10_000` to `1_000_000` in `lambdaIlsSearch` and `RtklibRelpos`.
- Gravitational light deflection inside a deflecting body's apparent disk in `observe`, `observeSpkBody`, and almanac apparent-place reductions follows ERFA's bounded taper instead of diverging near centre.
- `TimeScales.fromUtc` keeps pre-1972 UTC rubber-second offsets separate from Julian-day seconds and orders `:60` labels strictly; `TimeTables` extends UT1 coverage into 1960–1971 when paired with a standard post-1972 leap-second table.
- RINEX unknown transmission-time sentinels (`.9999E+09`) return `undefined` from `BroadcastRecordJs.transmissionTimeSow`, `GlonassRecordJs.knownMessageFrameTimeS`, and `SbasRecordJs.knownMessageFrameTimeS`, and sort before known-transmission records during record selection and deduplication.
- `RtklibRelpos` masks caller-supplied `RelposObservation.lli` to the lower two loss-of-lock bits (`0x03`).
- `Sp3.fde` and `BroadcastEphemeris.fde` admit `DegenerateGeometryGdop` to leave-one-out exclusion, and `raimFdeDesign` computes its chi-square threshold with `chi2_isf`.
- Multi-satellite orbit determination (`fitSp3PreciseOrbits`, `fitSp3EcefPreciseOrbits`, `fitPreciseEphemerisSampleOrbits`, `fitPreciseEphemerisStateSampleOrbits`, and their `WithValidity` variants) deduplicates and sorts requested satellite IDs before fitting.
- Built-in and parsed `GeoidGrid` constructors (`fromEgm96Dac`, `fromProjEgm96Gtx`, `fromEgm2008Raster`, `fromEgm2008RasterWindow`, `egm96Grid`) attach their `GeoidReference` metadata (which participates in `GeoidGrid.equals`), `GeoidGrid` constructor and parse failures throw typed `GeoidError`, and `SatelliteMetadata.parse` / `parseSatMetadata` reject trailing non-space text on `%ENDSNX`.
- `Sp3.dgnssCorrections`, `dgnssApply`, and `Sp3.dgnssSolve` reject duplicate base observations or correction entries targeting the same satellite (including distinct spellings such as `"G05"` and `"G5"`) with `PositioningError` (`DGNSS_INVALID_INPUT`) regardless of input order instead of keeping the last entry.
- `BroadcastEphemeris.fde` places broadcast satellites and selects broadcast records at `tRxJ2000S` (retaining `tRxSecondOfDayS`'s finer sub-second fraction when consistent with `tRxJ2000S`, matching `solveBroadcast` and `solveSppWithPlacementPseudoranges`), so leaving `tRxSecondOfDayS` at `0.0` only affects atmospheric arguments.
- `BroadcastGroupDelaysJs.beidouCodeDelayM` and `ModernBroadcastRecord.beidouCodeDelayM` reject CNAV-only signals on legacy records and non-finite or overflowing metre conversions with typed `MISSING_BROADCAST_GROUP_DELAY` errors instead of returning `NaN` or infinity.
- `RinexNavFile` (`parseRinexNavFile`) and `BroadcastEphemeris` (`parseRinexNav` / `loadRinexNav`) retain RINEX 4 BeiDou CNAV-1/2/3 and NavIC L1 records alongside legacy records; legacy selection remains the default (`NavMessagePreference.PreferLegacy`) unless `NavMessagePreference.PreferModern` or a modern BeiDou signal (`B1cData`, `B1cPilot`, `B2aData`, `B2aPilot`, `B2bI`) is requested.
- `cwStm` and `cwPropagate` return the doubles nearest to the exact values of the closed-form Hill / Clohessy-Wiltshire solution. Across tested LEO to GEO orbits over one second to one year, `cwStm` changes by up to `7e-13` relative in matrix norm (up to `5e-8` on non-root entries) and `cwPropagate` by up to `2e-11` relative in position norm and `4e-12` in velocity norm, with larger relative changes at sub-second steps, near trigonometric roots, on near-zero components and at rendezvous arrival. At zero elapsed time `cwPropagate` returns the exact input state, and extreme-scale states whose propagated coordinates overflow binary64 now throw an error.
- Site-wise VMF1 mapping factors (`tropoMappingFactors`, `Sp3.emissionMediaBatch`, `Sp3.emissionMediaBatchIonex`, and PPP troposphere paths with VMF1) return the exact value of the published VMF1 equations (Böhm, Werl, and Schuh 2006; IERS Conventions 2010) for the given inputs, rounded once. For `ah` up to `0.0014`, `aw` up to `0.0012`, elevations from 3° to 90° and years 1 to 9999, hydrostatic factors change by up to `6e-10` relative (`9e-9` absolute) and wet factors by up to `2e-9` relative (`3e-8` absolute). Coefficients near the end of the binary64 range give the finite value instead of `0`.
- `shapiroWilk` returns the exact values of the published equations (Shapiro and Wilk 1965 for three values; Royston 1992 for more) for the given sample, each rounded once. For ordinary residual samples of size 3 to 6000, `w` changes by up to `7e-9` relative and `pValue` by up to `3e-6` relative. Scaling a sample by a power of two, reversing it or changing its sign does not change a bit. A sample of three with two equal values gives exactly `w = 0.75` and `pValue = 0`.
- `evaluateRtcmSsrVtec` returns the exact value of the equations of IGS SSR Format Version 1.00, section 4.5.1, for the given inputs, rounded once: pierce point, sun-fixed longitude, mapping factor, VTEC and STEC of each layer, total STEC, pseudorange delay and phase advance. Whether the satellite is above the horizon and a layer above the receiver is decided on exact values too. In 570,000 random cases with receivers on the ground, satellites above 5° of elevation, pierce points up to 85° of latitude and one layer of degree 4 to 16, 99.9 % of the angles change by less than `2e-13` rad. With coefficients other than `C_00` up to 5 TECU, 99.9 % of the changes are below `4e-10` TECU for VTEC, `7e-10` TECU for STEC and `2e-10` m for the delay; with coefficients up to the end of their range, below `1e-8` TECU, `3e-8` TECU and `5e-9` m. Single cases change by up to `1e-10` rad, `4e-7` TECU and `1e-7` m, and more next to the poles, the horizon or a layer. A sun-fixed longitude just below a full turn is returned as `2*pi` where that is the nearest double. With positive STEC, a frequency whose square overflows while the delay underflows to zero now gives a delay of `+0` m and a phase advance of `-0` m instead of an error.
- `nequickGStecTecu`, `nequickGDelayM`, and positioning calls using Galileo NeQuick-G via `galileoNequick` or `galileoIonosphere: "nequickG"` (`Sp3.solveSpp`, `Sp3.solveSppBatch`, `Sp3.solveSppWithDopplerVelocity`, `Sp3.solveStatic`, `Sp3.fde`, `Sp3.sppRobustFdeDriver`, `BroadcastEphemeris.solveBroadcast`, `BroadcastEphemeris.fde`, `solveWithFallback`, `solveWithExactEpoch`, `solveSppWithSsrExactEpoch`, `solveSppSbas`, `solveSppFromRinexObs`, and `solveStatic`) follow the European Commission Galileo OS SIS ICD (Issue 1.2, September 2016) with an orthonormal half-angle ray frame and modulo-360° longitude reduction, fixing wrong delays for a receiver at a pole (shifting polar slant TEC by up to `500` TECU, or `80` m on E1) and are now the exact value of the published equations for the given inputs, rounded once, by default. Across 12,000 rays from ground receivers to navigation satellites, slant TEC changes by up to `4e-7` TECU, and 99% of them by less than `7e-12` TECU (`2e-12` m). An exact ray takes about 1.5 ms in Node.js on an Apple M4 Max core; `nequickGArithmetic: "fast"` takes about 0.3 ms. A solve blocks its thread for all its rays: with 39 satellites, 8 of them Galileo, one epoch takes about 42 ms (4.6.0: 8 ms, `"fast"`: 8 ms), a robust solve 1.7 s (0.7 s, 0.3 s), and a static solve of two epochs 51 s (39 s, 16 s). Large finite longitudes and unobstructed high-altitude limb rays are now accepted, and near-surface chords dipping below the reference sphere are refused, as is a ray from height 0 to a satellite that is below the horizon only by rounding.
- `atmosphereDensity`, `DragForce`, `estimateDecay`, `estimateDecayWithContext`, `estimateDecayWithSpaceWeather`, `estimateDecayWithSourceAndContext`, and drag-bearing propagation and orbit-fit paths equal the NRL Fortran source of NRLMSISE-00 (Picone et al. 2002; Hedin 1987), compiled in double precision, bit for bit. At exactly 200 km helium now gets its turbopause and chemistry correction, which changes helium by up to `2e-2` and total mass density by up to `2e-6` relative. At other altitudes the model keeps its bits for a given local solar time. The local solar time that `atmosphereDensity` derives, and drag at epochs without a split TT, change densities by up to `3e-14` relative, and by up to `1e-7` right at local midnight.
- `atmosphereDensity` now refuses `doy` outside `1..=366` and `latDeg` outside `[-90, 90]` with a structured `Error` (`detail.kind = "outOfDomain"`). Every finite result is returned, a negative density included: below 62.5 km, inputs with an `ap` above about 590 that were refused now give a result.
- `atmosphereDensity` refuses a `year` or `doy` that is not an integer with the same `Error` (`detail.kind = "outOfDomain"` for a fraction, `"nonFiniteInput"` for `NaN` or infinity). 4.6.0 dropped the fraction, so `doy = 1.5` gave the density of day 1.
- The orbit fits (`fitSp3PreciseOrbit`, `fitSp3EcefPreciseOrbit`, `fitPreciseEphemerisSampleOrbit`, `fitPreciseEphemerisStateSampleOrbit`, and their multi-satellite, `fitAll`, `WithInitialState`, and `WithValidity` forms) and `sp3OrbitEvents` (`gapFit.fit`) refuse a `geometryThresholds` `condCutoff` or `gdopCutoff` that is not finite and positive with `RangeError`, and unknown names in `geometryThresholds` with `TypeError`. 4.6.0 accepted such cutoffs and ignored unknown names.
- **Protection levels could be too small.** With several constellations, or with very uneven fault probabilities, `araim`, `araimWithAlgorithm` and `araimDetailed` (`AraimAlgorithm.Conservative` and `AraimAlgorithm.MaastAutomatic`) left out fault modes that the EU-US Working Group C Reference ADD v3.1 keeps. The integrity risk at the returned levels was then larger than the allocation, by up to 3 % in the cases measured, the vertical level up to `2` m and the horizontal level up to `0.3` m too small. These modes are now kept. In the other cases measured the levels were up to `0.05` m larger than needed and are now tight. The effective monitor threshold changes by up to `0.2` m, and `pUnmonitored` counts the modes that the second pass leaves out.
- **ARAIM could use a set of satellites that gives no position.** When the satellites that remain without one fault mode all lie on one cone, for example at one elevation, they do not determine a position. Rounding decided whether `araim`, `araimWithAlgorithm` and `araimDetailed` noticed this. With seven satellites, six of them at the same elevation, they returned a horizontal level of 18.4 m and a vertical level of 27.5 m with `available` true, although no level exists. The result now has `available` false and infinite levels. A fault mode is `monitorable` when the line-of-sight components of the remaining satellites, taken per receiver clock, differ from their mean by more than `2^-46` (root sum of squares) along every direction. The test uses the exact numbers for the given doubles, so rounding, satellite order and weights do not matter. Levels for satellites close to one cone were too small as well.
- ARAIM results are exact for the given doubles and rounded once. With `Conservative` and `MaastAutomatic`, `vplM` is the smallest double at which the integrity equation holds, and `hplM` is the exact root of the sum of squares of both horizontal levels, rounded up. All other numbers, the levels of `AddFirstPass` and the priors of `araimFaultModes` included, are rounded to the nearest double. Budgets that the unmonitored probability or the fault priors almost use up keep full accuracy; their levels could be too small. No result depends on the order of the satellites, which changes `AddFirstPass` levels by less than `0.0001` m when fault modes are equally likely. Where the level of an axis is the point at which the tail of a fault mode jumps from 1 to 1/2, the mode counts 1/2 in the second pass; a mode whose tails add up to exactly 1 is removed.
- The time of an ARAIM solution grows with the number of fault modes. In Node.js on an Apple M4 core it is about 0.2 ms for ten satellites (4.6.0: the same), 2 ms for thirty with 91 fault modes (1.8 ms), 0.2 s for 5,900 (0.1 s) and 5 s for 149,000 (1.5 s for the 47,600 that 4.6.0 kept for this input). Levels that lie exactly at the jump of a fault mode and symmetric skies take up to some tens of milliseconds more, and line-of-sight components or nominal biases that are not zero but below `1e-120` up to about a second. A list of fault modes that no memory can be reserved for throws with `detail.kind` `"numericalFailure"`.
- ARAIM accepts and refuses other inputs than before. `araim`, `araimWithAlgorithm` and `araimDetailed` accept a zero `pfaVert` or `pfaHor` when no fault modes are monitored, and refuse `phmiVert` and `phmiHor` that are both zero with `invalidAllocation`. `araimFaultModes` refuses a `pThresholdUnmonitored` that is negative, at least 1 or not finite with `invalidAllocation`. Range sigmas outside `[1e-30, 1e30]` m, sigma ratios above `1e15`, nominal biases above `1e30` m, and nonzero probabilities or allocations below `1e-100` are refused with `invalidIsm` or `invalidAllocation`.
- `reliabilityAraim` enforces only the `[1e-30, 1e30]` m effective integrity and accuracy range-sigma limits (with accuracy at most integrity, positive finite `elevationRad`, and finite positive combined variances when effective sigmas are omitted) and attaches structured `AraimErrorDetail` (`detail.kind` `"invalidIsm"`, `"invalidAllocation"`, `"insufficientGeometry"`).
- The anomaly conversions (`solveKepler`, `meanToEccentric`, `meanToTrue`, `eccentricToMean`, `eccentricToTrue`, `trueToEccentric`, `trueToMean`) and `propagateKepler` return the double nearest to the exact result. Realistic results of `solveKepler` and `meanToEccentric` change by up to `2e-10` rad for ellipses and `2e-7` relative for open orbits, those of the other conversions by up to `3e-14` rad (`6e-15` relative for open orbits), and those of `propagateKepler` by up to `2e-13` rad. `iterations` of `solveKepler` is the count to convergence, zero for parabolic and circular orbits. The count can differ from before, and an eccentricity above zero and up to `1e-10`, which gave 0, now has one. `trueToEccentric`, `trueToMean`, `propagateKepler` and `coe2eq` take every open-orbit true anomaly up to the last double short of the asymptote and give the exact value rounded once. 4.6.0 lost digits there (`2e-7` relative in the mean anomaly at `1e-10` rad from the asymptote of an orbit with an eccentricity of 1.5) and refused the last few doubles. At or beyond the asymptote the error stays `beyondAsymptote`; the double nearest to `pi` counts as the asymptote of a parabola.
- `rv2coe` and `coe2rv` return the double nearest to the exact result for every element and component, near-circular, near-equatorial and near-parabolic orbits included. For realistic orbits `rv2coe` changes by up to `2e-8` rad in angles, `3e-14` relative in the semi-major axis and `2e-15` in `p`, and `coe2rv` by up to `4e-15` relative in position and `6e-16` in velocity. `meanMotionFromState` changes in the last bits.
- `rv2coe` returns an infinite `a` only for an orbital energy of exactly zero. 4.6.0 returned it for every energy within `1e-10` km^2/s^2 of zero. Every other state keeps a finite `a`, nearly rectilinear orbits with an eccentricity next to 1 included.
- The equinoctial conversions (`rv2eq`, `eq2rv`, `rv2mee`, `mee2rv`, `coe2eq`, `eq2coe`, `coe2mee`, `mee2coe`) return the double nearest to the exact result for every element and component. For realistic orbits `rv2mee` and `rv2eq` change by up to `6e-10` rad in longitudes, `3e-14` relative in `a`, `2e-15` in `p`, `3e-10` in eccentricity components and `7e-9` in inclination components, `eq2rv` and `mee2rv` by up to `2e-10` relative in position and velocity, and the conversions between element sets by up to `2e-10` rad in angles and `7e-15` relative in `p` and `a`. `eq2coe` derives `arglat` and `truelon` of circular orbits from the true longitude, and `lambda` of a hyperbolic orbit from `rv2eq` and `coe2eq` is `atan2(h, k)` plus the hyperbolic mean anomaly. 4.6.0 used `argp + raan` (prograde), `argp - raan` (retrograde) or `lonper` (equatorial) in place of `atan2(h, k)`, so `lambda` changes by one or two whole turns whenever that angle lies outside `(-pi, pi]`. All eight conversions refuse the inclination pole of the retrograde factor with `retrogradePole` within `1e-10` rad of it, where 4.6.0 refused it within `1e-8` rad.
- The two-body conversions accept some inputs that 4.6.0 refused:
  - `rv2coe`, `rv2eq`, `rv2mee` and `meanMotionFromState` accept positions from `1e-9` km (4.6.0: `1e-8` km) and an angular momentum below `1e-8` km^2/s, as long as position and velocity are not on one line.
  - `rv2eq` and `rv2mee` accept states for which 4.6.0 lost `a` or `raan` to rounding and refused the result as not finite.
  - `rv2eq`, `coe2eq`, `trueToEccentric`, `trueToMean` and `propagateKepler` accept open orbits next to the asymptote that 4.6.0 refused with `beyondAsymptote`.
  - `propagateKepler` accepts circular and equatorial element sets with the orbit type `ellipticalInclined`, and circular ones with `ellipticalEquatorial`.
  - `meanMotionFromState` accepts ellipses with an orbital energy within `1e-10` km^2/s^2 of zero.
  - `coe2mee` no longer reads `a`.
- The two-body conversions refuse some inputs that 4.6.0 accepted:
  - `coe2rv`, `coe2eq` and `coe2mee` refuse a circular orbit type with an eccentricity of `1e-10` or more, `coe2rv` with `degenerateOrbit` and the others with `inconsistentElements`.
  - `coe2rv` and `coe2mee` refuse a negative eccentricity, `coe2rv` with `degenerateOrbit` and `coe2mee` with `negativeEccentricity`. `coe2eq` refused it already, and now does for circular orbit types too.
  - `coe2eq` and `coe2mee` refuse an inclination that does not fit the orbit type or lies outside `[0, pi]`, and `propagateKepler` one that lies `1e-10` rad or more outside `[0, pi]`, with `inconsistentElements`. `coe2eq` refuses an `a` whose sign does not fit the eccentricity with the same error.
  - `coe2mee` and `mee2coe` refuse open orbits at or beyond the asymptote, where `1 + e cos(nu) <= 0`, `coe2mee` with `beyondAsymptote` and `mee2coe` with `degenerateOrbit`. `coe2rv` and `mee2rv` refuse them with `degenerateOrbit`, and with them orbits short of it with `1 + e cos(nu)` below `5e-31`, which are parabolas within `1e-15` rad of the asymptote. 4.6.0 returned `NaN` for these.
- `iodGibbs`, `iodHerrickGibbs` and `iodGaussAngles` return the doubles nearest to the exact values of the published Gibbs, Herrick-Gibbs and Gauss formulas for the given inputs. On arcs of 20 seconds to 50 minutes between Earth orbits of 6,600 to 50,000 km, velocities change by `6e-14` relative in the median for `iodGibbs`, `8e-15` for `iodHerrickGibbs` and `3e-11` for `iodGaussAngles`, whose positions change by `3e-13`. Short arcs change more, because the earlier results lost digits there. The 5 degree limit of `iodGibbs` and `iodHerrickGibbs` and the limit of the line-of-sight determinant are decided on exact values, so an input within rounding of a limit can change between accepted and refused. Directions count as collinear below `1e-15` rad, where 4.6.0 refused a cross product shorter than `1e-10` km^2, and `iodGaussAngles` refuses a line-of-sight determinant below `1e-11` of the largest cross product, where 4.6.0 refused one below `1e-10`. `iodGaussAngles` now accepts orbits beyond the geostationary altitude and epochs in any order. `iodGibbs` refuses collinear pairs on the same side and positions that no conic section joins (`orbit_not_possible`).
- `lambertBattin` returns the exact solution: every velocity component is the exact value for the given inputs, rounded once, for all revolution counts, both energy branches, both directions and 180-degree transfers. On random transfers between radii of 6,600 and 45,000 km, velocities change by up to 4 % without revolutions (`2e-5` relative in the median) and by up to `3e-8` relative with one to five. Fast hyperbolic transfers, which 4.6.0 could get entirely wrong, change by more. Next to the least time for a revolution count, some transfers that were refused are now solved, and some that do not exist are now refused. A finite `v1` is checked only for a 180-degree transfer, the only one that uses it.
- The two-body conversions, initial orbit determination and `lambertBattin` refuse inputs far beyond any orbit with their existing errors, for example lengths outside `[1e-9, 1e15]` km or angles above `1e9` rad, and position and velocity on one line. Components below `1e-20` of their vector count as zero. The documentation of each call gives its range.
- `fitTle` starts from the new equinoctial conversion, so it can stop at another iterate of the same fit. In a test fit of a 6-minute arc, which does not determine `bstar`, `bstar` changes from `1.4e-6` to `2.0e-5` and the fitted position by 3 cm, at the same cost to within `4e-5` relative.
- The precise-orbit fits (`fitSp3*`, `fitAllSp3*`, `fitPreciseEphemeris*`) without an initial state start from the new Herrick-Gibbs estimate, so their results can change in the last digits.
- The pass searches (`findPasses`, `findExactPasses`, and their `WithValidity` forms) refuse a request of more than `1e8` sampling steps, a century at one step a minute, with the reason `too many samples` in `detail.cause.reason`. `detail.cause.field` names the cause, such as `coarse_step_seconds` (the argument `stepSeconds`), `elevation_mask_deg`, `mean_motion_rev_per_day` or `end_time`. For such requests 4.6.0 overflowed, ran for a very long time or ran without end. The batch forms and the `Outcomes` calls of `Constellation` carry the error with its satellite. `Constellation.passes` and `Constellation.exactPasses` leave out a satellite whose search fails, as in 4.6.0, so they return an empty list when every search is too long.
- `solveWithExactEpoch`, `solveSppWithSsrExactEpoch`, `solveWithFallback`, `solveSppSbas`, `Sp3.solveSppWithDopplerVelocity`, `nequickGStecTecu` and `nequickGDelayM` declare the types of their arguments instead of `any`. Nothing changes at run time. TypeScript no longer compiles a call with an object literal that has a key unknown to the type, with a `Record<string, unknown>`, or with an unannotated variable in which it widened a string or a pair, such as `troposphereModel: "rtklib"` or `glonassChannels: [[1, 1]]`. An annotation fixes such a variable: `const request: SppRequest = { ...row, troposphereModel: "rtklib" }`. Vectors such as `initialGuess` may be `number[]` in the five solves, which check the length.
- The orbit fits refuse estimator options out of range, such as `positionScaleM: 0` in `NormalizedQrOptions`, with the message `Cartesian batch fit options` instead of `Cartesian batch fit parameters or measurements`. The `kind` fields of the error are unchanged.
- `leastSquares` and `leastSquaresDropOne` throw a `TypeError` for a request with both `xScale` and `xScaleValues`. 4.6.0 accepted it, used `xScaleValues` and ignored `xScale`.
- `BroadcastEphemeris.skipped` also lists damaged BeiDou CNAV and NavIC L1 frames, which 4.6.0 did not read.
- Broadcast, SBAS and SSR corrected solves measure a transmission time that lies more than a week from the reference epoch of the selected record by the full time difference, with one week crossover. 4.6.0 reduced times in seconds to the week. The clock polynomial is therefore extrapolated over whole weeks, and a satellite whose position or clock is then not finite has no state. Times within a week keep their results.
- With the `C/N0` variance model `pseudorangeVariance` and `weightVector` can change in the last bit. Angles and attitudes from `betaAngle`, `betaAngleFromState`, the GNSS attitude and the eclipse-season calls can change in the last bits: the largest error found in a beta angle falls from `8.4e-15` to `5.7e-16` rad, and yaw and body axes inside turns move by up to `3e-14`.

### Fixed

- `Ionex.slantDelaysBatchResults`, `ionexSlantDelayResults`, `Ionex.slantDelay`, `Ionex.slantDelayWithPolicy`, `ionexSlantDelay`, `ionexSlantDelayWithPolicy`, and `IonexSelection.slantDelay` accept optional receiver `heightM` (defaulting to `0` when omitted so existing calls keep their exact results) and pass it through to the engine's receiver geodetic height.
- `propagateCovariance` dispatches Dormand–Prince 5(4) when `integrator` is `"dp54"` (or omitted without `method` / `integrationSelector`) so caller-supplied `relTol` and `initialStepS` take effect instead of being ignored by automatic Dormand–Prince 8(5,3) dispatch. On a 7,000 km circular two-body arc over 600 s, default-tolerance outputs shift by ~4.36 µm (`4.36e-9 km`) in position and ~2.49e-11 km² in covariance (and by ~1.41 km / ~3.43e-6 km² when coarse `relTol = 1e-3`, `initialStepS = 100 s` tolerances are supplied); pass `method: IntegrationMethod.DormandPrince853` or `integrationSelector: IntegrationSelector.Automatic` to request DP8(5,3).
- `estimateDecay`, `estimateDecayWithContext`, `estimateDecayWithSpaceWeather`, and `estimateDecayWithSourceAndContext` dispatch Dormand–Prince 5(4) when `integrator: "dp54"` is explicitly requested (shifting decay time by ~8.94e-7 s to ~4.47e-6 s and final position by ~7.0 mm to ~35.1 mm on a ~509 s LEO reentry arc depending on `relTol` / `initialStepS`), while omitting `integrator` retains the engine's automatic DP8(5,3) selection and preserves 4.6.0 decay outputs bit-for-bit.
- `tropoSlantDelay` validates receiver coordinates and the split Julian date before returning `0` at or below the horizon, instead of silently returning `0` for invalid coordinates or non-finite epochs when `elevationDeg < 0`.
- `solveSppWithPlacementPseudoranges` (`SppPlacementOptions`) refuses duplicate satellites (including distinct-spelling aliases such as `"G08"` and `"G8"`) in both pair arrays and object maps with a `TypeError` instead of silently overwriting earlier entries.
- `PppCorrectionLookup.fromCorrections`, `buildPppLookup`, `buildPppLookupWithValidity`, `pppCorrections`, and `pppCorrectionsWithCodeBias` preserve `codeBiasEnabled` when code biases are configured, fall back to `BiasSet` clock-reference observables when `CodeBiasOptions.clockReference` is omitted, and reject unknown or conflicting option keys with `TypeError`.
- `SppRequest` and `SppBatchOptions` reject duplicate validation bounds supplied both at top level and inside `validation` (`maxPdop`, `maxGdop`, `minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM`) with `TypeError` instead of ignoring the nested value.
- `SbasIonoGrid` serialization (`SbasCorrectionStore.ionoGrid()`, `SbasIonoGrid.igps`, `SbasIonoGrid.toPlain()`) preserves each grid point's `t0J2000S` reference time and the grid's `varianceModel`, and `SppRequest.sbasIono` / `FdeRequest.sbasIono` accept a live `SbasIonoGrid` handle directly without losing band tables or `unavailableIgps` (refusing plain objects with non-empty `unavailableIgps`); non-finite IGP fields are rejected with `RangeError`, and `SbasIonoGrid.slantDelayM` / `SbasCorrectionStore.ionoSlantDelayM` return `undefined` instead of non-finite values when frequency scaling or obliquity overflows.
- Split-Julian-date inputs whose day fraction passes `1.0` (such as `TimeScales.ttJdSplit` / `tdbJdSplit` and `Instant.ttJdSplit` / `tdbJdSplit` during 11:58:51–11:59:22 UTC) carry whole days cleanly instead of failing validation.
- `findTcaCandidates`, `findTcaConjunctions`, `screenTcaCandidates`, and `screenTcaConjunctions` now convert Unix-microsecond window endpoints to split Julian dates using exact integer day/remainder splitting instead of a single `f64` sum, preserving full microsecond precision (changing outputs on non-dyadic Unix-microsecond timestamps where the previous sum lost up to ~40 µs).
- The `GeoidGrid` constructor, `GeoidGrid.fromEgm2008Raster`, `GeoidGrid.fromEgm2008RasterWindow`, `leastSquares`, and `leastSquaresDropOne` now reject `NaN`, infinite, fractional, negative, and out-of-range integer or enum parameters with `RangeError`; `leastSquares` and `leastSquaresDropOne` also reject unknown keys and cross-mode keys.
- `sp3OrbitEvents` (`gapFit.fit`) preserves the engine's `earthPhaseA` default force model when `forceModel` and `muKm3S2` are omitted, accepts every `OrbitFitOptions` field (including `GeometryQualityThresholds` handles), and refuses unknown keys on `gapFit.fit` and its nested option objects with `TypeError` (`integratorOptions.denseOutput` is accepted and ignored, as in the orbit fits). Across `sp3OrbitEvents`, `OrbitFitOptions`, `OrbitParameterFitOptions`, and `NormalizedQrOptions`, wrong option types throw clean `TypeError` messages, out-of-range integer parameters throw `RangeError`, and invalid `drag` or `forceModel` domain values attach structured `PropagationErrorDetail` (`detail.family = "propagation"`).
- `sp3OrbitEvents` throws `SatelliteEventError` with `detail.kind = "GAP_FIT_OPTIONS"`, and the refusal of the orbit fit as `detail.cause`, when no samples can be fitted with `gapFit.fit`, with or without a gap in the series: for example space weather without drag, a tide force without a body-fixed frame provider, or a provider whose UT1 validity differs from `gapFit.validity`. Before, every gap was listed as `UntestedReason.FitFailed` and a maneuver in it stayed unseen. A fit that fails on the samples of one gap is still listed for that gap.
- `BiasSet` J2000-second epoch lookups (`codeOsbSeconds`, `phaseOsbCycles`, `codeDsbSeconds`, `codeBiasModelM`) carry split Julian dates across whole-day boundaries for sub-epsilon negative J2000 seconds instead of failing with `TimeModelError`.
- Engine numerical and edge-case fixes inherited from the engine update: `Sp3.dgnssSolve` rejects solutions whose doubled differential covariance or baseline vector overflows `f64` and computes baseline length via nested `hypot` for subnormal or overflowing squared norms; `sppInputsFromRinexObs` carries converted receive-time civil labels whose exact second reaches `60.0` onto the start of the next minute instead of throwing `UNDEFINED_RECEIVE_TIME`; `sppInputsFromRtcmMsm` falls back to the next preferred signal code when a higher-priority cell carries an invalid or missing pseudorange; SPP residual RMS scales by a power of two for subnormal sums of squares; `smoothCode` retains raw band-1 `(phi1Cycles, f1Hz)` and evaluates `L - L_prev` in exact rational arithmetic on overflow to recover finite Hatch-smoothed code; `closedFormInitialGuess`, `chanHoInitialGuess`, and `locateSource` scale ToA/TDOA residual sums by a power of two when `sse / count` is non-normal and use overflow-safe travel times for extreme opposite-sign sensor coordinates; `Spk` Type 21 evaluation recovers exact finite states in rational arithmetic when binary64 intermediates overflow; `TimeScales.fromScale` accepts valid year-`0000` TAI/TT/TDB labels and evaluates pre-1972 TAI-to-UTC lookups on split dates (eliminating +50 ms and +100 ms TT jumps near the 1961-08-01 and 1968-02-01 negative UTC steps); `TimeTables` UT1 coverage handles empty leap-second or unsorted UT1 tables without panicking; `EarthOrientation` resolves split Julian dates within 0.5 ULP of `60.0` s before a positive leap second to `23:59:60.0` UTC; `RtklibEpoch` whole-and-fraction conversion avoids unbounded loops on large opposite-sign split Julian dates; and `ionexSlantDelay` / `ionexSlantDelayWithPolicy` (converting `epochJ2000S` inputs to split Julian dates) now convert split-JD instants through exact split seconds rather than collapsing through a single binary64 J2000 second.
- `leastSquares` and `leastSquaresDropOne` return finite numbers only. With the `linear` loss, residuals whose squares overflow on the way are taken in a larger unit. A solve that ends because a number is beyond the double range throws an `Error` whose message names it: the cost, the gradient, the sum of the squares of the parameters or of a step (as they are or divided by the scale), or another number inside a step. Residuals or parameters above about `1e154` have squares beyond the range, and a solve that starts there can be refused although its minimum is in range. Higher powers inside a step can leave the range earlier, for instance for a residual of `1e70` with a start at `1e-100`. Scale such a problem. 4.6.0 returned a cost of `Infinity` or threw.
- `raim`, `raimForSolution` and `raimFdeDesign` throw when a normalized residual, state correction, covariance or test statistic of the result is not finite, instead of returning infinity or `NaN`. An outlier whose square is above the double range is still excluded.
- `solidEarthTide` throws when a Sun or Moon position close to the geocenter gives a displacement beyond the double range, instead of returning `NaN`.
- `j2000SecondsToCivil` returns the proleptic Gregorian date for every 64-bit integer. Dates before March of the year -4900 were wrong.
- `locateSource` throws `RangeError` for a solution whose cost, optimality, condition number or GDOP is beyond the double range, which can happen with residuals above about `1e154` s. 4.6.0 returned an infinite value, or threw that the initializer is singular. Many such inputs still throw an `Error` that the initializer is singular.
- `periodicityStrength` takes memory only for the phase bins that hold samples. 4.6.0 allocated every bin of a period, so a period of very many sample intervals stopped the module. Where a sum, median, spread or residual of samples near the largest double is beyond the double range, the whole score is computed with 53 bits and an unbounded exponent range; 4.6.0 could return `NaN`, a wrong score or an error there. All other scores are unchanged.
- `siderealFilter` throws an `Error` for a period with more phase bins than memory can be allocated for, where 4.6.0 stopped the module. The mean of samples whose sum is beyond the double range is the exact mean rounded once. `"robustMad"` rejects outliers, and `"ewma"` forms its template, also where a difference of two samples is beyond that range. A series with a filtered sample beyond it throws. 4.6.0 returned infinite, `NaN` or, with `"robustMad"`, wrong finite values in such cases.
- `madSpread` gives the spread of samples of about `1e307` and more also where a sum or a deviation is beyond the double range, and throws for a spread that is itself beyond it. 4.6.0 could return `Infinity` in these cases. `ewmaUpdate` and `ewmaUpdatePowerOfTwo` give the exact update rounded once where the difference of their arguments is beyond the range, where 4.6.0 returned an infinite or `NaN` value.
- `SbasIonoGrid` and `sbasIono` requests reduce grid longitudes of many turns in one step. 4.6.0 took off one turn at a time and did not return for a grid point at a longitude such as `1e160` degrees. A delay or a variance within the double range is returned also where a squared frequency ratio or a sum is beyond it, such as a zero delay at `4e-148` Hz.
- `GeoidGrid.undulationRad`, `undulationsRad`, the height conversions and the module functions that use them reduce a longitude of `2^55` rad (about `3.6e16`) or more in magnitude, where neighboring doubles are more than a turn apart, as the exact value of the number given. 4.6.0 read an unrelated meridian there, and a regional grid gave `NaN` above about `3e306` rad.
- The pass searches with a positive time tolerance no longer refuse some searches of more than a million steps whose step is not a whole number of seconds, such as `0.7` s over 9 days.
- `encodeCrinex`, `newestPublishedProduct` and the two-line element readers read or refuse text with characters of more than one byte. Some such text stopped the module with a `RuntimeError`.

## [4.6.0] - 2026-12-19

### Added

- Optional-clock ephemeris reads following core `EphemerisSource::try_position_optional_clock_selected_at_j2000_s`: `positionOptionalClockSelectedAtJ2000S` on `Sp3`, `PreciseInterpolantArtifact`, `PreciseEphemerisSampleSource`, `PreciseEphemerisInterpolant`, `Sp3Selection`, `BroadcastEphemeris`, `SsrCorrectedEphemeris`, `SbasCorrectedEphemeris`, `RinexSppSource`, and `EphemerisSource`, plus `SbasCorrectedEphemeris` and `EphemerisSource` polymorphic source handles.
- Facade additions across `tolerances`, `frame`, `integrity`, `has`, and `orbit_determination`:
  - All 15 `tolerances` constants (`PIVOT_EPSILON`, `FREQUENCY_MATCH_EPS_HZ`, `FREQUENCY_DENOMINATOR_EPS_HZ`, `WHOLE_SECOND_EPS_S`, `ECCENTRICITY_ZERO_EPS`, `VECTOR_NORM_ZERO_EPS`, `YAW_SINGULARITY_EPS_RAD`, `GLONASS_TIME_EPS_S`, `DOPPLER_GRID_EDGE_EPS_HZ`, `SBAS_IGP_COORD_EPS_DEG`, `PPP_FREQUENCY_REL_EPS`, `PPP_FREQUENCY_ABS_EPS_HZ`, `LAMBDA_REDUCTION_EPS`, `REDUCED_ORBIT_SOLVER_TOL`, `REDUCED_ORBIT_KEPLER_STEP_EPS_RAD`).
  - Geocentric frame basis helpers and typed ITRF values: `geocentricUp`, `geocentricEast`, `geocentricNeuBasis`, `ItrfPositionM`, `ItrfVelocityMS`, `geodeticToItrf`, and `itrfToGeodetic`.
  - Integrity distribution and 2×2 error-ellipse helpers: `errorEllipse2x2`, `errorEllipse2x2Unit`, `metricSigma`, `metricCross`, `erfcInv`, `normalQ`, `normalQInv`, and typed `IntegrityError` details.
  - Galileo HAS MT1 codec and SSR ingestion: sentinels (`HAS_ORBIT_RADIAL_INVALID`, `HAS_ORBIT_ALONG_CROSS_INVALID`, `HAS_CLOCK_INVALID`, `HAS_CLOCK_DO_NOT_USE`, `HAS_CODE_BIAS_INVALID`, `HAS_PHASE_BIAS_INVALID`), `dcmMultiplier`, `hasValidityIntervalS`, `hasMt1ReferenceJ2000S`, `HasMt1Context`, `HasMt1DecodeResult`, `decodeHasMt1`, `decodeHasMt1WithContext`, `encodeHasMt1`, `encodeHasMt1WithContext`, `hasPhaseBiasConversion`, `hasPhaseBiasM`, and `SsrCorrectionStore.ingestHasMt1` / `ingestHasMt1WithReport`.
  - State-only `orbit_determination` surface completion: `OrientedPreciseEphemerisStateSample`, `OrbitFitOptions.geometryThresholds`, and the 19 remaining state-only `fit*` variants (single/multi/all SP3, ECEF SP3, sample, and oriented state-sample fits, including `WithInitialState`, `WithValidity`, and `WithInitialStateWithValidity`).
- Satellite metadata (`sat_metadata`) and constellation epoch enrichment: `Svn`, `MetadataEpoch`, `Validity`, `Technique`, `techniqueCode`, `SatelliteMetadata`, `parseSatMetadata`, typed `SatMetadataError`, and constellation helpers `fromSatMetadataAt`, `mergeSatMetadataAt`, `datedRecords`, `DatedCatalog`, `DatedRecord`, and `SatMetadataSource`.
- Broadcast ephemeris fitting (`broadcast_fit`): `GPS_CNAV_A_REF_M`, `GPS_CNAV_OMEGA_DOT_REF_SEMICIRCLES_S`, `BroadcastFitMessage`, `broadcastFitMessageNominalFitIntervalS`, `broadcastFitMessageReferenceTimeStepS`, `broadcastFitMessageNavMessage`, `broadcastFitOptionsForMessage`, `BroadcastFit`, `BroadcastFitSolution`, `fitBroadcastEphemeris`, `broadcastRecordFitAccuracy`, `quantizeBroadcastRecord`, and typed `BroadcastFitError` / `BroadcastQuantizeError`.
- Eclipse and GNSS yaw-turn season planning (`eclipse_season`, serial): `yawRateBetaLimitRad`, `gnssTurnLimits`, `seasonGeometry`, `eclipseSeasons`, `gnssTurnSeasons`, `constellationSeasonsSerial`, `ShadowPass`, `SeasonSpan`, `EclipseSeason`, `SeasonGeometry`, `GnssTurnLimits`, `GnssTurnSeasons`, and typed `SeasonError`.
- Prediction quality and continuity assessment (`prediction_quality`): `MAX_SPAN_EPOCHS`, `DEFAULT_GRID_LATITUDE_BANDS`, `DEFAULT_GRID_LONGITUDES`, `MAX_GRID_RECEIVERS`, `ComparedSource`, `comparedSourceToString`, `PredictionSpan`, `ReceiverGrid`, `PredictionQualityReport`, `PredictionEpochSeries`, `PredictionContinuityReport`, `assessPrediction`, `predictionContinuity`, and typed `PredictionQualityError`.
- Satellite maneuver and clock-jump detection (`satellite_events`): `SatelliteEventKind`, `UntestedReason`, `FitTarget`, `ClockSample`, `SatelliteEvent`, `SatelliteTimeline`, `SatelliteEventReport`, `PostEventSeed`, `sp3OrbitEvents`, `sp3ClockEvents`, `clockSeriesJumps`, `broadcastEvents`, `postEventBroadcastSeed`, and typed `SatelliteEventError`.
- Geometry-quality classifier and thresholds: `GeometryQualityThresholds`, `GeometryQuality.equals`, and `classifyGeometryQuality`.
- Delegating RINEX SPP assembly source `RinexSppSource` (`new`, `withBroadcastContext`, `hasBroadcastContext`, `queryTimeScale`, `rinexSppReceiveTimeScale`, `positionOptionalClockSelectedAtJ2000S`, `asEphemerisSource`); `sppInputsFromRinexObs`, `sppInputsFromRtcmMsm`, and `solveSppFromRinexObs` now accept `Sp3` and `RinexSppSource` in addition to `BroadcastEphemeris`.
- `SbasIonoGridInput` (`sbasIono`) on `SppRequest` and `FdeRequest`, plus full `SolutionValidationOptions` controls (`minPlausibleRadiusM`, `maxPlausibleRadiusM`, `maxConvergedResidualRmsM`, and nested `validation`) on `FdeRequest`.
- Polymorphic ephemeris sources (`EphemerisSourceInput`) and `PppRangeCorrections` support (via `config.rangeCorrections` or trailing handle argument) on `solvePppAutoInitFloat`, `solvePppAutoInitFloatWithStrategy`, `solvePppAutoInitFixed`, and `solvePppAutoInitFixedWithStrategy`.
- Receiver antenna PCO/PCV calibration (`receiverAntennaCorrections`) on `RtkUpdateOptions` for both `solveRtkArc` and `solveStaticRtkArc`.
- Structured `RtkWideLaneFixedArcConfig` support on `solveWideLaneFixedRtkArc`, exposing caller-chosen `WideLaneOptions`, `cycleSlip` policies, and both `Sequential` and `Static` solve modes while retaining backward compatibility with the legacy flat static configuration.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.6.0 releases (`trust-region-least-squares` remains at 0.13.1).
- Scenario results identify the engine as `4.6.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- The default NTRIP `User-Agent` product contains the engine version and is now `sidereon/4.6.0`.

## [4.5.1] - 2026-12-18

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.5.1 and `trust-region-least-squares` 0.13.1 releases, keeping `@neilberkman/sidereon` in step with the other Sidereon 4.5.1 interfaces.
- Scenario results identify the engine as `4.5.1:scenario-observables-v1`. The engine version is included in the determinism fingerprint.

### Fixed

- The 4.5.1 engine release evaluates runtime integer powers by repeated multiplication on every target so native Windows builds no longer delegate them to the C library's `pow` (which could shift zonal gravity, orbit fits using zonal gravity, and the last bits of robust-loss fits by one or two units in the last place per term); native Linux and macOS outputs are unchanged. WebAssembly already lowers integer powers to `__powidf2`, so numerical outputs of this WebAssembly package do not change.

## [4.5.0] - 2026-12-18

### Added

- `preciseEphemerisSamplesFromCubicClockSamples(samples, gapThresholdFactor?)` and `preciseEphemerisSamplesFromCubicClockSamplesWithAccuracy(samples, accuracy, gapThresholdFactor?)` build sample sources with whole-second orbit nodes and a SciPy `CubicSpline` clock on each arc between clock events, the 4.3.0 sample clock model. A sample without a clock leaves no node, so the spline spans intervals where the linear default gives no clock. Follows core `PreciseEphemerisSamples::from_cubic_clock_samples` and `from_cubic_clock_samples_with_accuracy`.
- Query time-scale getters and helpers following core `EphemerisSource::query_time_scale`: `queryTimeScale` on `Sp3`, `PreciseInterpolantArtifact`, `PreciseEphemerisSampleSource`, `PreciseEphemerisInterpolant`, `BroadcastEphemeris`, `SsrCorrectedEphemeris` and `Sp3Selection`, plus `BroadcastEphemeris.ssrQueryTimeScale` and `BroadcastEphemeris.sbasQueryTimeScale`. Each returns a `TimeScale` or `undefined`.
- RINEX SPP receive time-scale getters following core `RinexSppAssemblySource::rinex_spp_receive_time_scale`: `rinexSppReceiveTimeScale` on `BroadcastEphemeris` and `Sp3`.
- Structured `PositioningErrorDetail` variant `UNDEFINED_RECEIVE_TIME` (`{ kind, message, epochIndex, observationScale, targetScale }`) for core `RinexSppError::UndefinedReceiveTime` when a RINEX observation receive epoch has no label in GPS time or in the ephemeris time scale.
- GNSS attitude batch evaluation and geometric turn caching following core `GnssAttitudeProvider`, `gnss_attitude_batch`, `gnss_attitude_batch_with_turn_timing` and `OrekitGnssAttitudeProvider::attitude_batch`: `GnssAttitudeProvider` (`law`, `clearCache`, `attitude`, `evaluation`, `attitudeBatch`, `evaluationBatch`), `gnssAttitudeBatch`, `gnssAttitudeBatchWithTurnTiming` and `OrekitGnssAttitudeProvider.attitudeBatch`.
- State-only precise-orbit fit estimator selection following core `OrbitFitEstimator`, `OrbitFitOptions::estimator` and `OrbitFitOptions::trust_region`: `OrbitFitEstimator` (`Auto`, `NormalizedQr`, `TrustRegion`), `OrbitFitOptions.estimator` and `orbitFitOptionsTrustRegion(linearSolve?)`.
- Split-epoch satellite velocity queries following core `ObservableEphemerisSource::velocity_selected_at_epoch_query` and `IssueAwareBroadcast::record_velocity_at_epoch_query`: `velocitySelectedAtExactQuery` on `Sp3`, `PreciseInterpolantArtifact`, `PreciseEphemerisSampleSource`, `PreciseEphemerisInterpolant`, `BroadcastEphemeris` and `SsrCorrectedEphemeris`, `BroadcastEphemeris.ssrVelocitySelectedAtExactQuery`, `BroadcastEphemeris.sbasVelocitySelectedAtExactQuery`, and `BroadcastEphemeris.recordVelocityAtExactQueries(satellite, iode, stateEpoch, selectionEpoch)`.

### Changed

- Engine update to the published `sidereon` and `sidereon-core` 4.5.0 and `trust-region-least-squares` 0.13.0 releases.
- Scenario results identify the engine as `4.5.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- Default single-point positioning (`solveSpp`, `solveBroadcast`, `solveWithFallback`, `solveSppFromRinexObs`, `solveSppSbas`, `solveSppWithSsr*`, `solveWithExactEpoch`, batch SPP, `Sp3.dgnssSolve`, and dependent Doppler, validation, fusion and PPP auto-init paths) uses RTKLIB demo5 `pntpos` (`75a2e562`) `estpos` iteration, with `satposs` placement for broadcast ephemerides, RTKLIB `valsol` GDOP validation (rejecting single-clock GDOP of zero or above 30 for native broadcast or precise placement), pre-update DOP geometry, and trust-region reweighting starting from the `estpos` fix when robust weighting is enabled. Follows the core `estpos` and `valsol` entries.
- `BroadcastEphemeris.fde` without robust reweighting uses RTKLIB demo5 `estpos` and `raim_fde` with broadcast placement and Klobuchar sharing the split GPS receive epoch derived from `tRxJ2000S` and `tRxSecondOfDayS`. `raimForSolution` under `solution` weights matches the last pre-update residuals by satellite ID and uses RTKLIB `valsol`'s reverse-order dot product. Follows the core `fde_spp` and `raim_for_solution` entries.
- `solveSppWithDopplerVelocity` uses RTKLIB demo5 `estvel` at the SPP receiver position (single-precision Doppler, 1 Hz error model, Earth-rotation term in range-rate residuals and covariance feedback) and evaluates satellite velocity at the split transmission epoch for broadcast, SP3, SSR, SBAS and scenario sources. Receiver velocity, speed, clock drift, covariance, residuals and used satellites can change. Follows the core `solve_with_doppler_velocity` entries.
- RINEX single-point assembly (`sppInputsFromRinexObs`, `solveSppFromRinexObs`, and the code path of `solveStaticReferenceStationRinex`) reads each epoch in the header's `TIME OF FIRST OBS` scale (`GLO` is UTC; blank is GPST), converts to GPS time for model arguments and broadcast queries, and converts to the ephemeris's query scale for `tRxJ2000S`. Unconvertible labels throw `PositioningError` (`UNDEFINED_RECEIVE_TIME`). Follows the core RINEX receive-time entries.
- `sppInputsFromRtcmMsm` applies `options.satellites` before skipping empty epochs and before checking Galileo NeQuick-G coefficients. Follows the core `spp_inputs_from_rtcm_msm` entry.
- `solveStatic` uses RTKLIB `estpos` for unweighted, non-robust single-epoch broadcast solves, and SciPy dense trust-region reflective iteration with netlib contraction disabled for multi-epoch solves (with unweighted SVD GDOP and scaled ENU covariance rotation). Default trust-region SPP stages also follow SciPy 1.18.0 on netlib without contraction. `solveStaticReferenceStationRinex` inherits these code-mode changes, places base codes with RTKLIB `satposs` two-step subtraction and raw rover codes in multi-epoch code mode, uses Skyfield 1.54 radian latitude/longitude and RTKLIB `covenu` in carrier mode, and sums per-epoch residual RMS pairwise. Follows the core `solve_static`, `dgnss::solve_position` and `solve_static_reference_station_rinex` entries.
- `Sp3.dgnssSolve` places each base code with RTKLIB `satposs` two-step `timeadd` subtraction (leaving a base code uncorrected when placement leaves signed 64-bit whole seconds) and runs its corrected-observation solve through RTKLIB demo5 `estpos` with `valsol` GDOP validation and pre-update DOP geometry. Positions, geodetic coordinates, receiver clocks, used and dropped satellites, residuals, and baseline vectors and lengths can change. Follows the core `dgnss::solve_position`, `estpos` and `valsol` entries.
- `locateSource`, `sourceDop`, `sourceCrlb`, `closedFormInitialGuess` and `chanHoInitialGuess` follow SciPy 1.18.0 `least_squares` with Jacobian scaling and netlib without contraction, exact sensor bounding-box midpoint seeding, unit-norm column scaling for timing rank and covariance, and SciPy/NumPy TDOA origin-time and robust weight arithmetic. Follows the core source-localization entries.
- State-only precise-orbit fits (`fitSp3PreciseOrbit`, `fitSp3EcefPreciseOrbit`, `fitSp3EcefPreciseOrbits`, `fitAllSp3EcefPreciseOrbits`, `fitPreciseEphemerisSampleOrbit`) default to Orekit 13.1.10 normalized Gauss–Newton QR with Dormand–Prince 8(5,3) and automatic trust-region recovery (`OrbitFitEstimator.Auto`); omitted `solverOptions` now inherit the fit's own defaults rather than generic trust-region defaults. Normalized QR orbit and orbit-parameter fits use each sample's TDB epoch for frame/force queries, retain split TT in drag partials, and buffer DP853 measurement passes when frame/weather data are not needed outside the arc. Follows the core state-only and normalized-QR orbit-fit entries.
- `encounterFrame`, `encounterPlaneCovariance` and `collisionProbability` follow Orekit 13.1.10 `DefaultEncounterLOF`, Hipparchus 4.0.3 matrix products and eigensolver, and Orekit's adaptive Simpson `Alfano2005` with Hipparchus `erf`, plus conditional-Gaussian and line-integral edge handling and overflow scaling. Follows the core conjunction entries.
- `findTcaCandidates`, `findTcaConjunctions`, `screenTcaCandidates` and `screenTcaConjunctions` default `coarseStepSeconds` and `timeToleranceSeconds` to `0`, selecting Skyfield 1.54 TEME range minima (positive values retain the fixed-step scan). Follows the core `TcaFinderOptions` entry.
- `smoothCode` and `smoothIonoFreeCode` evaluate Hatch updates as Orekit 13.1.10 `HatchFilter` (`(P + (n - 1) (S + (L - L_prev))) / n`) with exact quotient recovery across intermediate overflow. Follows the core Hatch-filter entries.
- `sbasProtectionLevels` evaluates the weighted least-squares gain, ENU projection, covariance and horizontal eigensolve with NumPy 2.5.5 / SciPy 1.18.0 netlib DGESV/DGEMM/DSYEVD arithmetic and rejects exact rank-deficient designs. Follows the core `sbas_protection_levels` entries.
- Newly written version 3 `PreciseInterpolantArtifact` bytes for GPS-labelled SP3 products with default interpolation use time-scale tag 12 (checksums change; earlier stores remain readable). Beside a satellite outage under a non-default `gapThresholdFactor`, SP3 interpolation, variance and continuity checks can serve a gap from an adjacent complete 11-node run. Follows the core SP3 mapped-store and outage-stencil entries.
- Geometric GNSS attitude avoids solving the preceding half orbit beyond 1800 s past the current half orbit's start, returning defined nominal attitude where earlier versions threw `TrajectoryUnavailable` near coverage starts. Follows the core GNSS attitude entry.
- IONEX slant delays serve representable finite delays on ultra-low carriers below ~1.2e-145 Hz where squared frequency scaling overflows; Klobuchar carrier scaling rejects products overflowing binary64. Follows the core IONEX and Klobuchar carrier-scaling entries.
- Time-scale, GLONASST (+3 h shifted leap handling), bias, Earth-orientation, RINEX clock, frame-transform, visibility, residual-diagnostic and scalar-observable paths inherit the core 4.5.0 leap-label, PROJ +0.0 longitude and overflow/underflow recovery changes.

### Fixed

- The 4.4.0 notes omitted that `sp3PreciseEphemerisSamples` and `sp3PreciseEphemerisAccuracySamples` leave out records with a `±999999.999999` coordinate sentinel, which 4.3.0 returned as samples. The parsed product keeps such a record, and it contributes no orbit node. The function documentation now lists this omission beside clock-only records and epochs without positions. Follows core 4.4.0.
- The 4.4.0 entry on scalar queries of UTC- and GLONASS-labelled SP3 products named position and variance only. The same exact-epoch rule also applies to clocks, velocities, observable states, range predictions and positioning weights from such products, and to their precise-interpolant artifacts.
- The README described `sppInputsFromRtcmMsm` receive labels as a continuous civil clock with seconds in [0, 60). It now states that labels are UTC and can name a valid positive leap second, that a well-formed label UTC lacks throws `PositioningError` (`OBSERVATION`, `INVALID_INPUT`), and that malformed fields throw `RangeError`.
- State-only orbit fit options now default `solverOptions` and `linearSolve` from core `OrbitFitOptions::default()` instead of generic `SolveOptions::default()`, preserving default `OrbitFitEstimator.Auto` normalized-QR selection when `solverOptions` is omitted.
- Inherits the core 4.5.0 bug fixes in RINEX/RTCM SPP assembly, Doppler velocity error reporting, normalized-QR covariance/TDB epoch handling, source localization, static positioning, conjunction overflow scaling, SP3 gap stencils, time/leap/UT1/polar-motion conversions, SBAS rank checks, Hatch overflow handling, and carrier-mode static reference stations.

## [4.4.0] - 2026-12-14

### Added

- Linearized PPP measurement update: `pppFilterUpdate(state, covariance, design, innovation, noise)` applies the RTKLIB demo5 update to the state and covariance views in place. A typed `PppFilterError` leaves both buffers unchanged.
- Stateful RTKLIB relative positioning: `RtklibRelpos` with `RtklibRelpos.defaultOptions`, `update`, `validSatellite` and the `state`, `covariance`, `fixedState`, `fixedCovariance`, `positionEcefM`, `baseEcefM`, `status`, `satellites`, `ratio`, `fixCount` and `relativeEpochs` getters, `RelposStatus`, typed `RelposError` details, and the satellite-number conversions `rtklibSatelliteNumber`, `rtklibSatelliteSystem` and `rtklibMaxsat`.
- Single-point assembly from RTCM MSM4–7: `sppInputsFromRtcmMsm(nav, messages, mapEpoch, options)` returns `RtcmSppEpochInputs` for each reference station, system and raw epoch group that the `RtcmSppEpochMapper` callback keeps.
- `rtcmGlonassEphemerisToBroadcastRecord` converts a decoded RTCM 1020 message and its GPST reception epoch to a `GlonassRecordJs` with SI state and clock values. The reference and frame epochs are placed within half a day of reception. `RtcmGlonassConversionErrorDetail` identifies invalid time, orbit, clock, frequency, status, age or accuracy fields.
- Galileo ionosphere selection in RINEX and RTCM single-point assembly: `galileoIonosphere` accepts `"gpsKlobuchar"` (default) or `"nequickG"` (`GalileoIonosphereModel`). A missing NeQuick-G coefficient set raises `MISSING_GALILEO_NEQUICK_COEFFICIENTS` with the `epochIndex`.
- Assembled epochs (`AssembledSppEpochInputs`) pass directly to `solveBroadcast`, which carries their broadcast coefficients, surface meteorology and robust weighting settings into the solve. Broadcast solve requests accept BeiDou Klobuchar and Galileo NeQuick-G coefficients alongside the GPS set.
- Detailed WGS84 geodesics: `geodesicDirectDetailed` and `geodesicInverseDetailed` return `GeodesicDirectResult` and `GeodesicInverseResult` with auxiliary arc, reduced length, and forward and reverse geodesic scales.
- Checked RTKLIB DOP: `tryDopRtklib` throws for invalid geometry, too few satellites or a singular system.
- `oceanTideLoadingArg2` evaluates the IERS 11-constituent ARG2 ocean loading model that `oceanTideLoading` used in 4.3.0.
- Checked time conversions: `tryFindLeapSeconds` returns TAI minus UTC for UTC Julian dates from 1960 onward, and `utcToTaiJd` and `taiToUtcJd` convert two-part Julian dates with ERFA 2.0.1 arithmetic. Dates outside coverage throw a typed `CoverageError`.
- `IntegrationSelector` and `IntegratorOptions.integrationSelector`: `IntegrationSelector.Automatic` selects the entry point's default integrator, following core `IntegrationMethod::Automatic`.

### Changed

- For UTC- and GLONASS-labelled SP3 products, a scalar query that identifies one retained ordinary epoch interpolates position and variance at that exact epoch, so `Sp3.interpolate` at fractional-second epochs of such products can differ from 4.3.0. Follows core 4.4.0.
- Engine update to the published `sidereon` and `sidereon-core` 4.4.0 and `trust-region-least-squares` 0.12.0 releases.
- Scenario results identify the engine as `4.4.0:scenario-observables-v1`. The engine version is included in the determinism fingerprint.
- `findPasses`, `findPassesWithValidity` and batch pass finding use Skyfield 1.54's orbital-period sampling and 0.5-second event refinement by default, and sample one step outside the requested window to bracket a peak near an endpoint. `stepSeconds` defaults to 4320 and `timeToleranceS` to 0. A positive `timeToleranceS` selects bisection. Rise, set and culmination times and peak elevations can change. Follows the core `find_passes` and exterior-sample entries.
- `seasonsSpk`, `moonPhasesSpk` and `planetaryEvents` use Skyfield 1.54's discrete TT search and split-TDB apparent ecliptic longitudes. Event times and planetary elongations can change.
- `lunarSolarEclipsesSpk` uses Skyfield 1.54's lunar eclipse search and classification. Lunar event `timeMaximumUnixUs`, `kind`, `magnitude`, `moonLatitudeDeg` and `uncertain` can change. Lunar latitude is the apparent ecliptic latitude at the TT of maximum eclipse.
- `meridianTransitsSpk` and `meridianTransitsSpkWithValidity` use Skyfield 1.54's discrete search for crossings of the target's apparent topocentric hour angle. Event `timeUnixUs` and `kind` can change. `altitudeDeg` follows Skyfield's `altaz()` at the transit's TT with IAU 2000A nutation.
- State and variational propagation select Dormand–Prince 8(5,3) automatically for adaptive propagation, with SI force integration. Propagated states, state-transition matrices, covariances and decay estimates can change. Use `IntegrationMethod.DormandPrince54` explicitly for DP5(4) dense output. Follows the core `IntegratorOptions::default().method` entry.
- DP5(4) and RK4 retry with a smaller step when a trial state exceeds the finite range. Step and evaluation counts and fit failure details can change for those trajectories. Follows the core Dormand–Prince 5(4) and Runge–Kutta 4 retry entry.
- `sunMoonEci` and the propagation, SRP, eclipse, solid-tide and PPP paths that use the analytic Sun and Moon follow RTKLIB demo5 `sunpos_eci` and `moonpos_eci`. Follows the core `sun_moon_eci` entries.
- Parsed SP3 and sources reconstructed from samples use the RTKLIB eleven-epoch orbit interpolator and linear clocks. A complete default orbit stencil can span irregular epoch intervals and extrapolate up to 900 seconds. An incomplete stencil falls back to the satellite's contiguous arcs and can report a gap where the previous sample model interpolated. A missing clock at either end of a selected interval yields no clock. Extracted samples, cached interpolants and parsed-product stores reproduce the parsed result when they retain all contributing records and epochs and use the same interpolation options.
- SP3 and precise-interpolant satellite velocities and variances follow RTKLIB `peph2pos` and `pephpos`. SPP and static solves weight measurements with the new variances, so positions, receiver clocks and residuals can change. Follows the core `ObservableEphemerisSource` velocity and `pephpos` variance entries.
- Parsed-SP3 interpolant stores write format version 3 for continuous scales and version 6 for UTC and GLO. Version 6 retains the civil interpolation axis and scalar epoch mapping so reopened products reproduce parsed results at ordinary and leap epochs. Earlier formats remain readable.
- Explicit cubic SP3 clocks use SciPy `CubicSpline` arithmetic with Reference BLAS/LAPACK 3.12.1. `openPreciseInterpolantArtifact` refits version 1 and 2 cubic clock arcs of three nodes, or of four or more nodes with unequal final two spacings, when a contiguous run of stored clock nodes matches the arc times bit for bit. The same artifact bytes can yield different clock bits. Other arcs use their stored coefficients. A refit with non-finite coefficients fails to open.
- SP3 continuity checks (`checkContinuity`, `continuityVerdict`, `verifyContinuity`) use the eleven-epoch stencil and 900-second coverage. Follows the core SP3 continuity inspection entry.
- `RinexClock.clockS` and `clockSAtGpsSeconds` interpolate as RTKLIB `pephclk`. Interpolated clock biases can change in their last bits. Follows the core `RinexClock::clock_s` entry.
- `BroadcastRecordJs.evaluate` uses Orekit 13.1.10's message-specific orbit, velocity and clock evaluation for GPS and QZSS CNAV and CNAV-2 records. Satellite positions, velocities and clock corrections can change. Follows the core `satellite_position_ecef_cnav`, `satellite_state_cnav` and `BroadcastStore` entries.
- Broadcast satellite velocities take RTKLIB `ephpos`'s one-millisecond position difference. Follows the core broadcast velocity entry.
- `rtcmEphemerisToBroadcastRecord` uses RTKLIB's semicircle-to-radian factor and binary64 scale constants for RTCM 1019, 1041, 1042, 1044, 1045 and 1046. Converted elements and clock coefficients can change in their last bits. Follows the core RTCM broadcast-record entry.
- `evaluateRtcmSsrVtec` and the SSR store's VTEC evaluation use BNC 2.13.7 station geometry, pierce points, solar phase and harmonic summation for RTCM 1264 and IGS SSR 201. Pierce coordinates, TEC and range corrections can change. The mapping factor follows IGS SSR v1.00. Follows the core `SsrVtecMessage::evaluate` entries.
- SPP and single-epoch static positioning whiten the settled observation set and apply RTKLIB's scaled-pivot least-squares step, with RTKLIB transmit-time satellite geometry (`satposs`, `geodist`, `satazel`). Positions, covariance and residuals can change. Follows the core single-point measurement model and settled-selection entries.
- `klobucharDelay` and SPP ionosphere corrections follow RTKLIB `ionmodel`, and Galileo pseudoranges take the GPS Klobuchar delay by default. `tropoZenithDelay`, `tropoMappingFactors` and `tropoSlantDelay` follow RTKLIB `tropmodel` and `tropmapf`. Follows the core `atmosphere::klobuchar`, `tropo_zenith` and `tropo_mapping` entries.
- `nequickGStecTecu` and `nequickGDelayM` follow the JRC NeQuick-G 0.1 reference implementation. Follows the core `nequick_g_stec_tecu` entries.
- `ionexSlantDelay`, its policy and batch forms, and IONEX observable media corrections follow RTKLIB demo5 `iontec` grid interpolation and blend the L1 delays before scaling to the requested carrier. Pierce points and delays use the receiver's height. Slant delays and the measurements they correct can change.
- SBAS-corrected states, grid delays and `solveSppSbas` use RTKLIB's delay geometry, PRN-mask eligibility and expiry rules. Fast corrections expire after 30 seconds with system latency added to their age, and long-term corrections expire after 1,800 seconds from the reference epoch. The previous default expired both after 360 seconds from their messages. Delays and corrected-state availability can change.
- `lambdaIlsSearch` reports RTKLIB's decorrelated best and runner-up residuals. Ratios and fix decisions in RTK and PPP ambiguity resolution can change. Follows the core `ils::lambda_ils_search` entry.
- `solveVelocityLeastSquares` uses RTKLIB's normal equations and returns the full velocity and clock-drift covariance. The estimated velocity and residuals can change. Follows the core standalone velocity least-squares entry.
- `detectCycleSlips` and `melbourneWubbena` use RTKLIB's geometry-free and Melbourne–Wübbena combinations. `smoothIonoFreeCode` uses RTKLIB's squared-frequency coefficients. The reported combinations and smoothed ranges can change. Follows the core Melbourne–Wübbena and ionosphere-free entries.
- `oceanTideLoading` defaults to RTKLIB HARDISP. Use `oceanTideLoadingArg2` for the eleven-constituent model. Follows the core `tides::ocean_tide_loading` entry.
- `solidEarthPoleTide` evaluates RTKLIB demo5 `tide_pole` with the IERS 2018 secular pole. Follows the core `solid_earth_pole_tide` entry.
- Terrain heights use GDAL 3.10.3 bilinear posting coordinates. At an interior posting a neighbouring null can receive nonzero weight and cause a terrain lookup error. Use `nearestPosting` for the nearest sample. Follows the core bilinear DTED entry.
- `geoidUndulation`, `egm96Undulation`, their batch forms and `GeoidGrid` undulations interpolate as PROJ 9.3.0 does. Follows the core `GeoidGrid` entries.
- `geodesicDirect` and `geodesicInverse` follow GeographicLib 2.2. Follows the core `geodesic_direct` entry.
- `transportCovariance` and covariance propagation form `Φ (P Φᵀ)` as Orekit 13.1.10 does. `eciToRtnCovariance6`, `rtnToEciCovariance6`, `rtnRotation` and `relativeState` use Orekit's QSW transforms. Follows the core `Covariance6::propagate_with_stm` and `rtn_to_eci_rotation` entries.
- `errorEllipse2` and `errorEllipseFromEnuM2` use NumPy's eigenvector convention. A circular ENU ellipse reports an orientation of π/2 radians. `sepM`, `sphericalRadiusAt`, `horizontalRadiusAt` and `verticalRadiusAt` use the scaled eigensolve. Follows the core confidence ellipse and `error_metrics` entries.
- `gnssDop`, `gnssDopAtEpoch` and `gnssDopSeries` invert the weighted normal matrix as NumPy's `linalg.inv` does, and `gnssVisible` and `gnssVisibilitySeries` use RTKLIB's receiver frame. `dopRtklib` returns zero DOPs for a NaN elevation mask. Follows the core single-clock DOP, `geometry::visible` and `dop_rtklib` entries.
- ARAIM protection levels on an axis whose integrity allocation is zero are `+Infinity` in place of 0 m. Follows the core ARAIM protection level entry.
- `madSpread` follows SciPy 1.18's `median_abs_deviation`, and `observationQc` forms signal-strength statistics with compensated sums. Follows the core `estimation::mad_spread` and `observation_qc` entries.
- `rv2coe`, `coe2rv`, `solveKepler`, `propagateKepler`, `coe2eq`, `rv2eq`, `coe2mee` and `rv2mee` follow Vallado's reference code, as do `cwPropagate` and `cwStm` (`hillsr`) and `lambertBattin`. `iodGibbs` and `iodHerrickGibbs` use Netlib dot products. Follows the core `rv2coe`, `solve_kepler`, `cw_propagate`, `lambert::battin` and `iod::gibbs` entries.
- `fitTle` seeds from Vallado's `rv2eq` algebra and sums Jacobian columns pairwise. Fitted elements and residual statistics can change in the last bits. Follows the core `fit_tle` entries.
- `normalCovariance`, `covarianceFromJacobian` and reduced-orbit fitting use SciPy's SVD covariance arithmetic and the `DGESDD` crossover of `trust-region-least-squares` 0.12.0. Follows the core `astro::math::least_squares` entries.
- `dopplerShift` and the range-rate helpers follow Skyfield 1.54's `frame_latlon_and_rates`. `angularSeparation`, `angularSeparationCoords`, `positionAngle` and `parallacticAngleDeg` use ERFA 2.0.1 arithmetic. Follows the core `range_rate_and_ratio`, `angles::angular_separation` and `parallactic_angle_deg` entries.
- UT1, Delta T (`deltaTSeconds`), IAU 2000A nutation, TEME/GCRS transforms and WGS84 station positions follow Skyfield's arithmetic. Frame transforms, look angles and ground tracks can change in their last bits. Follows the core IAU 2000A, default TEME/GCRS and Delta T entries.
- UTC before 1972 uses ERFA 2.0.1 `eraDat`, and UTC labels before 1960 are rejected. Follows the core pre-1972 TAI-UTC and `TimeScales::from_utc` entries.
- `spaceWeatherAt` and space-weather-driven propagation follow Orekit 13.1.10 `CssiSpaceWeatherData` for daily and monthly predictions. Follows the core `SpaceWeatherTable` entries.
- `observeSpkBody` and `observeSpkBodyWithValidity` use split TDB for Chebyshev interpolation and light time, with Skyfield 1.54's deflection, aberration and true-of-date rotation. Astrometric, apparent, ecliptic, horizontal and hour-angle outputs can change. Follows the core full SPK and supplied-state observations entry.
- `itrsToTopocentricSkyfield` takes the displacement from the station's ITRS position in kilometres where the astronomical-unit offset vanishes or overflows. Follows the core `itrs_to_topocentric` entry.
- IAU 1982 Greenwich sidereal angles normalize the turns before conversion to radians. Pre-J2000 pass elevations and TEME transforms can change. Follows the core IAU 1982 entry.
- `collisionProbability` and `encounterPlaneCovariance` accept 3×3 position covariances whose mirrored entries differ by at most `1e-9 × max(1, max absolute entry)`. Follows the core `encounter_plane_covariance` entry.
- `scoreOrbit` and its Earth-orientation and Hermite forms score GLO products on the continuous civil interpolation axis. Across a leap, scored counts, bin assignments, and orbit and clock statistics can change. Follows the core GLO orbit scoring entry.
- Reduced-orbit ECEF positions, velocities and drift rotate the metre-based state directly, and RMS drift sums squared errors pairwise. Follows the core reduced-orbit ECEF entry.
- `dgnssCorrections`, `dgnssApply` and `dgnssSolve` accumulate squared range components as placed pseudorange geometry does and reject coincident base positions. Corrected ranges, positions and covariances can change. Follows the core exact-epoch DGNSS entry.
- SSR correction stores hold one high-rate clock per satellite, as RTKLIB does. SSR-corrected clocks and the solutions that use them change at epochs where the high-rate clock's IOD SSR differs from the stored clock correction's. Follows the core SSR high-rate clock entry.
- Zenith-only antenna PCV rows interpolate as RTKLIB `interpvar` does. Values between grid nodes can change in the last bits. Follows the core `Antenna::pcv` entry.
- `gravityEcefMps2` evaluates normal gravity directly on the rotation axis. Follows the core `gravity_ecef_mps2` entry.
- SGP4 propagation returns a finite state or an SGP4 error code at times far enough from epoch that the drag terms overflow. Follows the core SGP4 entry.

### Fixed

- `tryFindLeapSeconds`, `utcToTaiJd` and `taiToUtcJd` coverage checks retain both Julian date parts at the supported limits.
- `pppFilterUpdate` checks view types and byte ranges before changing either output. It rejects overlapping output views, including views of cloned shared storage, and accepts independent shared allocations.
- `pppFilterUpdate` rejects a negative posterior variance with `NEGATIVE_POSTERIOR_VARIANCE` and the affected `stateIndex`. Both output arrays retain their prior contents.
- An explicit Dormand–Prince 8(5,3) `propagateTo` or `propagateToWithContext` request with `denseOutput: true` throws a typed propagation error. Use Dormand–Prince 5(4) for a reusable dense interpolant.
- `RtklibRelpos.update` checks the observations before changing the filter.
- `rtklibSatelliteSystem` returns `undefined` for every integer outside the RTKLIB satellite table.
- Default precise sample sources retain single-record satellites alongside usable orbit series. SP3 clock and orbit interpolation recover finite states when intermediate products overflow.
- `tryDopRtklib` and `pppFilterUpdate` reject rank-deficient geometry and singular innovations.
- `sppInputsFromRtcmMsm` separates receiver stations, accepts valid positive UTC leap seconds and rejects skipped UTC labels. Receive labels and J2000 receive times are retained while the solver's seconds-of-day and day-of-year values stay within their nominal bounds.
- `oceanTideLoading` and `oceanTideLoadingArg2` check calendar fields before integer conversion and, like geoid interpolation, recover finite results after intermediate overflow. SP3 evaluation retains the fractional epoch at leap boundaries.
- `BroadcastEvaluation.keplerIterations` keeps the legacy Kepler solver's count for CNAV and CNAV-2 records, or zero if the legacy orbit cannot be evaluated.
- SPP requests require exact vector lengths, and the Saastamoinen–Niell troposphere option validates surface meteorology.
- Decoded RTCM fields and assembled broadcast requests type-check under `exactOptionalPropertyTypes`.

## [4.3.0] - 2026-12-03

### Added

- RTKLIB single-frequency broadcast SPP and time/geometry primitives: `RtklibEpoch`, `Sp3.positionRtklib`, `Sp3.transmitStateRtklib`, `RtklibFaultExclusion`, `RtklibSppOptions`, `RtklibSppSolution`, `solveRtklib` (with typed `RtklibSppError` variants `invalidInput`, `singular`, `iterationLimit`, and `gdop`), `azimuthElevationRtklib`, `dopRtklib`, and `oceanTideLoadingRtklib`.
- ARAIM algorithm selection and per-mode status inspection: `AraimAlgorithm`, `araimAlgorithmDefault`, `FaultModeStatus`, `araimWithAlgorithm`, and `araimDetailed`.
- Explicit chi-square quantile pairs: `chi2InvAccurate`, `chi2IsfAccurate`, `chi2InvCephes`, and `chi2IsfCephes`.
- GNSS attitude turn-timing selection and stateful caching: `TurnTiming`, `turnTimingDefault`, `GnssAttitudeLaw.galileoIovYawRate`, `GnssAttitudeEvaluation`, `gnssAttitudeWithTurnTiming`, and `OrekitGnssAttitudeProvider`.
- Orekit-convention eclipse lighting ratios and SRP spacecraft inputs: `orekitEarthLightingRatioM`, `orekitMoonLightingRatioM`, `orekitEarthMoonLightingRatioM`, `orekitEarthMoonShadowFractionM`, `SolarRadiationPressure.withPressureAndSpacecraft`, and `SolarRadiationPressure.accelerationWithOrekitEclipseM`.
- Frame and Earth-orientation helpers: `gcrsToMeanOfDateVector`, `meanOfDateToGcrsVector`, `itrsToTopocentricSkyfield`, `Iau2006Rotation`, and `EarthOrientation.itrfToGcrfPositionM`.
- Brouwer–Lyddane Orekit-term propagation and conversions (`BrouwerLyddanePropagator.newWithOrekitTerms`, `fromMeanElementsWithOrekitTerms`, `brouwerLyddaneMeanElementsWithOrekitTerms`, `brouwerLyddaneOsculatingElementsWithOrekitTerms`) and SI spherical-harmonic perturbation (`SphericalHarmonicGravity.bodyFixedPerturbationAtSi`).
- Orbit scoring TNW projection (`tnwComponents`) and Hermite reference scoring (`scoreOrbitWithEarthOrientation` with an `Iers2010EarthOrientationProvider` and `scoreOrbitWithHermiteReference` for Hermite interpolation in either triad). Orientation failures include typed `OrbitScoreError` `earthOrientation` detail.
- Dormand–Prince 8(5,3) integration (`IntegrationMethod` on `IntegratorOptions.method`), normalized QR orbit-parameter estimation (`NormalizedQrOptions`, `OrbitParameterEstimator`), and formal covariance reporting (`FormalOrbitParameterCovariance`, `FormalOrbitParameterFit`, `fitInertialOrbitParametersWithFormalCovariance`, `fitInertialOrbitParametersWithFormalCovarianceAndValidity`, `fitSp3EcefOrbitParametersWithFormalCovariance`, `fitSp3EcefOrbitParametersWithFormalCovarianceAndValidity`).
- Structured reduced-orbit elements (`ReducedOrbitElements`, `ReducedOrbit.orbitElements`) and trust-region GCRS fitting (`fitGcrsTrustRegion`, `positionVelocityGcrsAtOffset`). Reduced-orbit fits and evaluations expose typed `ReducedOrbitError` details.
- `FormalOrbitParameterFit.evaluations` reports Orekit's evaluation count, including the seed evaluation for normalized QR. It is `undefined` for column-scaled fits.
- `AraimAlgorithm.MaastAutomatic` derives the maximum fault order from the event probabilities and the unmonitored-risk threshold.
- `tryAzimuthElevationRtklib` throws a `RangeError` when azimuth and elevation are undefined, including for coincident positions.

### Changed

- Engine update to `sidereon` and `sidereon-core` 4.3.0.
- Default orbit-parameter fitting uses normalized-QR Gauss–Newton with Dormand–Prince 8(5,3) and reproduces Orekit 13.1.10's batch estimator. `OrbitParameterFit.iterations` counts Gauss–Newton steps and `maxIterations` defaults to 40. Both estimators honor any explicit `integratorOptions.method`. With the method unset, `integrator: "rk4"` selects RK4. The estimator otherwise selects DP853 for normalized QR or DP54 for column-scaled. Restore the 4.2.0 estimator and integrator settings with `OrbitParameterEstimator.columnScaled()`, `integrator: "dp54"`, the standard `IntegratorOptions` defaults and `maxIterations: 25`.
- Default SPP solving and reduced-orbit fitting use SciPy's unbounded trust-region reflective algorithm with Reference BLAS/LAPACK 3.12.1. The SPP comparisons cover frozen residual replays, and the reduced-orbit comparisons cover pinned fits.
- Default ARAIM uses the MAAST 0.4 baseline with two-pass integrity allocation and honors the caller's `maxFaultOrder`.
- `scoreOrbit` with the inertial triad uses a Hermite reference in IERS 2010 GCRF with zero daily EOP corrections and direct subdaily tidal corrections. Prediction horizons for UTC products with an original UTC origin use elapsed SI seconds. `rtnComponents` uses Orekit's QSW quaternion.
- `chi2Inv` and `chi2Isf` use the Cephes incomplete-gamma inverses. A finite density cutoff retains the Cephes seed. Non-finite arithmetic uses the compensated inverse. Thresholds in RAIM, FDE, PPP RAIM and the navigation filters change accordingly. The boundary queries `chi2Inv(0, k)` and `chi2Isf(1, k)` return `0` for positive degrees of freedom.
- Topocentric angles use Skyfield's station coordinates and angle formulas, with zero azimuth at the zenith and nadir. This affects `sunAzEl`, `moonAzEl`, `observe`, `observeSpkBody` and their validity variants, as well as `moonElevationDeg`, `findMoonElevationCrossings` and `findMoonTransits`.
- GCRS ↔ mean-of-date transforms use the EME2000 frame bias and IAU 2006 precession at split TT, following Orekit 13.1.10's IERS 2010 mean-of-date rotation. The GCRS-to-true-of-date rotation applies IAU 2000A nutation at the same TT epoch. GCRS-to-ITRS uses Skyfield's celestial factors.
- GNSS nominal yaw and nominal-mode body axes use Orekit 13.1.10's vector-pair rotation. `gnssAttitude` uses geometric turn timing by default.
- Eckstein–Hechler mean-element propagation accepts semi-major axes below the reference radius. Analytic Sun and Moon positions, SRP, J2, gravity, VMF1 and station tides reflect updated core models.

## [4.2.0] - 2026-11-26

### Added

- JPL DE binary ephemerides, analytic GCRS Sun and Moon positions, and IERS 2010 daily Earth orientation.
- ICGEM gravity fields with time-variable coefficients and tide-system conversion.
- Eckstein–Hechler and Brouwer–Lyddane propagation and mean element conversions.
- Earth and Moon eclipse geometry and gradients, GNSS attitude laws, and instantaneous yaw and solar axes.
- GNSS attitude and GCRF sampling along SP3, broadcast, scoring, analytic and continuous numerical orbits at TDB seconds past J2000. DP5(4) propagation can return a dense output handle with chronological coverage bounds for use as an attitude trajectory.
- ECOM1, ECOM2, empirical RTN and Earth radiation pressure forces, force parameter partials, variational propagation, and orbit parameter fitting.
- Prediction horizon scoring against SP3 for predicted products, broadcast ephemerides and sampled trajectories.
- Numerical state propagation and parameter fitting accept ordered additional force handles alongside built-in gravity and fixed or table-driven drag.

### Changed

- Engine update to `sidereon` and `sidereon-core` 4.2.0.
- Numerical propagation integrates in elapsed TT. Atmospheric drag uses UT1 orientation and UTC weather epochs.
- Solar radiation pressure defaults to apparent-disc occultation, WGS84 Earth and lunar occultation. Radiation pressure and third-body gravity use GCRS Sun and Moon vectors.
- Spherical harmonic gravity uses the Holmes–Featherstone recursion. Precise orbit fits evaluate force models at TDB and keep sample times in their original scales.

### Fixed

- State propagation honors the supplied Earth orientation and ephemeris context. New numerical propagation, fitting, and decay inputs reject unknown keys. `propagateState` and `OrbitFitOptions` retain their existing handling of extra keys, including ignoring `denseOutput`.
- GNSS attitude trajectory constructors preserve the caller's IERS 2010 provider handle.
- The engine returns typed force errors for invalid inputs and recovers finite accelerations and partials after intermediate overflow or underflow.
- J2 gravity follows the Orekit evaluation order.

## 4.1.0 - 2026-11-19

### Changed

- Engine update: `sidereon` / `sidereon-core` 4.1.0.
- `Constellation.groundTracks`, `groundTrackOutcomes`, `lookAngleArcs`, `lookAngleArcOutcomes`, `visible` and `coverageLookAngles` evaluate each epoch's Earth-orientation transform once for all satellites instead of once per satellite; results are unchanged bit for bit. Median times in Node:
  - `groundTracks`, 143 satellites × 51 epochs: 559.8 ms → 42.1 ms (40 satellites: 167.0 ms → 20.2 ms).
  - `lookAngleArcs`, 143 satellites × 51 epochs: 474.3 ms → 37.3 ms (40 satellites: 146.9 ms → 23.2 ms).
  - `visible`, 143 satellites at one epoch: 8.83 ms → 0.16 ms.

## 4.0.0 - 2026-11-16

### Added

- Add CelesTrak GP and NAVCEN source metadata, validated URL builders, GP response parsing, and TLE-to-OMM conversion.
- Add OMM source spans, explicit lenient KVN/XML writers, validated CCSDS headers, and `TleFitConfig.ommHeader`.
- Add `Tle.elements` and core value equality for OMM, TLE catalog records, checksum warnings, and GP response handles.
- Add `TdmUnit`, typed unit getters, core-validated range-unit editing, and value equality for TDM handles.
- Add precise-positioning dual-frequency TEC estimation, thin-shell mapping, ionospheric pierce points, snapshot PPP RAIM/FDE, and VMF site-series limits.
- Add precise-positioning Melbourne-Wubbena and geometry-free cycle-slip detection, mutable detector state, wide-lane fixed preparation, and ambiguity-arc splitting.
- Add sequential kinematic PPP configuration, motion and process-noise models, predict/correct state, and epoch solutions.
- Add explicit PPP auto-init strategy drivers, single-epoch float PPP, solution equality, ambiguity-search metadata, and typed range-rate prediction and velocity solving.
- Add owned PPP correction lookups, receiver-antenna and satellite-clock values, and correction-aware float and fixed solves.
- Add `chi2Isf`, checked `tryVisibleMask` and `tryAccessCounts`, the ADD v3.0 ARAIM local-error model, and optional SPP/FDE `maxGdop` validation.
- Add multi-constellation combined wide-lane/ionosphere-free RTK arc solving, per-epoch reference and elevation-mask reports, and released integer-hold details.

### Changed

- **Breaking:** PPP RAIM protection levels now return Brown snapshot fault protection levels and require positive redundancy. Use `pppRaimFaultFreeAccuracyBounds` for the former fault-free K × sigma × DOP quantity.
- **Breaking:** PPP FDE reports `untested` when a successful solve has no positive redundancy. RAIM errors distinguish unsupported noncentrality, unsupported degrees of freedom, and numerical protection-level failure.
- **Breaking:** OMM KVN and XML writers require the mandatory CCSDS fields. Use the explicit lenient writers for partial records.
- **Breaking:** Non-default UKF options on EKF filters and non-default loose/tight EKF options on UKF filters are refused. Joint-gate probabilities must be finite in `(0, 1)`; joint and per-row gates are mutually exclusive.
- **Breaking:** Correction reports include separate `jointInnovationGate` diagnostics. Tight EKF updates apply the joint gate and coast without changing state or covariance on rejection.
- **Breaking:** Invalid SPP pseudoranges report `nonFinitePseudorange` or `nonPositivePseudorange`; GDOP validation and unsupported ARAIM constellations have distinct error details.
- **Breaking:** RTK reports released holds and mask convergence. Missing ambiguity columns and carried states without required fixed-cycle values are refused explicitly.
- PPP float and fixed solutions expose `posteriorVarianceFactorEstimated`, distinguishing a residual variance estimate from an a-priori unit scale.
- Every `NdmErrorDetail` includes `format`, `byteOffset`, and `fields`.
- Deprecate unchecked coverage mask and access-count helpers in favor of their checked forms.
- Evaluate elevation-weighted RTK geometry with RTKLIB `ecef2pos`/`satazel` arithmetic.

### Fixed

- Preserve tight cross-covariance when a loose update is rejected.
- Coast when IGG III removes every loose measurement row, reporting all rows rejected for a per-row gate and no joint report for a joint gate.
- Apply FDE GDOP validation to every candidate; reject unsupported GDOP policy placements and `coarseSearchSeeds` on FDE requests.
- Correct combined RTK metadata, measurement-model, and update-option TypeScript declarations.

## 3.0.6 - 2026-10-30

### Added

- Adds `Sp3.toSp3StringWithAccuracyRounding(Sp3AccuracyRoundingPolicy.Conservative)` with a detailed
  report of record-value and accuracy-sigma changes, while keeping the existing
  record-only writer unchanged.

## 3.0.5 - 2026-10-30

### Added

- Adds `Sp3.toSp3StringWithRounding()`, returning SP3 text and maximum absolute
  record-field changes in SI units, while keeping `toSp3String()` strict.

### Fixed

- Writes source-grid-derived SP3 merge means at record precision and keeps the
  parsed interpolation caches aligned with the emitted columns.
- Normalize quaternions at extreme finite magnitudes without losing their direction.
- Reject positive and negative zero in estimation probability inputs, preserving the documented open `(0, 1)` domain.
- Corrects the `LnavDecoded` getter documentation for the seven raw broadcast
  angular fields to state semicircles or semicircles per second. Their
  transmitted-integer-times-LSB numerical values are unchanged.
- Restores concrete TypeScript declarations for the no-IMU track filter inputs,
  state, predictions, innovations, updates, and RTS history/smoothing results.
- Publishes the nested static-RTK fixed-solve options and all nine runtime
  result fields in the TypeScript declarations.
- Declares the exact-cache single-flight waiter's structured `wait`, `takeover`,
  and `timeout` decisions instead of exposing its return value as `any`.
- Publishes concrete TypeScript contracts for TCA finder and collision options,
  TLE catalogs, candidates, conjunctions, and screening results instead of
  exposing the structured JavaScript values as `any`.
- Restores concrete TypeScript input and result declarations for public orbit-fit functions.
- Rejects WGS84 longitudes outside `[-pi, pi]` when the public coordinate is
  constructed, matching the core coordinate contract.
- Validates UKF transform options before filter construction can mask their
  field-specific error, and publishes the transform and update option input
  types on the filter configuration.
- Rejects a zero robust SPP outer tolerance at the JavaScript boundary with a
  `RangeError`, matching the engine's strictly positive tolerance contract.
- Corrects the TypeScript input and result declarations for DLL jitter and multipath error-envelope APIs to match their runtime contracts.

## 3.0.4 - 2026-10-18

### Fixed

- Rejects RINEX 2 observation and cycle-slip epochs before observable types are
  declared, including empty `>` epoch records, while continuing to accept a
  declaration supplied by the file header or a preceding header event.

## 3.0.3 - 2026-10-12

### Fixed

- Preserves the core RINEX SPP ionosphere and troposphere defaults when `corrections` or either switch is omitted, while explicit `false` still disables that correction. Generic SPP requests retain their default-off behavior.
- Rejects non-finite, fractional, negative, and overflowing SSR regional-provider identifiers instead of narrowing them to another `u16` value. Corrected-ephemeris methods now retain their existing structural TypeScript result types.
- Preserves RINEX clock trailing-text notice counts and first-line numbers. Record readings keep their published string labels and add `readingDetail` and `continuationReadingDetail` for the trailing-text column layout.
- Preserves `TerrainStoreError` tile parsing causes and both tile identifiers for mismatches. The appended `Tile` enum member leaves existing numeric discriminants unchanged.
- Makes `DtedTerrain` construction fail explicitly because WebAssembly cannot read a filesystem root, instead of reporting valid tiles as missing terrain. Load host-read terrain-store bytes with `MmapTerrain.fromBytes`.
- Decodes GPS LNAV HOW fields correctly when the preceding word's D30* parity bit is set.
- Applies requested PPP seed meteorology and reports invalid meteorology instead of silently using defaults.
- Emits an unterminated NTRIP sourcetable exactly once when the stream finishes at `ENDSOURCETABLE`.

## 3.0.2 - 2026-10-05

### Fixed

- Rejects unix-microsecond epochs outside UTC civil years 0 through 9999 before astronomy, frame, observation, almanac, or pass calculations enter the core time-scale conversion. `Instant.fromUnixMicros` remains unrestricted, while properties and methods that require civil UTC throw `RangeError` for unsupported epochs.
- Rejects trailing components in public fixed three-vector and 3-by-3 matrix inputs instead of silently ignoring them.
- Updates sidereon and sidereon-core to 3.0.2, including the corrected ULP comparison for NaN values. Existing finite and infinite comparisons retain their prior behavior.

## 3.0.1 - 2026-10-04

### Changed

- Updates the Rust engine dependencies to sidereon and sidereon-core 3.0.1. This coordinates the binding and crate versions; the engine patch does not change numerical algorithms or the JavaScript API.

## 3.0.0 - 2026-10-04

Engine update: sidereon / sidereon-core 3.0.0. Every entry below
restates an engine change as it reaches the JavaScript API.

### Labels

- **Breaking.** A variant a later engine adds to an enum this binding labels
  crosses under its own name, the engine variant's name in the case of the
  labels around it (`lowerCamelCase`, or `UPPER_SNAKE_CASE` for TDM input
  error kinds), where 2.1.1 gave `"unknown"` or `"UNKNOWN"`. This covers the
  almanac season, Moon phase, planet, planetary event, culmination and eclipse
  kinds; the RINEX clock header and record readings; the TDM input error
  kinds; and the new PPP unplaced reasons, Bias lookup statuses, RTCM and SBAS
  departures and SBAS refused-line reasons. Where the declarations state these
  as unions of literals, the unions end in
  `| (string & {})`.

### Positioning

- **Breaking.** SPP, static, DGNSS, PPP and tight-fusion solves place each
  satellite at the transmission epoch of its measured pseudorange,
  `t_tx = (t_rx - P / c) - dts`, as RTKLIB `satposs` places it. This moves
  solutions by the receiver clock times each satellite's range rate: nothing
  measurable on a steered receiver clock, decimetres of range on a receiver
  clock of half a millisecond.
- **Breaking.** The SPP, DGNSS and tight-fusion code models apply to a precise
  (SP3 or interpolated precise) satellite clock the relativistic term
  `-2 r.v / c^2`, as RTKLIB `peph2pos` does; they applied none. Their
  solutions on precise sources move by metres to tens of metres. PPP rows
  already applied the term and do not change for it.
- **Breaking.** `buildRinexRtkArc` and `buildDualFrequencyRinexRtkArc` place
  each receiver's satellites from that receiver's own pseudoranges, as RTKLIB
  `satposs` places them, where they used the reception epoch less the
  pseudorange over `c` rounded to whole microseconds with no satellite clock.
  A satellite is skipped for an epoch where the source has no clock for it or
  its pseudorange is not a positive distance. A satellite whose phase
  observable has no carrier no longer fails the arc: its measurement is formed
  from the first configured pair whose carriers resolve, and a satellite no
  pair resolves for is left out of that epoch and listed in the new
  `unresolvedCarriers` as `{ receiver, epochIndex, satelliteId,
observableCode }`.
- **Breaking.** A PPP observation whose code is zero or negative is no longer
  solved at a meaningless transmission epoch. It is left out and reported in
  the new `unplacedObservations` on `PppFloatSolution` and
  `PppFixedSolution`, each `{ epochIndex, satelliteId, ambiguityId, reason }`
  with `reason` `"codeNotPositive"`.
- **Breaking.** An ionosphere-corrected SPP or static solve no longer fails a
  whole epoch because one satellite has no resolvable carrier (a GLONASS
  observation without a valid `glonassChannels` entry). The satellite is left
  out and reported in the new `rejectedSats` of `SppSolution` and
  `StaticSolution`, each `{ satelliteId, reason }`, with `reason` one of
  `"noEphemeris"`, `"lowElevation"`, `"sbasWithdrawn"`, `"sbasIonoUncovered"`
  and `"ionosphereCarrierUnresolved"`.
- **Breaking.** A broadcast satellite clock no longer includes the
  single-frequency group delay. SPP, FDE and DGNSS requests take
  `pseudorangeCode`, `"singleFrequency"` (the default) or `"ionosphereFree"`;
  the broadcast group delay (GPS and QZSS TGD, Galileo BGD, BeiDou TGD1) applies
  to single-frequency code only, as RTKLIB `prange` applies it.
- PPP observations take `signals: { code1, code2, phase1, phase2 }`, the RINEX
  3 tracking codes the ionosphere-free code and phase were formed from. SSR and
  HAS biases apply only to an observation that states the signals they are for.
- PPP residuals carry `ambiguityId`. `PppFloatSolution` gains
  `solvedEpochIndices`, `residualScreen`, `residualScreenRemovals` and
  `solveOptions` (the iteration cap and tolerances the solve ran with);
  `PppFixedSolution` gains `solvedEpochIndices`.
- `solveStaticReferenceStationRinex` reports a reference or rover epoch outside
  the UT1 table as a mode error with `kind` `"ut1OutsideCoverage"`, and the
  code, carrier and station solutions carry `ut1Degraded`.
  `sbasProtectionLevels` refuses such an epoch with the error label
  `"Ut1OutsideCoverage"`, and DGNSS solves throw an `Error` naming it.

- **Breaking.** SPP and the static solve select, mask and weight the
  satellites at every iterate, as RTKLIB `estpos` re-runs `rescode`, instead of
  once at the initial guess. A pass whose selection repeats the previous one
  takes RTKLIB's least-squares step, and the solve ends with the first such
  step below 1e-4 m. Solutions move wherever the selection or the weights at
  the solution differ from those at the initial guess; a coarse cold start that
  failed now solves. A solve whose selection does not settle throws an `Error`
  naming the passes it ran.
- **Breaking.** `StaticSolution.metadata.status` is `"SelectionSettled"` for a
  converged solve and `"OuterBudgetExhausted"` for a robust solve that spent
  its outer budget first, and `converged` describes how the whole solve ended:
  a spent robust budget reports `converged: false`. The status is typed as the
  new `SolveStatus` union, and the metadata as `StaticSolveMetadata`.
- `SppSolution.metadata` reports how the solve ran and ended, `{ iterations,
converged, status, outerIterations, finalRobustScaleM, ionosphereApplied,
troposphereApplied, usedCount }` (`SppSolveMetadata`).
- The SPP carrier check applies only when a frequency-dependent term is
  applied, so a solve without the ionosphere correction no longer leaves out a
  satellite for want of a carrier. The PPP auto-init SPP seed passes each
  GLONASS observation's channel.

- **Breaking.** Every SPP-family failure throws an `Error` named
  `PositioningError` whose `detail` is a typed `PositioningErrorDetail`: a
  union on `kind` with one member per engine variant and the fields it
  carries. This covers `solveSpp`, `solveSppWithDopplerVelocity`,
  `solveSppBatch`, `solveSppFromRinexObs`, `solveBroadcast`,
  `solveWithFallback`, `fde`, `solveSppSbas`, `solveStatic` and the DGNSS
  solves, including the new `SELECTION_UNSETTLED { passes }` and
  `UT1_OUTSIDE_COVERAGE { reason }`. A failure that wraps another nests it as
  `cause` (`EPOCH_INPUT`, `PRECISE_SOLVE_FAILED`, `BROADCAST_SOLVE_FAILED`); a
  rejected solution names its validation failure (`SOLUTION_REJECTED` with
  `validation.kind` such as `DEGENERATE_GEOMETRY_PDOP { pdop }`); a RINEX SPP
  variant a later engine adds crosses as `OTHER` with its own name in
  `variant`. They were plain `Error`s carrying only a message, and a
  fallback failure was named `PreciseSolveError` or `BroadcastSolveError`.
  `SppBatchSolution.error(i)` and `RinexSppSolutionBatch.error(i)` return the
  detail instead of a message string, and `broadcastReason.preciseError` is a
  detail. A non-finite DGNSS base position throws a `PositioningError`
  (`DGNSS_INVALID_INPUT`) instead of a `RangeError`.

### UT1 coverage

- **Breaking.** Every function that reads UT1 (sidereal times, GCRS/ITRS
  transforms, look angles, passes, ground tracks, visibility, observe, Sun and
  Moon az/el and illumination, rise/set and meridian transits, coverage grids,
  PPP corrections, SSR-corrected states) refuses an instant outside the UT1
  table by default and throws. It previously held TT-UT1 at the table edge; a
  pass search scored the failed look angle as -90 degrees and returned no
  passes. Where an instant outside the table is accepted, the engine follows
  the Skyfield 1.54 delta-T curve.
- `WithValidity` variants take an optional UT1 policy, `"strict"` (the
  default) or `"permissive"`, and return `{ value, ut1Degraded }`, where
  `ut1Degraded` is `"beforeCoverage"`, `"afterCoverage"` or `null`:
  `gmstRadiansWithValidity`, `gastRadiansWithValidity`,
  `gcrsToItrsWithValidity`, `itrsToGcrsWithValidity`, `sunAzElWithValidity`,
  `moonAzElWithValidity`, `moonIlluminationWithValidity`,
  `findMoonElevationCrossingsWithValidity`, `findMoonTransitsWithValidity`,
  `meridianTransitsWithValidity`, `meridianTransitsSpkWithValidity`,
  `observeWithValidity`, `observeSpkBodyWithValidity`,
  `Tle.lookAnglesWithValidity`, `Tle.findPassesWithValidity`,
  `Tle.groundTrackWithValidity` and `visibleFromSatellitesWithValidity`.
- `Instant.ut1Degraded`, `SppSolution.ut1Degraded` and
  `CoverageGrid.ut1Degraded` report the departure a permissive policy
  accepted. `coverageLookAngles` and `pppCorrections` (option `ut1Validity`)
  take the policy; `pppCorrections` also returns `ut1Degraded` and `warnings`.
  `ssrCorrectedState` takes an optional UT1 policy and returns `ut1Degraded`.

### TLE and SGP4

- `Sgp4Satellite.fromOmm(omm)` initializes a reusable SGP4 propagator through
  the engine's canonical OMM bridge. Its `propagate(epochs)` returns the same
  TEME arrays as the matching TLE, while incompatible metadata and missing
  `MEAN_MOTION` or `BSTAR` remain typed `OmmError` failures.
- **Breaking.** `new Tle(line1, line2, opsMode?, policy?)` and
  `parseTleFile(text, opsMode?, policy?)` take a checksum policy. `"strict"`,
  the default, refuses a column-69 digit that disagrees with the computed
  checksum and a column 69 that is not a digit; 2.1.1 read both. `"lenient"`
  reads them and reports each in `checksumWarnings`, now
  `{ kind, expected?, found?, computed, message }`.
- **Breaking.** `Tle.revNumber`, `elementSetNumber` and `ephemerisType` are
  `undefined` when the field is blank, instead of `0`.
- **Breaking.** `parseTleFile` returns `rejected`, one
  `{ lineNumber, name, issue, message }` per record it refused, and `skipped`
  is its length. Each `NamedTle` carries `lineNumber` and `checksumWarnings`.

- **Breaking.** `Tle.toLines` spells B\* and the second mean-motion derivative
  as python-sgp4's `export_tle` does: the five significant digits of
  `value * 10`, correctly rounded with ties to even (3.21675e-9 is now
  `" 32168-8"`, where it was `" 32167-8"`). A zero B\* is `" 00000+0"`, a
  negative zero `"-00000+0"`, and a zero second derivative `" 00000-0"`.
- **Breaking.** An OMM epoch of whole microseconds takes the SGP4 epoch
  python-sgp4 2.22 gives it, bit for bit, and a satellite built from such an
  OMM is initialised as python-sgp4's `sgp4.omm.initialize` does, with B\* and
  the second derivative as stated. Epochs of the NAVSTAR 43 and GALAXY 15
  fixtures move by about 0.3 microseconds. Other OMM element sets quantize B\*
  and the second derivative onto the TLE grid at exponent -9, as the TLE writer
  rounds them.
- **Breaking.** Passes and look angles propagate SGP4 at the split Julian date
  Skyfield 1.54 uses for the same UTC instant, bit for bit.

### SPK

- **Breaking.** SPK states always carry a velocity. Type 2 segments return
  the derivative of the position polynomial, where the velocity was
  `undefined`.
- `SpkKernels` holds several kernels and resolves a body chain across them
  (`new SpkKernels()`, `push`, `pushBytes`, `length`, `state`,
  `stateInFrame`). `Spk.stateInFrame`, `spkInertialFrameName` and
  `spkInertialFrameRotation` expose the kernel's inertial frames.

### Time

- **Breaking.** The embedded leap-second table dated the 1997 and 1999 leap
  seconds to 1997-01-01 and 1998-01-01. TAI - UTC became 31 s on 1997-07-01
  and 32 s on 1999-01-01, so every UTC conversion from 1997-01-01 to 1997-06-30
  and from 1998-01-01 to 1998-12-31 moves by one second, and `23:59:60` is
  accepted on 1997-06-30 and 1998-12-31 instead of 1996-12-31 and 1997-12-31.
- NMEA sentence seconds are read as the decimal stated, rounded once (`07.56`
  was 7.5600000000000005).

### Space weather

- **Breaking.** `sampleAt(epoch, policy?)` under the default policy refuses a
  monthly predicted row, which states no Ap, instead of substituting the quiet
  Ap of 4. `"lenient"`, or a policy object with `requireGeomagnetic: false`,
  substitutes it and reports it. Rows whose flux qualifier states no
  observation have the new class `"notObserved"`, refused unless the policy
  sets `allowNotObserved`. Unknown policy keys and names throw a `TypeError`.
- `apHistoryAt(epoch, policy?)` returns the seven-element NRLMSISE-00 Ap
  history `{ ap, class, apDefaulted, binsFromDailyAp }`. Decay requests take
  `policy`.

### CCSDS OMM, OPM, OEM and CDM

- **Breaking.** Reader and writer failures throw typed errors named
  `OmmError`, `OpmError`, `OemError` and `CdmError`, whose `detail` is an
  `NdmErrorDetail` (`kind`, `message` and the fields that variant carries).
  Writers (`toKvnString`, `toXmlString`, `toJsonString` and the new CSV
  writers) throw instead of writing text that would not read back.
- **Breaking.** A value a message does not carry is `undefined`, not a
  fabricated default: an OMM read from JSON without `CCSDS_OMM_VERS` has no
  version, and `new Omm(...)` takes `meanMotion` and `noradCatId` as optional.
- **Breaking.** OPM and OEM covariances are built from the 21-value lower
  triangle (`lowerTriangle`) or a symmetric 36-value matrix; an asymmetric
  matrix is refused. `matrix` returns the stored values unvalidated and
  `toValidatedMatrix()` checks positive semidefiniteness.
- **Breaking.** `OemSegment(metadata, states, covariances, dataComments?,
covarianceComments?)` throws on invalid input. `skippedStates` is an array of
  `{ line, segment, text, reason, itemCount, field, issue }`, with the count in
  `skippedStateCount`.
- Every record the messages define is retained: OMM `classification`,
  `messageId`, `refFrameEpoch`, `semiMajorAxisKm`, `gmKm3S2`, spacecraft
  parameters, `btermM2Kg`, `agomM2Kg`, covariance, user-defined parameters and
  comments; OPM and OEM `classification`, `messageId`, `refFrameEpoch`,
  user-defined parameters and comments per block; CDM `ccsdsCdmVers`,
  `messageFor`, relative state, screening volume and period, comments, drag,
  SRP and thrust covariance rows, OD parameters and additional parameters,
  with `toCovarianceRtn()`.
- `parseOmmCsv`, `parseOmmXmlAll`, `parseOmmJsonArray` and `parseOmmCsvArray`
  read CSV and multi-record OMM, returning `{ omms, skipped }` for the array
  readers. `Omm.toCsvString`, `toCsvStringDiscardingComments` and
  `toJsonStringDiscardingComments` write them.

### Bias-SINEX and CODE DCB

- **Breaking.** `loadBiasSinex(bytes, policy?)` and
  `loadCodeDcb(bytes, options, policy?)` are strict by default: a file that
  departs from Bias-SINEX 1.00, or a DCB title whose time-system label is
  unknown when no options are given, is refused. `"lenient"` reads it and
  reports each departure in `notices`.
- **Breaking.** Bias lookups (`codeOsbSeconds`, `phaseOsbCycles`,
  `codeDsbSeconds`, `codeBiasModelM`) return a `BiasLookup`,
  `{ status, value, records, overridden, productScale, queryScale,
observable }`, instead of a number or `undefined`, so an absent, ambiguous or
  out-of-scale lookup is distinct from a value. `phaseOsbCycles` takes
  `timeScale?` and `carrierHz?`.
- Bias records carry `family`, `unit`, `svn`, `validFrom`, `validUntil`,
  `slopeSigma` and `line`. `BiasSet` gains `mode`, `timeScale`,
  `timeSystemLabel`, `notices` and `lineCounts`, and writes with
  `toBiasSinex()` and `toCodeDcb()`.

### RINEX navigation

- **Breaking.** `BroadcastRecord.issue`, `issueMessage` and `svAccuracyM` are
  `undefined` where the message states none (a CNAV record has no IODE).
  `toRinexString` and `encodeRinexNav` throw instead of writing a record that
  would not read back.
- **Breaking.** `issueMessage` gains `"navic_lnav"` and
  `"galileo_unclassified"`. A Galileo record's message is read from its
  data-source word by RINEX 3.05 Table A8; a word that names no single message
  is `"galileo_unclassified"`, where it was read as I/NAV or F/NAV.
- Records expose the fields their message states: `iodc`, `l2Codes`,
  `l2pDataFlag`, `galileoDataSources`, `beidouAodc`, `transmissionTimeSow`,
  GLONASS `statedFreqChannel`, `ageDays`, `statusFlags`, `healthFlags`, group
  delays and flag words, `isHealthy`, `singleFrequencyGroupDelayS` and
  `clockBiasAtS`. Ionosphere corrections add QZSS, NavIC, Galileo NeQuick,
  Galileo disturbance flags and BeiDou BDGIM, with
  `BroadcastEphemeris.ionoCorrectionsAt`.
- `BroadcastEphemeris` and the NAV parse result report `skipped` blocks with
  their `line`, `departures` and `other` blocks. `parseRinexNavFile` returns a
  `RinexNavFile` that keeps every entry and writes it back.

### RTCM

- **Breaking.** `decodeRtcm` reads a buffer in full or throws: a stray byte, a
  CRC-24Q failure, a trailing partial frame, or a body that does not decode or
  departs from RTCM 3. It returned the frames it could read. Use
  `decodeRtcmStream` for noisy input.
- **Breaking.** `decodeRtcmStream(bytes, policy?)`, `decodeRtcmFrame(bytes,
policy?)`, `encodeRtcm(message, policy?)` and `encodeRtcmFrame(message,
policy?, reserved?)` take a policy, `"strict"` (the default) or
  `"lenient"`. Messages carry `trailingBits`, MSM messages `signalMask` and
  GLONASS fields `negativeZero`, so a lenient decode re-encodes byte for byte.
  Stream diagnostics gain `crcFailures` and `departures`, and skipped frames
  the reason `"departure"`. `decodeRtcmFrame` returns `reserved` and
  `departures`; `FrameScanner` gains `resyncBytes`, `crcFailures` and
  `reserved`.

- The decoded message IR is typed: `decodeRtcm`, `decodeRtcmMessage`,
  `decodeRtcmStream`, `decodeRtcmFrame` and `FrameScanner.next()` return
  `RtcmMessage` (a union on `type`), `RtcmStream`, `RtcmFrame` and
  `RtcmScannedFrame`, with `RtcmDeparture` and `RtcmFrameSkip` for the
  diagnostics; `encodeRtcm` and `encodeRtcmFrame` take `RtcmMessageInput`.
  Raw 64-bit fields are `bigint`.
- `encodeRtcm` and `encodeRtcmFrame` encode SSR messages (`type: "ssr"`), so
  every message type the decoder returns re-encodes.
- The encoder reads the GNSS system as the decoder writes it (`"GPS"`,
  `"GLONASS"`, `"Galileo"`, `"BeiDou"`, `"QZSS"`, `"NavIC"`, `"SBAS"`) as well
  as in lower case. A decoded MSM or SSR message was refused with
  `invalid GNSS system label "GPS"`.

### SBAS

- **Breaking.** `decodeSbasMessage(bytes, form?, policy?)` refuses by default
  a preamble other than `0x53`, `0x9A` and `0xC6`. `"lenient"` reads it and
  reports it in `departures`; the result carries `padBits`.
- `parseSbasEmsLog` and `parseSbasRtklibLog(text, { policy, referenceWeek })`
  return an `SbasLog` with `blocks`, `skippedLines`, `refusedLines` and
  `departures`. Log blocks carry `declaredMessageType` and `messageType` and
  decode with `decode(policy?)`. The ionospheric grid reports
  `unavailableIgps`.

### SSR

- SSR orbit and clock corrections carry `navMessage` (`"rtcm"` or `"has"`),
  `hasNavMessageIndex` and `transmittedEpochJ2000S`.

### IONEX

- **Breaking.** A grid node the file gives as `9999` is now `null`. At the default exponent it used to read as 999.9 TECU, and `slantDelay` interpolated it. `Ionex.tecGridSamples()` returns `tecMaps` and `rmsMaps` as `(number | null)[][][]`, `tecSamples()` returns `vtecTecu` and `rmsTecu` as `number | null`, and `ionexFromSamples` / `ionexFromNodeSamples` accept `null` at those positions.
- **Breaking.** `tecGridSamples().rmsMaps` is `null` for a product that carries no RMS maps, where it was `[]`. A declared RMS stack whose nodes are all `null` is kept, and it stays distinct from an absent stack. The result also carries `heightMaps` (`null` when absent) and `header`, and each `tecSamples()` row carries `heightOffsetKm`.
- `START OF HEIGHT MAP` blocks are now read (a height map's `END OF HEIGHT MAP` record used to fail the parse). They are exposed as `Ionex.heightMaps`, in km added to `HGT1`. New getters: `Ionex.tecMaps`, `rmsMaps`, `heightMaps` (each `IonexMapCube`, or `null` when absent), `hasRms`, `hasHeight` and `skippedRecords`.
- **Breaking.** `toIonexString()` throws an `IonexWriterError` whose `detail` is `{ kind: "UNWRITABLE", message }` when its IONEX field cannot state a value, axis or header field exactly. It used to round values to the header exponent, write a 0.25 degree step as 0.2 and overrun columns. The writer now uses the IONEX 1 layouts (`2X,3F6.1` axes, `2X,5F6.1` band records, `16I5` values) and picks an exponent that states every value exactly. It writes back the header records the product carries, plus `EPOCH OF FIRST MAP`, `EPOCH OF LAST MAP`, `# OF MAPS IN FILE`, `MAP DIMENSION` and `END OF FILE`, so its text differs from 2.1.1.
- **Breaking.** `Ionex.slantDelay`, `IonexSelection.slantDelay` and the new top-level `ionexSlantDelay` now throw a named error with a typed `.detail` for an engine refusal, where they threw a plain `Error`. The names are `IonexCoverageError`, `IonexMissingNodesError`, `IonexVaryingHeightsError`, `IonexHeightNotAvailableError`, `IonexMappingFunctionError`, `IonexInvalidInputError`, and `IonexSlantError` for a variant the binding does not name. A query whose interpolation weights a `null` node is refused (`MISSING_NODES`). On a product with height maps, the delay uses `HGT1` plus the common height, or is refused with `VARYING_HEIGHTS` / `HEIGHT_NOT_AVAILABLE`.
- **Breaking.** Every J2000-second input (`epochJ2000S` on the slant entries and batch requests, `mapEpochsJ2000S` on `ionexFromSamples`, `epochJ2000S` on `ionexFromNodeSamples` rows) must be an integer within ±9007199254740991. Values between 2^53 and the `i64` range used to be accepted and could wrap.
- **Breaking.** `ionexFromSamples` and `ionexFromNodeSamples` throw a `TypeError` for an own string property outside the accepted names, enumerable or not (for example `heightMap` or `rmsTec`), where the property used to be ignored. `ionexFromNodeSamples` requires an array, walks it in order and names the index of the first malformed sample. A throwing accessor on `header`, on the header's mapping records or on a policy axis re-raises the caller's own value unchanged.
- `Ionex.header` returns the descriptive header records as an `IonexHeader`: `version`, `satelliteSystem`, `program`, `runBy`, `date`, `descriptions`, `comments`, `intervalS`, `mappingFunction`, `mappingDeclaration`, `elevationCutoffDeg`, `observablesUsed`, `stationCount`, `satelliteCount` and `mapsInFile`. `Ionex.mappingFunction` and `Ionex.mappingDeclaration` read the same two records. `ionexFromSamples` accepts `header`, and `ionexFromNodeSamples` takes an optional fifth `header` argument. A supplied header whose `mappingFunction` and `mappingDeclaration` contradict each other is refused, as is a known tag with another code (`{ kind: "COSZ", code: "MOD" }`).
- New `IonexSlantPolicy` with three axes: `coverage` (`"strict"` / `"hold"`), `missingNodes` (`"strict"` / `"renormalize"`) and `mapping` (`"declared"` / `"singleLayer"`). It has static constructors and `with*` modifiers, and a plain `{ coverage?, missingNodes?, mapping? }` object is accepted in its place. It is taken by `Ionex.slantDelayWithPolicy`, `Ionex.slantDelaysBatchResults`, `ionexSlantDelayWithPolicy` and `ionexSlantDelayResults`. The results are `IonexSlantDelayEvaluation` objects whose `status` carries `held`, `degraded`, `assumedMapping`, `isValid` and `isNominal`, and a batch returns one `{ index, isOk, evaluation, refusal }` row per request.
- A product declaring a `MAPPING FUNCTION` other than `COSZ` is still mapped with the single-layer `1/cos(z')`, and the value is now flagged in `status.assumedMapping`. It stays `isValid`. `mapping: "declared"` refuses such a product with `MAPPING_FUNCTION`.
- `loadIonexWithWarnings`, `Ionex.parseWithWarnings` and `Ionex.parseStrWithWarnings` return `{ ionex, value, warnings }` with seven warning kinds: `MISSING_RECORD`, `VERSION_RECORD_NOT_FIRST`, `EPOCH_MISMATCH`, `MAP_COUNT_MISMATCH`, `NOT_A_NUMBER_VALUE`, `INTERVAL_MISMATCH` and `EXPONENT_CARRIED_INTO_MAP`. `Ionex.parse` and `Ionex.parseStr` are new static constructors.
- The reader accepts files it used to refuse:
  - an axis running in either direction, with `latNodesDeg` / `lonNodesDeg` now in file order (an ascending latitude axis was refused)
  - an epoch at hour 24 with zero minute and second
  - a `nan` value field, read as `null` with a `NOT_A_NUMBER_VALUE` warning
  - a map inheriting an earlier map's `EXPONENT`, reported as `EXPONENT_CARRIED_INTO_MAP`

  `slantDelay` also interpolates across the longitude seam of a grid that closes the circle, and returns a value along a line of sight through a pole.

- **Breaking.** The reader refuses what it used to misplace or pass over:
  - a `MAP DIMENSION 3` product, or an `HGT1 / HGT2 / DHGT` giving several heights
  - a band whose latitude, longitude or height is not a grid node
  - a map that gives a node twice or leaves one without a value
  - `START OF TEC MAP` numbers out of order
  - an RMS or height map that does not name a TEC map
  - a data record holding a non-ASCII character, or one outside a band
  - a `16I5` record with an empty field
  - an unclosed `AUX DATA` block
  - a file type other than `I`
  - two records of one header label that read as different values
- Values scale as `field * 10^EXPONENT` from an exact power of ten, and each band is placed by its own `LAT/LON1/LON2/DLON/H` record. An `EXPONENT` record inside a map applies to the data blocks after it. Previously, bands were placed in arrival order and an in-map `EXPONENT` before the first band was ignored.
- New standalone regular-grid surface: `TecGrid`, whose `values` are `(number | null)[]`, with `vtecAtPiercePoint` and `vtecAtPiercePointWithPolicy`. Alongside it are `TecGridEpoch` (exact `bigint` `unixNanos`), `TecGridShellGeometry` and `TecGridEvalOptions`, and the top-level `ionoDelayXyz`, `ionoDelayXyzWithPolicy`, `tecXyz` and `tecXyzWithPolicy` with an optional `ecefToLla` callback whose thrown value is re-raised unchanged. Failures throw a `TecGridError` whose `.detail` is a `TecGridErrorDetail`.

### TDM

- **Breaking.** `Tdm.comments`, `TdmMetadata.comments` and `TdmDataSection.comments` return `TdmComment[]` (`{ text, beforeRecord }`) instead of `string[]`. `toKvnString()` writes each comment back at its position rather than gathering comments to the top of their block, and comment text keeps its leading indentation.
- **Breaking.** `parseTdmKvn` throws a `TdmParseError` and `Tdm.toKvnString()` a `TdmWriteError`, where both threw a plain `Error`. Each carries a `detail` that is a `TdmErrorDetail` union on `kind`, with a one-based `line` that is `null` for a failure raised with no input line.
- **Breaking.** `parseTdmKvn` reads under the strict CCSDS 503.0-B-2 rules and now refuses:
  - a last line with no terminator (`UNTERMINATED_FINAL_LINE`)
  - a tab, control or non-ASCII character (`NON_PRINTABLE_CHARACTER`)
  - a line over 254 characters (`LINE_TOO_LONG`)
  - a missing `CREATION_DATE`, `ORIGINATOR`, `TIME_SYSTEM` or `PARTICIPANT_n` (`MISSING_KEYWORD`)
  - a data section with no records (`EMPTY_DATA_SECTION`), or `KEY =` with no value (`EMPTY_VALUE`)
  - a version outside `x.y` (`INVALID_VERSION`)
  - a timetag outside the 4.3.9 forms, one with `Z` under a time system other than UTC, one with second 60 other than at `23:59` UTC or `02:59` GLONASS, or one with more than 38 fraction digits (`MALFORMED_EPOCH`)
  - records out of chronological order (`RECORDS_OUT_OF_ORDER`), or a repeated keyword and timetag pair (`DUPLICATE_RECORD`)
  - keywords out of table order, or comments out of place (`KEYWORD_OUT_OF_ORDER`)
  - a `PATH` naming an undefined participant (`UNDEFINED_PARTICIPANT`)
  - a keyword outside its section's table (`UNDEFINED_KEYWORD`)
  - `PARTICIPANT_0`, `PARTICIPANT_6` and up, padded indices such as `PARTICIPANT_01`, or `PATH_3` (`INVALID_FIELD`)
  - a keyword repeated with another value (`CONFLICTING_KEYWORD`)
  - `COMMENT=value` or `META_START = 1` (`MALFORMED_LINE`)
- The reader ends a line at CR, LF, CRLF or LFCR, so a file written with carriage returns reads. It used to read as one line and was refused.
- **Breaking.** `Tdm.toKvnString()` applies the reader's rules to what it writes. It refuses under the strict write policy each departure listed above. It also refuses a keyword written twice with one value (`REPEATED_KEYWORD`), and a field or comment the KVN form cannot carry, such as an empty or padded key, a key holding `=`, or a line break (`UNWRITABLE`, `KEYWORD_NOT_ASSIGNABLE`). It now terminates the last line, which it did not.
- `parseTdmKvnWithPolicy(text, policy?)` returns `{ tdm, value, warnings }`. `policy` is `"strict"`, `"lenient"`, or an object setting `nonPrintable`, `missingKeywords`, `longLines`, `emptyDataSections`, `recordOrder`, `duplicateRecords`, `keywordOrder` or `finalTerminator` to `"strict"` or `"forgive"`. A misspelled axis is a `TypeError`.
- `Tdm.toKvnStringWithPolicy(policy?)` returns `{ text, value, departures }`. It takes the reader's axes plus `repeatedKeywords`, and reports each departure it emitted as a `TdmDeparture`.
- `TdmMetadata.fromRaw(fields, comments?)`, `TdmMetadata.fromRawWithPolicy`, `metadata.replaceRaw`, `metadata.replaceRawWithPolicy`, `new TdmField(key, value)` and `tdm.setSegmentMetadata(segmentIndex, metadata)` build and replace a metadata block from ordered raw fields and positioned comments. `participants`, `paths`, `mode`, `timetagRef`, `timeSystem` and `rangeUnits` are derived from those fields. A refused replacement throws a `TdmValidationError` and leaves the block unchanged.

- `TdmMetadata.setField(key, value)` sets one keyword: a stated keyword takes
  the value in place, an absent one is inserted where the keyword order of
  tables 3-2 and 3-3 puts it, and every comment keeps the field it precedes.
  `TdmMetadata.removeField(key)` removes every occurrence. Both validate as
  `replaceRaw` does and are atomic.

### RINEX observations

- **Breaking.** `RinexObs.toRinexString()` returns text only when reading it back gives the product. Otherwise it throws a `RinexObsWriteError` whose `detail` is a `RinexObsWriteErrorDetail` naming the first field that would change; it used to drop, round, wrap or truncate and return the text anyway. A version 2 product is written as a RINEX 2 file, where it used to be written with version 3 `>` epoch records under a version 2 header. A version 2 product holding `SYS / SCALE FACTOR` records is refused (`SCALE_FACTORS_IN_VERSION_TWO`), and so is picoseconds in a product below 4.02 (`EPOCH_PICOSECONDS_NOT_IN_VERSION`).
- **Breaking.** `RinexObsRepair.repairedText` now throws that same `RinexObsWriteError`, where it was a plain `string` getter, and `RinexObsRepair.toCrinexString()` throws it for a writer refusal. `repairRinexObs` returns the repair whether or not its product can be written.
- **Breaking.** `ObsEpoch.epoch` is `ObsEpochTime | undefined`. It is `undefined` for an event whose epoch fields are blank, which RINEX 2.11 and 3.05 allow and which was refused.
- **Breaking.** `ObsPhaseShift.code` is `string | undefined`: a record naming only its constellation (RINEX 3.05 section 5.2.12) is read, where it used to be refused. `ObsPhaseShift.correctionCycles` is `number | undefined` for a blank correction. New getters: `unrepresentableSatellites` (designators such as `R28`, kept and written back), `coversEverySatellite` and `satelliteCount`. Satellite lists continue past ten satellites.
- **Breaking.** `carrierPhaseRows(i, filter?)` reads epoch `i` with the header in effect at it. `phaseShiftCycles` holds `NaN` where no single correction applies, beside the new `phaseShiftAvailable`, `phaseShiftStatus` (`available` / `unknown` / `ambiguous`) and `phaseShiftCorrections`. From RINEX 4.00, every row is an available 0.
- **Breaking.** Header records an event epoch (flags 2 to 5) carries now take effect for the epochs after it; they used to be kept as text and never applied. `ObsHeader.obsCodes(system)` is the union of every list the file declares, and each epoch's `observations` and `cycleSlips` are index-aligned to it. The new `declaredObsCodes(system)` gives the list in effect. `RinexObs.headerAt(i)` and `RinexObs.headerTimeline()` (`ObsHeaderTimeline`, `ObsHeaderSegment`) give the header in effect at each epoch.
- **Breaking.** Every epoch-index argument (`epoch`, `headerAt`, `observationValues`, `carrierPhaseRows`, `pseudoranges`, `ObsHeaderTimeline.at`, `ObsHeaderTimeline.segmentIndex`) throws a `RangeError` for a negative, fractional, non-finite or out-of-range index. Previously a fractional index was truncated to another epoch.
- **Breaking.** One header block now refuses two records that read as different values for the same label. This applies to:
  - `INTERVAL`, `MARKER NAME/NUMBER/TYPE`, `APPROX POSITION XYZ`, `ANTENNA: DELTA H/E/N`, `ANT # / TYPE`, `REC # / TYPE / VERS`, `OBSERVER / AGENCY` and `SIGNAL STRENGTH UNIT`
  - in the file header only: `RINEX VERSION / TYPE`, `TIME OF FIRST OBS`, `TIME OF LAST OBS`, `LEAP SECONDS` and `# OF SATELLITES`

  Two scale factors for one code and two channels for one GLONASS slot are refused too. The later record used to win. Conflicting phase shifts or GLONASS biases are kept and read as `ambiguous` instead of being refused.

- Flag 6 epochs are read as cycle slips into `ObsEpoch.cycleSlips` and `cycleSlipSatellites`, with `satellites` and `observations` empty, and `rinexObsCycleSlipFlag()` returns the flag. New `ObsEpoch` getters: `observations`, `rcvClockOffsetS`, `epochPicoseconds`, `declaredRecordCount` and `specialRecords` (the records an event carried, verbatim; they used to be discarded).
- New `ObsHeader` getters: `rinex2Types`, `rinex2System`, `programRunByDate`, `comments`, `markerNumber`, `markerType`, `observer`, `agency`, `receiver`, `antenna`, `timeOfLastObsEpoch`, `timeOfLastObsScale`, `declaredSatelliteCount`, `prnObsCounts`, `scaleFactors`, `signalStrengthUnit` and `unretainedHeaderLabels`. `leapSeconds` is an `ObsLeapSeconds` with `bigint` fields and a `timeSystem` that keeps blank and `GPS` distinct. `RinexObs.skippedRecords` is also new.
- `ObsHeader.glonassCodPhsBis` returns the record as written, with `biasM: null` for a blank bias. A header with a blank bias used to be refused. `glonassCodePhaseBias(code)` returns `available`, `none`, `unknown` or `ambiguous`.
- `RinexObs.downgradeToRinex2(version)` returns `{ obs, value, changes }` with every `ObsDowngradeChange`. It throws a `RinexObsWriteError` for what version 2 cannot state: `NOT_VERSION_TWO`, a carrier version 2 has no name for such as BeiDou B1C (`OBSERVABLE_NOT_REPRESENTABLE`), and `LEAP_SECONDS_TIME_SYSTEM_NOT_IN_VERSION`.
- **Breaking.** Version 2 observation codes are read as the signals they name. GPS `C2` below 2.12 reads as L2C rather than `C2C`, BeiDou digits name the band their frequency slot gives, and 2.12 lettered names read as their signals. Galileo and BeiDou are no longer given `P` codes, and a Galileo `C2` is no longer read as E5a.
- The reader takes fixed-column records from their columns. An epoch of 100 or more satellites, a position component of -10,000,000 m and a `PRN / # OF OBS` record laid out as `3X,A1,I2,9I6` now read. A file declaring version 2 while carrying `>` epoch records also reads.
- **Breaking.** The reader refuses values its own fields cannot write back:
  - an `INTERVAL`, position, antenna delta or first/last-observation second below its field's resolution or too wide for its columns
  - a version 2 value wider than `F14.3` or with more than three decimals
  - a version 2 type code wider than two characters
  - a `GLONASS COD/PHS/BIS` code longer than three characters
  - a type-list continuation that continues no list
  - blank epoch fields on an observation or cycle slip record
- `lintRinexObs` no longer reports `OBS-B11` and reports `OBS-B10` for an event whose header records do not read. `ObservationQcReport.notes` gains the `eventHeaderRecordsUnread` kind.

- **Breaking.** A lint finding's `detail` is a typed `RinexLintFindingDetail`,
  a union on `kind` (`OBS_UNRETAINED_HEADER { label }`,
  `OBS_EPOCH_GAP { gapS, intervalS }` and so on, one member per engine
  variant), where it was the engine's debug text. `lintRinexObs`,
  `lintRinexNav` and the repairs' `remaining` are typed `RinexLintReport`.
- `ObservationQcReport` gains `header` (marker, receiver, antenna,
  approximate position, antenna delta, first and last observation times and
  duration) and `systems` (per-system completeness), and `toJson()` includes
  both.
- `simulateScenarioSet(scenario)` keeps the simulated observation set as a
  `ScenarioSimulation`, with `arrays`, `determinismFingerprintHex`,
  `toRinexObservationFile()`, `toRinexString()` and
  `sppObservationsForEpoch(i)`.

### RINEX clock

- **Breaking.** A parsed `RinexClock` keeps every line of its input. `toRinexString()` on an unedited product restates the input byte for byte, line terminators included. It used to write a three-line header, drop every other header record and every non-`AS` record, and write a `GLO` time system as `UTC`.
- **Breaking.** `parseRinexClock` / `loadRinexClock` read `AR`, `CR`, `DR` and `MS` records and refuse one with an unreadable epoch, bias or sigma or a blank name, where such records were skipped. The first line that does not read throws a `RinexClockParseError` whose `detail` is a `RinexClockErrorDetail`, where it threw a plain `Error`. A value beyond a record's declared count is kept in `surplusValues` instead of refused. `parseRinexClockLossy` keeps unread lines verbatim and reports each in `diagnostics`.
- **Breaking.** `TIME SYSTEM ID` reads `GPS`, `GLO`, `GAL`, `QZS`, `BDS`, `BDT`, `IRN`, `UTC` and `TAI`, with `GLO` read as UTC. A file without the record takes the RINEX clock 3.00 default and reports it in `notices`. An `IRN`, unrecognised or conflicting label leaves the product without a time scale, and `clockS` then throws a `RinexClockQueryError`.
- **Breaking.** `ClockEpoch` is a civil label read in the time scale of the product it is queried against. The constructor accepts `23:59:60` on a day that ends with a positive leap second, and `gpsSeconds` is `number | undefined`, `undefined` for such a label. The second is read as the shortest decimal of the number given with every digit kept, so `59.9999996` no longer rounds into the next minute. Record epochs keep every digit their seconds field states.
- **Breaking.** `series`, `seriesFor` and `sampleCount` include samples in every time scale. `ClockSeries.gpsSeconds` holds `NaN` for a sample off the GPS timeline, where such samples used to be dropped. New `ClockSeries` getters: `hasGpsSeconds`, `jdWhole`, `jdFraction`, `epochs` (`RinexClockInstant[]`), `additionalValues` and `timeScale`.
- `clockSAtGpsSeconds` answers QZSST series and throws a `RinexClockQueryError` outside civil years 1 through 9999. On a UTC product, interpolation across a leap second uses elapsed time.
- **Breaking.** `toRinexString()` refuses rather than rounds, throwing a `RinexClockWriteError`. It refuses a value no 19-column field states exactly, an epoch no microsecond seconds text states exactly, and a scale no RINEX clock time system names, GLONASS system time among them (`UNSUPPORTED_TIME_SCALE`). `toRinexStringWithPolicy(policy?)` returns `{ text, value, departures }`, and `{ nearestMicrosecondEpochs: "allow" }` writes an off-grid epoch at the nearest microsecond and reports it as `EPOCH_AT_NEAREST_MICROSECOND`.
- New views: `version`, `layout` (`"v300"` / `"v304"`), `satelliteSystem`, `timeSystem`, `timeSystemStatus`, `timeScale`, `headerRecords()`, `records()`, `recordCount`, `sourceLine(n)`, `skippedRecords`, `diagnostics` and `notices`.
- New edits: `setTimeSystem`, `setRecordValues`, `insertRecord`, `removeRecord`, `retainRecords` and `editRecords`. Each validates the whole change first; a refused edit throws a `RinexClockEditError` and leaves the product unchanged.
- New builders: `RinexClock.fromClockPoints(timeScale, rows)` and `RinexClock.fromSeriesRows(rows)`, which throw a `RinexClockBuildError`.

- **Breaking.** `ClockEpoch.gpsSeconds` and each sample's `gpsSeconds` are the
  double nearest the GPS second count the civil tag states, rounded once. They
  were rounded at each step, so 2026-05-13 00:00:59.9999996 came out one unit
  in the last place high.

### ANTEX

- **Breaking.** `Antenna.daziDeg`, `zenithStartDeg`, `zenithEndDeg` and `zenithStepDeg` are `number | undefined`, `undefined` when the block has no such record. A blank or non-numeric `DAZI` or `ZEN1 / ZEN2 / DZEN` value is refused as `INVALID_FIELD`, where it used to read as `0`.
- **Breaking.** `Antenna.frequencies` lists labels in file order, once per section. 2.1.1 listed each label once, sorted, with a repeated label's last section winning. `pco`, `pcv` and the new `frequency(label)` throw an `AntexLookupError` with `AMBIGUOUS_FREQUENCY` for a label whose sections differ, and `UNKNOWN_FREQUENCY` for an absent label. `pcv` also refuses a zenith outside the block's grid and an empty grid.
- **Breaking.** `loadAntex` throws an `AntexParseError` whose `detail` is an `AntexErrorDetail`, where it threw a plain `Error`.
- **Breaking.** `VALID FROM` / `VALID UNTIL` are read by their `5I6,F13.7` columns with an exact fraction of the second, so `59.9999999` no longer becomes 59. The following are refused as `INVALID_FIELD`: a blank, short or malformed field, and a second of 60, which GPS time does not have. `new AntexDateTime(...)` throws a `RangeError` for a second of 60 and takes an optional seventh `fractionDigits` argument. New getters `fractionDigits` and `nanosecond`; `validAt` compares every digit.
- **Breaking.** Millimetre fields convert to metres as `mm * 1e-3`, the arithmetic of RTKLIB `readantex`, so about one PCO or PCV value in seven moves by one unit in the last place.
- **Breaking.** A PCV row that would put two values on one zenith is refused with `DEGENERATE_GRID`, and a once-per-block record repeated with different content with `REPEATED_RECORD`. Lines outside any record, a `# OF FREQUENCIES` count that disagrees with the sections, and unclosed blocks or sections are counted in the new `Antex.skippedRecords`. Blank PCV cells are kept at their declared zenith positions.
- **Breaking.** `Antex.toAntexString()` throws an `AntexWriteError` whose `detail` is `{ kind: "UNWRITABLE", field, reason, message }`. It throws for field overflow, precision loss, validity seconds no 13-column form with a decimal point states, a malformed frequency label, sample coordinates the reader could not rebuild, and antenna fields that disagree with the retained validity intervals. It writes every record from a retained value and adds none the source did not carry, apart from block and section start and end records.
- New records and lookups:
  - `Antex.header` (`version`, and `pcvType` with `referenceAntenna`), `outerComments`, `antennaBlocks()`, `blockCount`, `antennaIntervals(id)` and `antennaAt(id, epoch)`
  - `Antenna.leadingComments`, `comments`, `calibrations`, `hasFrequencyCount`, `frequencySections()` and `frequency(label)`

  `Antex.antenna(id)` returns the id's latest block.

### SP3

- **Breaking.** `Sp3.toSp3String()` throws an `Sp3WriteError` whose `detail` is an `Sp3WriteErrorDetail` union on `kind`, where it always returned text. It writes a field only when reading its columns back gives the stored value bit for bit. It writes an epoch record only when that record restates the stored instant.
  - A value that would read back as an absence sentinel is refused (`RECORD_READS_AS_ABSENT`).
  - An integer-nanosecond epoch is refused (`EPOCH_REPRESENTATION_UNSUPPORTED`).
  - A satellite with no `01`..`99` token is refused (`SATELLITE_NOT_REPRESENTABLE`), where a PRN of 0 used to be written as `G00`.
- `Sp3WriteErrorDetail` carries each engine `u64` / `i64` as an exact decimal string beside a `number` that is `null` when not exactly representable: `value` / `valueNumber`, `year` / `yearNumber`, `declared` / `declaredNumber`. The writer restates the data-used and file-type descriptors and `%f` bases the product was read with.
- **Breaking.** `loadSp3` now fails on a non-finite value in the first `%f` line's base fields. A `V` record with no matching `P` record is counted in `skippedRecords` rather than dropped silently. Clock-only records survive reading, writing and merging without creating orbit samples.
- **Breaking.** `Sp3AgreementMetric.positionRmsM` and `positionMaxM` are `number | undefined`, `undefined` for a merged cell that carries a clock and no position. `positionMembers` is 0 for such a cell.
- `Sp3MergeReport` states what the merge did not write: `droppedInputEpochs` (input epochs that took no part, each `Sp3DroppedInputEpoch` with `source`, `epochIndex`, `epochJ2000Seconds` and `reason` `"off_target_grid"` or `"not_on_tick_axis"`), `omittedEpochsJ2000Seconds` (union-grid epochs with no accepted cell, which are not written), `arcWithheld` (cells whose preferred source carried no position, as `Sp3MergeFlag`s) and `clockOmissions` (each source clock left out, each `Sp3ClockOmission` with `epochJ2000Seconds`, `satellite`, `source`, `reason` `"datum_not_observable"`, `"preferred_source_without_clock"` or `"no_consensus"`, `preferred` and `cellHasClock`), with `droppedInputEpochCount`, `arcWithheldCount` and `clockOmissionCount`. The epochs of these lists and of every other merge report entry, of `Sp3.predictionSummary()` and of `Sp3ClockReferenceOffset` are reduced to seconds as the engine reduces an SP3 instant. The binding reduced a Julian date with one more rounding, which lands a whole-second epoch of many days a unit in the last place off its second, and gave `NaN` for an integer-nanosecond epoch.
- `Sp3MergeReport.continuity` returns the merge continuity report, `null` when `verifyContinuity` was not requested: `{ attested, defects, pairsChecked, residualsChecked, residualsSkipped, violations, splices }`. Only window verdicts reached it before, and they carried the splices, not the violations inside one contributor's arc.
- A merge continuity violation carries `sources` and `cells`, each `{ epochJ2000S, role, selection }` with `role` `"held_out"`, `"interpolation_node"`, `"pair_end"` or `"repeated_epoch"` and `selection` a `CellSelection` (`{ kind: "single_source", source }`, `{ kind: "precedence", source, members }` or `{ kind: "combined", rule, members }`) or `undefined`. A `ContinuityDefect` carries every field of its kind under the engine's name beside the summary fields: `epochJ2000S` and `occurrences`; `intervalS`, `displacementM`, `impliedSpeedMS` and `boundMS`; or `epochJ2000S`, `precedingJ2000S`, `residualM`, `toleranceM` and `nodeEpochsJ2000S`.
- `Sp3.selectedNodes(satellite, fromJ2000S, throughJ2000S)` and `Sp3MergeReport.continuitySelectedNodes(satellite, fromJ2000S, throughJ2000S)` return the position nodes the interpolations of a satellite in a window select, for a product and for the merged product a merge continuity report holds (`undefined` when `verifyContinuity` was not requested): the nodes window verdicts read.
- `Sp3MergeReport` carries the engine's whole-product and per-epoch agreement: `positionAgreementRmsM`, `positionAgreementMaxM`, `clockAgreementRmsS`, `clockAgreementMaxS`, `singleSourceFraction` and `perEpochAgreement` (`Sp3EpochAgreement` with `epochJ2000Seconds`, `satellites`, `positionRmsM`, `positionMaxM`, `clockRmsS` and `clockMaxS`).
- `mergeSp3` takes `provenance: "summary" | "full"` and `Sp3MergeReport.provenance` returns the per-epoch provenance the engine recorded, `{ mode, cells, transitions, coverage }`, or `null` when it was not requested.
- **Breaking.** `mergeSp3` refuses an option field it does not know with a `TypeError`, as `sp3MergeInputIdentity` does, where it ignored one.
- **Breaking.** `mergeSp3` takes any `targetEpochIntervalS` that is a whole number of the 10-nanosecond ticks an SP3 interval states, as the engine's merge does, where it threw a `RangeError` for an interval that was not a whole number of seconds. The engine refuses any other interval, and the binding throws its refusal as an `Error`. `sp3MergeInputIdentity` still binds whole seconds only; its refusal of any other interval is now the engine's `Error` ("invalid merged-SP3 policy: target epoch interval") where it was a `RangeError`. A zero, negative or non-finite interval is still a `RangeError`.
- **Breaking.** `Sp3MergeReport.continuityVerdict(fromJ2000S, throughJ2000S)` takes the window alone, as the engine's merge verdict does: the report holds the merged product's interpolation nodes, and a violation influences a window when the nodes its interpolations select include the violation's held-out, repeated or pair-end record or straddle a handover between its records. It took the merged `Sp3` first and read its stencil extent; in a merge whose source takes over twelve epochs before its run ends, single-epoch windows were refused from epoch 51 where the selected nodes accept them through epoch 67.

### Terrain and tides

- **Breaking.** A DTED posting holding the null value is now an unknown elevation. Before, a terrain store returned it as a -32767 m height. A `DtedTerrain` or `MmapTerrain` lookup that gives such a posting nonzero weight throws a `TerrainLookupError` whose `detail` is `UNKNOWN_TERRAIN_ELEVATION` with the tile and zero-based posting indices. A query exactly on a known posting next to a null returns that posting, and a neighbouring tile answers on a shared edge.
- **Breaking.** `DtedTerrain` and `MmapTerrain` lookups (`heightM`, `heightMWithOptions`, `orthometricHeightM*`) throw a `TerrainLookupError` whose `detail` is a `TerrainLookupErrorDetail`, where they threw a plain `Error`. The kinds are `UNKNOWN_TERRAIN_ELEVATION`, `NON_WGS84_TERRAIN_TILE`, `MISSING_TERRAIN_TILE`, `INVALID_INPUT`, `PARSE` and `UNKNOWN`. Failed `heightBatch` / `orthometricHeightBatch` entries gain `detail`. An ellipsoidal lookup whose terrain step fails carries the refusal in `detail.terrain`.
- **Breaking.** `DtedTerrain` refuses a tile whose DSI states a horizontal datum other than WGS84 (`NON_WGS84_TERRAIN_TILE`, with `datum` as a `DtedHorizontalDatum`). `dtedTreeToMmapStore` and `writeDtedTreeToMmapStore` refuse such a tile with `NonWgs84Tile`. A blank datum still reads as WGS84.
- **Breaking.** DTED tiles are checked against their UHL metadata, and a tile whose origin disagrees with its file name is refused; it used to read as sea level. A posting below -16000 m other than the null is read as two's complement, as GDAL reads it. Terrain stores built before this release keep the value decoded at conversion.
- **Breaking.** `MmapTerrain.fromBytes`, `fromVec` and `fromPath` refuse an index record whose tile id lies outside the coordinate domain (`TileIdOutOfRange`). They also refuse one whose bounds are not its one-degree cell's edges (`TileBoundsMismatch`, with `field`).
- Terrain-store bilinear lookup agrees bit for bit with raw DTED lookup west of the prime meridian and south of the equator.
- New `parseOceanLoadingBlqBlock(text)`, `parseOceanLoadingBlqBlocks(text)`, `writeOceanLoadingBlqBlock(block)` and `writeOceanLoadingBlqBlocks(blocks)`. They read and write `{ station, amplitudeM, phaseDeg, comments }` blocks in the standard constituent order. Each retained comment and column-order header line is kept with its `placement` (`beforeStation`, `beforeRow` with `row`, or `afterRows`).
- A BLQ column-order header is one of:
  - a `COLUMN ORDER` declaration
  - a line of labels only
  - a comment in which a word `ORDER` is followed by labels to the end of the line

  A header naming a label outside the eleven constituents, repeating one, or holding another count is refused with a `BlqParseError`.

- The BLQ writer throws a `BlqWriteError` with the zero-based `block` index for a block that would not read back unchanged:
  - a station that is empty, holds a line break or surrounding whitespace, or reads as a comment, header or row
  - a non-finite coefficient
  - a comment that is misplaced or would not read as a comment
  - a comment after the rows of any block but the last

### Fixed

- The 2.1.1 documentation of the `MmapTerrain` lookups said a missing tile
  evaluates to `0.0`. A lookup on a missing tile threw in 2.1.1 and throws now,
  as a `TerrainLookupError` with `MISSING_TERRAIN_TILE`; the documentation says
  so.

## 2.1.1 - 2026-09-22

### Fixed

- Engine update: sidereon 2.1.1 / sidereon-core 2.1.1. CODE predicted
  ionosphere maps resolve to the archive AIUB now serves them from: `cod_prd1`
  is `CODE/IONO/PRD/COD0OPSP0D_<date>0000_01D_01H_GIM.INX.gz` and `cod_prd2`
  is `CODE/IONO/PRD/COD0OPSP1D_<date>0000_01D_01H_GIM.INX.gz`. The
  `CODE/IONO/P1/<year>` and `CODE/IONO/P2/<year>` `COD0OPSPRD` trees they were
  read from stopped receiving issues after 2026-09-21 and are now empty, so
  every predicted-IONEX URL `distributionLocation` and
  `predictedIonexLineCandidates` returned pointed at an object that no longer
  exists. For the dates both layouts carried the objects decompress to the
  same bytes.
- The two predicted lines now carry distinct official filenames, so
  `productIdentity("cod_prd1", ...)` and `productIdentity("cod_prd2", ...)`
  for one map date differ in `officialFilename` as well as in
  `predictionHorizonDays` and `cacheKey`.
- `newestPublishedProduct` and `resolveFirstPublishedPredictedIonex` attribute
  only objects under `CODE/IONO/PRD/` to a predicted line, not the rolling
  copies CODE keeps at the tree root.
- The JavaScript API is unchanged.

## 2.1.0 - 2026-09-05

### Added

- Configurable SP3 coverage-gap interpolation policy (`gapThresholdFactor`, default 1.5):
  - `loadSp3(bytes, gapThresholdFactor?)` loads SP3 products with an explicit gap threshold factor.
  - `Sp3.gapThresholdFactor` reads the active factor; `Sp3.withInterpolationOptions(factor)` returns a copy with the updated policy.
  - `Sp3.checkContinuity(..., gapThresholdFactor?)` and `Sp3.continuityVerdict(..., gapThresholdFactor?)` accept an optional gap threshold factor override.
  - `mergeSp3` accepts `options.verifyContinuity.gapThresholdFactor` to configure continuity verification.
  - `preciseEphemerisSamplesFromSamples(samples, gapThresholdFactor?)` preserves or overrides the factor; `PreciseEphemerisSampleSource.gapThresholdFactor` and `withInterpolationOptions(factor)` inspect and update it.
  - `PreciseEphemerisInterpolant.fromSp3(sp3, gapThresholdFactor?)`, `fromSamples(samples, gapThresholdFactor?)`, and `fromPreciseEphemerisSamples(source, gapThresholdFactor?)` accept an optional factor; `PreciseEphemerisInterpolant.gapThresholdFactor` and `withInterpolationOptions(factor)` inspect and update it.
  - `Sp3.preciseInterpolantArtifactBytes(gapThresholdFactor?)` and `PreciseInterpolantArtifact.gapThresholdFactor` serialize and inspect precomputed artifacts with the interpolation policy.

### Changed

- Engine update: sidereon 2.1.0 / sidereon-core 2.1.0. Additive upstream release: the SP3 coverage-gap threshold is now a validated, product-carried policy (`Sp3InterpolationOptions`, default 1.5 and bit-identical to before), the SP3 window-scoped continuity reach is derived from the interpolator's actual selectable node spans, and RINEX 4 CNAV week/TOW round trips are stable at the week boundary.

## 2.0.0 - 2026-09-03

- **Breaking (upstream):** sidereon 2.0.0 / sidereon-core 2.0.0. Public input
  structs are `#[non_exhaustive]`, so they are built through `Default`/`new`
  plus field assignment, and `terrain`, `ionex::tec_grid` and
  `astro::propagator::dense_output` return typed error enums. Error message
  text is unchanged, so the strings this package surfaces to JavaScript are
  the same.
- The JavaScript API is unchanged.

## 1.4.1 - 2026-08-30

### Changed

- Engine update: sidereon 1.4.1 / sidereon-core 1.4.1 with
  trust-region-least-squares 0.11.0. Portable numerics now cover
  transcendental math, nalgebra decompositions, dynamic products, and fused
  multiply-add, keeping native results bit-identical; fit optimality and
  evaluation counts retain the 1.3.3 results where the fit path is unchanged.

## 1.3.3 - 2026-08-30

### Changed

- Engine update: sidereon 1.3.3 / sidereon-core 1.3.3. Archive-listing parsing
  is no longer quadratic (154 s to 0.23 s on AIUB's ~426k-row listing), and
  transcendental math is bit-identical across x86_64 and arm64. A large
  listing still parses synchronously on the calling thread; run it in a Web
  Worker when the caller must stay responsive. No interface API changes.

## 1.3.1 - 2026-08-29

### Changed

- Engine update: sidereon 1.3.1 / sidereon-core 1.3.1. This release keeps the
  shared release number across the language interfaces, which ships the Go
  interface relicense from Apache-2.0 to MIT. No interface API changes.

## 1.3.0 - 2026-08-29

### Changed

- Engine update: sidereon 1.3.0 / sidereon-core 1.3.0. This release keeps the
  shared release number across the language interfaces, which now include a Go
  interface. No interface API changes.

## 1.2.0 - 2026-08-28

### Added

- Calendar second-of-day and fractional day-of-year helpers, the five
  covariance-6 conversion/interpolation/ECI-RTN helpers, lenient NAV parsing
  with skipped-block diagnostics and arbitrary record-list encoding, RINEX
  observation-code and version-aware frequency/wavelength lookups, and the
  SBAS EMS and RTKLIB text-log parsers.

### Changed

- Engine update: sidereon 1.2.0 / sidereon-core 1.2.0, which corrects lenient
  RINEX 4 CNAV decoding and RTKLIB SBAS wire-form preservation.

## 1.1.1 - 2026-08-26

### Changed

- Engine update: sidereon 1.1.1 / sidereon-core 1.1.1, the coordination
  release restoring the shared release number across the language interfaces.
  No numerical, algorithmic, or API changes.

### Fixed

- `THIRD-PARTY-NOTICES.md` names the vendored tide-source snapshot
  consistently (sidereon-core 0.36.3, byte-identical to the 0.35.0 sources).
  No API changes.

## 1.1.0 - 2026-08-24

### Added

- `locateSource` accepts `includeInfluence` (default `true`). Setting it to
  `false` skips the per-sensor leave-one-out re-solves and returns an empty
  `perSensorInfluence` array while keeping every other output bit-identical.
- `closedFormInitialGuess` exposes the Schau-Robinson spherical-intersection
  seed. `chanHoInitialGuess` remains available as a deprecated alias.

### Changed

- Source-sensor influence `score` is now
  `max(abs(residualS), abs(leaveOneOutResidualS)) / timingSigmaS`, falling back
  to the full residual when a leave-one-out solve is unavailable. Robust-loss
  downweighting is reported separately in `lossWeight`.

## 1.0.1 - 2026-08-22

### Changed

- engine update: sidereon-core 1.0.1 with trust-region-least-squares 0.10.0 (unified fail-closed HostNumerics backend seam; host power dispatch reproduces NumPy's stride-0 scalar-exponent fast paths bit-for-bit). No interface API changes.

## 1.0.0 - 2026-08-21

Sidereon 1.0.0 across every interface; additions arrive without breaking
existing callers from here.

### Added

- Exact-cache single-flight opens in the browser cache (IndexedDB
  transaction election; liveness rules stay in Rust).
- Window-scoped continuity verdicts (`Sp3.stencilExtent`,
  `continuityVerdict`, merge-report equivalent) and `nextIssueDue`.

### Changed

- Engine pinned to `sidereon-core` 1.0.0.

## 0.39.1 - 2026-08-11

### Fixed

- DTED terrain lookups compute the grid cell and intra-cell fraction in
  exact integer arithmetic (engine fix): the binary64 scaling product
  rounded away up to 4096 ULP of the fraction and could flip a
  coordinate strictly below a posting into the next cell's stencil.
  No API change; heights at dyadic-exact coordinates are byte-identical.

### Changed

- Engine pinned to `sidereon-core` 0.39.1.

## 0.39.0 - 2026-08-10

### Added

- `MmapTerrain.fromPathAttested` / `PreciseInterpolantArtifact` attested
  opens (Node), `digestProvenance` getters, and `verify()` escalation,
  mirroring the engine's attested-open contract. Claims are u64 BigInt;
  malformed claims throw, never silently fall back to hashing.

### Changed

- Engine pinned to `sidereon-core` 0.39.0.

## 0.38.0 - 2026-08-09

### Changed

- Engine pinned to `sidereon-core` 0.38.0.

  The engine's new `mmap` feature is deliberately **not** enabled here:
  memory mapping has no meaning in a WebAssembly sandbox, which has no
  filesystem to map. The wasm interface is unaffected by the change.

## 0.37.0 - 2026-08-09

### Added

- `Sp3.checkContinuity(orbitClass, residualToleranceM)` attests that a
  parsed or merged product is physically continuous, or reports each
  violation with its epochs and magnitude. Two checks with different jobs:
  a physical earth-fixed speed gate whose bound is a true upper bound for
  the orbit class, so it cannot false-positive and catches gross
  corruption; and a hold-out interpolation residual, which supplies the
  sensitivity a speed gate structurally cannot - adjacent GNSS MEO epochs
  are hundreds of kilometres apart, so a metre-scale splice moves the
  implied speed by a fraction of a percent. Reports rather than refuses.

### Changed

- Engine pinned to `sidereon-core` 0.37.0.

## 0.36.2 - 2026-08-04

- Builds against `sidereon` and `sidereon-core` 0.36.3: `parseArchiveListing`
  accepts AIUB whole-tree CSV rows with spaces in unrelated object paths
  instead of rejecting the entire live 426k-row listing over one such row.
  Found by downstream 0.36.1 verification. Vendored tides source relabeled
  to the matching engine version (bytes unchanged).

## 0.36.1 - 2026-08-04

- Builds against `sidereon` and `sidereon-core` 0.36.1 (version-alignment
  engine release; no engine changes), and the vendored IERS-derived tides
  source under `third_party_source/` is relabeled to the matching engine
  version - its bytes are identical to the 0.35.0 copies.

- Merge-provenance identity inputs now accept the `WUM` publisher token and
  the `near_real_time` solution class introduced by core 0.36.0, so
  `wum_nrt` artifacts round-trip through `sp3MergeInputIdentity`. 0.36.0
  rejected them at identity parsing.

## 0.36.0 - 2026-08-04

- Adds the publication-lag resilience surface over core 0.36.0:
  `predictedIonexLineCandidates` (the opt-in CODE `P1`/`P2` cross-line walk
  for one map date - never a neighboring day's map, each candidate keeping
  its own line identity), `parseArchiveListing` (closed dialect detection:
  an unrecognizable listing body throws, never a best-effort empty result;
  `observedAt` is the archive-reported modification text, verbatim),
  `newestPublishedProduct`, `publicationListingUrls` (bounded, at most two
  URLs, newest directory first), `publishedIssueAgeMinutes`, and
  `resolveFirstPublishedPredictedIonex`. Browser and Node callers own the
  fetch itself.
- The Wuhan MGEX near-real-time orbit line (`wum_nrt`, hourly `WUM0MGXNRT`
  02D/05M over anonymous FTP, archive-verified from 2024-07-03) flows
  through the catalog surface, including the `near_real_time` solution
  class and the `WUM` publisher token in merge provenance.
- Builds against `sidereon` and `sidereon-core` 0.36.0. The positioning and
  orbit numerical kernels are unchanged.

## 0.35.0 - 2026-07-24

- RINEX observation QC now treats a source `INTERVAL` of zero as
  standards-compatible unavailable metadata. `lintRinexObs` reports the
  informational `OBS-H19`; default `observationQc` infers cadence from regular
  epochs when possible and otherwise reports an unresolved interval. Explicit
  zero, negative, or non-finite caller overrides remain errors.
- Negative parsed source cadence metadata is reported separately as `OBS-H20`
  and is likewise excluded from QC calculations. Non-finite RINEX text remains
  a parse error; programmatically constructed non-finite headers receive
  `OBS-H20` in the core.
- When interval repair is requested, `repairRinexObs` replaces an unavailable
  source `INTERVAL` with an inferred cadence, or removes the record when
  cadence cannot be resolved.
- Adds `ObservationQcReport.lintFindings`, so QC consumers can inspect the
  compact core lint summary without making a separate lint call.
- Builds against `sidereon` and `sidereon-core` 0.35.0. Positioning and orbit
  propagation numerical kernels are unchanged.

## 0.34.0 - 2026-07-21

- Adds `supportedSamples`, returning the core's complete date- and issue-aware
  cadence set as a JavaScript array. `productIdentity` enforces that same set,
  including the GFZ ultra-rapid overlap and ESA ultra-rapid issue transition.
- Adds the `Sp3ContentStartConvention` enum,
  `sp3ContentStartConvention`, and `sp3ContentStartOffsetSeconds` with strict
  issue validation. Historical GFZ ultra-rapid identity-derived exact requests
  now inherit the cataloged one-day content-start offset, including across a
  GPS week boundary.
- Exact SP3 parsing now inherits the core's complete-record terminal validation:
  standards-compatible ASCII-space padding and LF/CRLF endings are accepted,
  while malformed, missing, premature, or followed-by-data `EOF` records still
  fail closed. The shared cross-interface corpus exercises all accepted and
  rejected forms through `parseExactSp3`; numerical behavior is unchanged.
- Caller-built exact identities now reject a span that is syntactically valid
  but not cataloged for that product family. This is an integrity-policy change
  only; JavaScript/TypeScript APIs and numerical calculations are unchanged.
- Builds against `sidereon` and `sidereon-core` 0.34.0.

## 0.33.1 - 2026-07-20

- Node ESM and CommonJS now both select the synchronous Node build; browser and
  bundler imports continue to select the fetch-initialized web build. Release
  checks install the packed tarball and compile and execute clean consumers for
  all three resolution paths.
- The legacy `@neilberkman/sidereon/types` subpath now has a harmless runtime
  target while preserving its type-only declaration target.
- The npm package now includes `THIRD-PARTY-NOTICES.md`, complete Apache-2.0,
  ISC, ERFA, SciPy, and IERS license texts, and the exact public
  `sidereon-core` 0.33.1 non-test tide sources required for the distributed
  IERS-derived routines.
- Adds product-aware solution classification and date-aware default sampling,
  including the historical GFZ rapid and ultra-rapid cadence changes and the
  issue-sensitive ESA ultra-rapid transition.
- Preserves both official IGS final-SP3 naming eras and exposes legacy CDDIS
  Unix-compress (`.Z`) packaging without substituting another product.
- Rejects SP3/clock dates before each evidenced family start, including the
  CODE ultra long-name boundary, and rejects unmodeled pre-week-2238 CDDIS
  long-name SP3/IONEX locations. ESA `ESA0MGNFIN` final SP3 remains direct-only
  instead of being substituted at CDDIS.
- Adds `ExactSp3Request`, `parseExactSp3`, and `validateExactSp3`, accepting
  both official half-open and inclusive grids while rejecting malformed,
  irregular, cadence-mismatched, span-mismatched, and identity-invalid bytes.
- Exposes the independently declared SP3 epoch count and start epoch.
- Adds `unix_compress` to merged-SP3 provenance without changing the existing
  `none` and `gzip` spellings.
- Builds against `sidereon` and `sidereon-core` 0.33.1 and
  `trust-region-least-squares` 0.9.2.

## 0.32.0 - 2026-07-18

- Adds `parseNavcenAt` and `mergeNavcenAt` for deterministic NAVCEN usability
  decisions at explicit UTC Unix microseconds supplied as JavaScript `bigint`.
  Assessments preserve NANU type,
  subject, raw Outage Start text, evaluation time, and parsed/unparseable/not-
  applicable interval provenance.
- Keeps `parseNavcen` and `mergeNavcen` unchanged for compatibility. The new
  path applies active forecasts only on their validated half-open intervals and
  additionally recognizes active `UNUSUFN` notices as immediately unusable.
- Builds against `sidereon` and `sidereon-core` 0.32.0.

## 0.31.2 - 2026-07-16

- Returns canonical contributors and ordered precedence contributors alongside
  the merged-SP3 stable ID.
- Rejects artifact byte lengths that are not positive exact JavaScript safe
  integers and enforces whole-second target epoch intervals.
- Adds the shared literal provenance fixture and builds against `sidereon` and
  `sidereon-core` 0.31.2.

## 0.31.0 - 2026-07-16

- Adds `sp3MergeInputIdentity`, which validates complete exact SP3 artifact
  records plus the full merge policy and returns the shared versioned stable
  identity. Incomplete, malformed, mismatched, duplicate, non-SP3, and unknown
  fields fail closed.
- Builds against `sidereon` and `sidereon-core` 0.31.0.

## 0.30.0 - 2026-07-16

- Exposes analysis center, parsed format version, and the canonical all-field
  cache key on exact product identities.
- Adds the shared schema-v3 commit builder and verifier, binding the full
  identity, explicit source, and all immutable byte objects.
- Adds `@neilberkman/sidereon/exact-cache`, using Web Locks for bounded
  same-origin tab/worker coordination and one strict-durability IndexedDB
  transaction for atomic immutable-entry publication.
- Builds against `sidereon` and `sidereon-core` 0.30.0.

## 0.29.2 - 2026-07-16

- Adds `GnssExactProductSet`, a fail-closed gate for a declared exact identity
  inventory. Empty declarations, duplicates, missing products, and undeclared
  products are rejected.
- Preserves prediction-tier identity during exact-set comparison. SP3
  observed/predicted timing remains available from the parser's authoritative
  record-flag summary.
- Builds against `sidereon` and `sidereon-core` 0.29.2.

## 0.29.1 - 2026-07-15

- Derives CODE predicted IONEX P1 and P2 direct locations from their current
  official tier-specific HTTPS directories, including identity-year rollover.
- Keeps same-filename P1 and P2 exact product cache keys distinct.
- Builds against `sidereon` and `sidereon-core` 0.29.1.

## 0.29.0 - 2026-07-15

- Adds pure exact GNSS product identity and explicit distribution-location
  derivation for direct archives, NASA CDDIS/Earthdata, local files, and
  in-memory input. The WASM package performs no hidden network or credential IO.
- Builds against `sidereon` and `sidereon-core` 0.29.0.

## 0.28.1 - 2026-07-15

- Builds against `sidereon` and `sidereon-core` 0.28.1, inheriting the repaired
  official HTTPS source for CODE ultra-rapid products and the symmetric RTK
  candidate-selection fixes.

## 0.28.0 - 2026-07-13

- Adds per-cell SP3 precedence, optional deterministic outlier rejection,
  clock-outlier report access, and observed/predicted epoch summaries.
- Builds against `sidereon` and `sidereon-core` 0.28.0.

## 0.27.1 - 2026-07-13

- Builds against `sidereon` and `sidereon-core` 0.27.1.
- Rejects finite LAMBDA ambiguity inputs outside the signed 64-bit integer
  search domain with a `RangeError`, instead of returning saturated integers
  and non-finite scores.

## 0.27.0 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.27.0.
- Adds `GeoidGrid.fromProjEgm96Gtx` for PROJ's public EGM96 15-arcminute GTX
  grid.
- Adds `GeoidGrid.undulationProjRad` with explicit fused-versus-separately
  rounded arithmetic and typed `RangeError` coordinate failures. Existing geoid
  lookup functions retain their previous bits.

## 0.26.1 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.26.1.
- Fixes a process/VM denial of service when parsing malicious RINEX 2
  observation input with an oversized declared epoch satellite count. npm
  releases 0.11.1 through 0.26.0 are affected; upgrade to 0.26.1 or later.

## 0.26.0 - 2026-07-12

- Builds against `sidereon` and `sidereon-core` 0.26.0.
- Removes `updateOpts.innovationScreen` and the per-epoch `innovationScreen`
  result. The underlying sequential RTK screen was unsound and was removed from
  core 0.26.0; this is an intentional breaking JavaScript interface change.
- Inherits the core fix that keeps near-polar TEC coordinates finite.
