# Differences from the reference implementation

Documented disagreements with a reference implementation, each with a statement of which answer is correct and why, anchored to authoritative test data where possible. Every reference number is version-stamped.

**Definitions:**
> **Tier 1:** authoritative test data<br>
> **Tier 2:** reference implementation<br>
> **Comparison tolerance:** the agreement threshold the comparison suite asserts between Geodesia and the reference implementation (1e-8 m unless stated)<br>
> **Ulp:** unit in the last place<br>
> **JHS formulas:** Krüger's series for the transverse Mercator, as stated in EPSG Guidance Note 7-2

## DIV-001: The 7-parameter Helmert inverse

**Reference:** C PROJ 9.6.2 via `cct` (process backend), `+inv +proj=helmert ... +convention=position_vector`.

**Observation.** Both implementations agree on the forward map to 1e-10 m (the linearized rotation matrix, verified on the GIGS 5203 stress parameters at (3771793.97, 140253.34, 5124304.35)). On the inverse they diverge: for input p, Geodesia returns x such that forward(x) reproduces p to under 1e-9 m; PROJ's inverse returns a point that the agreed forward maps 5.3e-5 m away from p (components +5.292e-5, -2.592e-5, -1.825e-6). The magnitude and structure match applying the negated-rotation linearized matrix in place of the exact inverse. This leaves a residual of order r^2 |X|, second order in the rotations, without sign-reversal's translation-coupled first-order term (which errs by 1.2e-2 m on the same input).

**Caution for reproducers.** A single PROJ pipeline containing a step followed by its own inverse reports an exact round trip; PROJ cancels the pair before executing. The divergence is visible only when forward and inverse run as separate invocations.

**Which answer is correct, and why.** Geodesia's. The forward map is the method's definition, and the two implementations agree on it to 1e-10 m; an inverse is correct exactly insofar as the agreed forward returns its output to the input. Geodesia's exact solve does (sub-nanometer); PROJ's does not (5.3e-5 m under these parameters). Tier-1 agrees at its own resolution. GIGS's published round-trip tolerance (0.006 m) is met by both the exact solve and PROJ's transpose-style inverse but not by sign-reversal (1.7e-2 m), so GIGS cannot distinguish the first two. The forward-map argument can, and it is exact arithmetic, not tolerance.

**Status.** No action for the reference; the comparison suite's inverse characterization test accepts either an exactly-inverting reference or one within the derived r^2-ceiling, and fails on any third behavior. Re-measure when the pinned reference version changes.

**Acknowledgment:** GIGS Test Dataset v2.1 © International Association of Oil and Gas Producers (IOGP), used under the GIGS Terms of Use v2.1. IOGP's ownership is acknowledged. These results do not constitute an endorsement by IOGP.

## DIV-002: The Mercator (variant A) inverse

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+inv +proj=merc`.

**Observation.** The forward maps agree within the 1e-8 m comparison tolerance over the domain-scoped samples. On the inverse they diverge by up to 1.1e-5 m (measured over the Guidance Note 7-2 Makassar / NEIEZ example parameters, including a 15,000,000 m northing). Geodesia computes the closed-form series for the conformal-to-geodetic latitude exactly as EPSG Guidance Note 7-2 publishes it (IOGP Report 373-07-2, July 2026 edition, coefficients verified against the note's own text), while PROJ inverts the forward iteratively to machine precision.

**Which answer is correct, and why.** Both are correct to their own statements, and the divergence is fully characterized. It is the published series' truncation, measured globally at 1.951e-12 rad on WGS 84 (1.12e-10 degree, 0.0125 mm of ground; 20,000 points per ellipsoid of Geodesia's inverse against an exact inversion of the isometric latitude, worst near 13 degrees of conformal latitude, recorded in the kernel documentation). Geodesia deliberately implements the authority's published closed form, a fixed operation sequence with a published accuracy, rather than an iterative inverse, which would put convergence behavior in Geodesia. The comparison suite asserts the divergence stays inside the measured ceiling (2e-5 m asserted); anything larger is a defect to triage, not truncation.

**Status.** Standing, by design; re-measure when the pinned reference version changes. Copied figures carry these stamps: PROJ 9.6.2 via the proj crate =0.31.0 (library backend), geodesia 0.2.0, GIGS v2.1.0 (EPSG Dataset 10.019), 2026-12-08.

## DIV-003: Transverse Mercator, fourth-order JHS versus the reference's higher-order Krüger evaluation

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+proj=tmerc +algo=poder_engsager` (the algorithm is named, never defaulted).

**Operations.** `transverse-mercator-forward`, `transverse-mercator-inverse` (EPSG:9807, the OSGB36 / British National Grid example parameters on Airy 1830).

**Observation.** Geodesia computes GN 7-2's JHS statement, Krüger's series to fourth order in n (coefficients verified against the note's own text); the named reference algorithm evaluates the same series family to higher order. They diverge by Geodesia's characterized truncation, under 2.0e-6 m at the near-meridian samples and under the characterization sweep's 6.0e-4 m band ceiling across the band, growing with the conformal distance exactly as the truncation does.

**Which answer is correct, and why.** The higher-order evaluation is nearer the exact mapping; Geodesia's answer is correct to its own published statement, whose truncation is measured against tier-1-grade evidence rather than against the reference implementation. The anchored exact transverse Mercator reference (Thompson/Lee per Karney 2011, reproducing Karney's CC0 test set to 7.455 nm forward and 8.364 nm reverse over the 258,000 used rows against the published 9 nm ceiling) adjudicates the characterization sweep, and the reference comparison confirms the same story. Geodesia deliberately implements the authority's published statement, the one the formula-identity fitness note names, rather than a higher-order series the note does not state.

**Status.** Standing, by design; re-measure when the pinned reference version changes. Copied figures carry these stamps: PROJ 9.6.2 via the proj crate =0.31.0 (library backend), geodesia 0.2.0, GIGS v2.1.0 (EPSG Dataset 10.019), TMcoords.dat md5 91b817eae34aef3cd8d67b5a4e8e798f, 2026-12-08.

## DIV-004: The Mercator (variant A) forward near the pole

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+proj=merc` with Geodesia's carried `+a` and `+es` (the Guidance Note 7-2 Makassar / NEIEZ example parameters: Bessel 1841, k0 = 0.997, FN = 900000 m).

**Observation.** Along the approach to both poles (90 - 10^-k degrees, k = 0 to 8 at half-decade steps, two longitudes; 68 samples) the forwards differ by up to 2.85 m of northing, beyond the 1e-8 m comparison tolerance at all 68 samples, the difference growing as the inverse of the distance to the pole.

**Which answer is correct, and why.** Geodesia's, at every sample. Judged against the exact northing of the defining CRS (exact flattening, exact degree-to-radian conversion, 300 bits), Geodesia is nearer at all 68, with a worst error of 2.3e-8 m, a few units in the last place of the northing, against the reference's 2.850 m at 1e-8 degree from the pole. The isometric latitude's derivative grows as sec(lat), so an evaluation that converts the latitude itself to binary64 radians hands that unbounded derivative the conversion's rounding, about 1.3e-7 m of northing divided by the distance from the pole in degrees, the whole observed difference. The reference evaluates that way. Geodesia evaluates through the colatitude d = 90 - |lat| from 45 degrees poleward, which is exact by Sterbenz's lemma, so the conversion rounding enters damped (by at most 1.111) instead of amplified, leaving only final rounding; its per-point error is tested against a bound derived from the operations, not fit to the data.

**Status.** Standing; re-measure when the pinned reference version changes. Stamps: PROJ 9.6.2 via the proj crate =0.31.0 (library backend), geodesia 0.2.0, math: elementa 0.1.3, exact table mercator_near_pole (mpmath 1.4.1, 300 bits), 2026-12-08.

## DIV-005: The Popular Visualisation Pseudo Mercator forward near the pole

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+proj=webmerc` on the WGS 84 sphere radius.

**Observation.** Along the same 68-sample approach the forwards differ by up to 2.86 m of northing, beyond the 1e-8 m comparison tolerance at all 68 samples, the difference growing as the inverse of the distance to the pole.

**Which answer is correct, and why.** Geodesia's, at every sample, for the reason recorded at DIV-004: both compute asinh(tan lat), but the reference takes the tangent of the latitude converted to binary64 radians, whose rounding the pole amplifies to 2.859 m at 1e-8 degree from the pole, while Geodesia evaluates through the exact colatitude and stays within 1.2e-8 m of the exact northing everywhere on the approach.

**Status.** Standing; re-measure when the pinned reference version changes. Stamps as DIV-004.

## DIV-006: Lambert Conic Conformal (2SP) with equal standard parallels

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+proj=lcc` with `+lat_1` equal to `+lat_2`.

**Observation.** The reference accepts a two-parallel definition whose standard parallels are equal and computes coordinates for it, as its published source states, by taking the cone tangent at that parallel. Geodesia refuses the definition at construction with the equal-parallels reason, which names Lambert Conic Conformal (1SP), EPSG:9801, as the tangent-cone method.

**Which answer is correct, and why.** Geodesia's refusal. EPSG Guidance Note 7-2 (IOGP Report 373-07-2, July 2026 edition) defines the two-parallel cone constant as a ratio that is 0/0 when the parallels are equal, so the method is undefined there; the authority's tangent cone is the one-parallel method, which Geodesia computes when the definition is stated that way. The reference's coordinates are the limit of the two-parallel formula, a definition the authority does not state, and they are returned without any mark that the definition was undefined. The registry release carried by geodesia-epsg holds one such definition, EPSG:11631, which the registry deprecated for an error in its second standard parallel; computing it would return plausible coordinates from a recorded parameter error.

**Status.** Standing, by design. Stamps: PROJ 9.6.2 via the proj crate =0.31.0 (library backend), geodesia 0.2.0, EPSG Dataset 13.108, 2026-12-08.

## DIV-007: The Lambert Conic Conformal forward on a near-cylinder cone

**Reference:** C PROJ 9.6.2 via the proj crate =0.31.0 (library backend), `+proj=lcc` with a one-parallel definition whose origin is 1e-5 degree from the equator (scale factor 1, the Australian National Spheroid by `+a` and `+rf`).

**Observation.** Over five samples spanning the cone, the forwards differ by up to 4.3e-3 m, beyond the 1e-8 m comparison tolerance.

**Which answer is correct, and why.** Geodesia's. Against a 250-bit evaluation of the authority's literal statement of the method, Geodesia's forward on this cone is within one ulp of each grid coordinate; the literal binary64 evaluation loses 4.1e-3 m of northing there. On a cone this close to a cylinder the literal northing subtracts two nearly equal radii of about 3.7e13 m, where one ulp is 7.8e-3 m, so their rounding becomes the result's error. Geodesia evaluates the northing in a form proven algebraically identical to the authority's (an expm1 of the scaled isometric-latitude difference and a half-angle term), which carries no such cancellation, and its per-point error is tested against the 250-bit reference, not fit to the reference implementation.

**Status.** Standing; re-measure when the pinned reference version changes. Stamps: PROJ 9.6.2 via the proj crate =0.31.0 (library backend), geodesia 0.2.0, math: elementa 0.1.3, table lcc_stress (mpmath 1.4.1, 250 bits), 2026-12-08.
