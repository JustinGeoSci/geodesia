# Geodesia Tolerance Report

Geodesia 0.1.0. Every operation this release computes, with its accuracy class, its fitness notes, and its measured behavior, meaning agreement with authoritative test data, agreement with a reference implementation, round-trip behavior, domain boundaries, and the exact refusal raised at each boundary. Every number is version-stamped (see Stamps); a copied number carries its stamps along. Agreement figures are stated in meters, or in the angular equivalent with the unit named.

Two separations hold throughout (D28, D31). First, reference agreement is a comparison check, not the accuracy claim: each operation's accuracy statement stands on its own. Second, an accuracy statement has two dimensions, agreement with the method's definition (the accuracy class), and fitness of the method itself for a purpose (the fitness notes, stated in words, never as numbers).

**Definitions.**
> **Arbiter:** authoritative test data: worked examples from EPSG Guidance Note 7-2, GIGS conformance datasets, and published high-accuracy reference datasets. Where any implementation disagrees with these, the implementation is wrong.<br>
> **Reference:** C PROJ, reached as a separate implementation. Disagreements beyond the comparison tolerance are recorded in DIVERGENCES.md with a statement of which answer is correct and why.<br>
> **Definitionally exact:** every step computes its method's defining formula with no approximation beyond binary64 arithmetic itself. A statement about the definitions, never "plus or minus zero meters": implementation agreement is what this report characterizes.<br>
> **Ulp:** unit in the last place.<br>
> **JHS formulas:** Krüger's series for the transverse Mercator, as stated in EPSG Guidance Note 7-2.

## Summary

| Operation | Accuracy class | Fitness notes | Headline figures |
|---|---|---|---|
| Axis Order Reversal (2D), EPSG:9843 | Definitionally exact | (none) | Reference: exact (0 delta) |
| Axis Order Reversal (Geographic3D horizontal), EPSG:9844 | Definitionally exact | (none) | Reference: within 1e-8 m |
| Height Depth Reversal, EPSG:1068 | Definitionally exact | (none) | Reference: within 1e-8 m |
| Unit conversion (per axis) | Definitionally exact | (none) | Reference: within 1e-8 m |
| Geographic/geocentric conversions, EPSG:9602 | Definitionally exact | (none) | Whole-domain inverse figure 3.0e-16 rad; round trip within 2e-8 m |
| Geocentric translations, EPSG:1031 | Stated (per parameter set) | (none) | Worked example within 0.011 m of its 0.01 m print |
| Position Vector transformation, EPSG:1033 | Stated (per parameter set) | exact 7-parameter inverse | GIGS 5203 part 2 at published tolerances; round trip within 1e-7 m |
| Coordinate Frame rotation, EPSG:1032 | Stated (per parameter set) | exact 7-parameter inverse | GIGS 5204 part 2 at published tolerances; round trip within 1e-7 m |
| Mercator (variant A), EPSG:9804 | Definitionally exact | series inverse | Forward within 2.4e-8 m of the exact northing everywhere; inverse truncation 1.951e-12 rad on WGS 84 |
| Popular Visualisation Pseudo Mercator, EPSG:1024 | Definitionally exact | visualization convention | Forward within 1.3e-8 m of the exact northing everywhere; round trip within 1e-9 degree |
| Transverse Mercator (JHS), EPSG:9807 | Definitionally exact | series inverse; JHS formula identity | Band truncation 1.096e-5 m on WGS 84 against an exact reference; round trip within 2.5e-10 degree |

## Axis order, height-depth, and unit operations

**Accuracy.** Definitionally exact. Reordering, sign reversal, and vetted unit factors introduce no arithmetic beyond one multiplication per converted axis.

**Agreement.** Reference: Axis Order Reversal (2D) exact (0 delta) on structured samples through the library backend; the three-dimensional structural operations and vertical unit conversions within the 1e-8 m comparison tolerance through the cct process backend. Hand-computed values are asserted in the engine's own suite.

**Domain.** Total over finite input. Non-finite input refuses with the typed non-finite-input error naming the axis.

## Geographic/geocentric conversions (EPSG:9602)

**Accuracy.** Definitionally exact; the inverse is the Vermeille (2011) closed form, doi:10.1007/s00190-010-0419-x.

**Arbiter.** The GN 7-2 worked example to its 0.01 m print, both directions; GIGS 5201 (27 points) to published precision with the derived input-propagation term; the Vermeille paper's Diomede longitude cases.

**Reference.** Within the 1e-8 m comparison tolerance, both directions, over structured samples (cct backend).

**Round trip.** Within 2e-8 m, poles and domain edges included. The GIGS 5201 iterated round-trip test (1,000 iterations of forward and reverse at the dataset's first and last points) measured worst drift 2.6e-8 m at the first point and an exact fixed point (zero drift) at the last.

**Whole-domain inverse figure.** One figure from the Earth band to the magnitude bound min(a 2^168, 2^511) m, against an independent 300-bit reference over 26,910 points: angular position error within 3.0e-16 rad and height error within 4.5e-16 of the distance from the center (measured 2.935e-16 rad and 4.367e-16, the curve flat in magnitude at the output-rounding floor). The error distribution carries a somewhat heavier tail for magnitudes beyond 3.2e7 m, within the same figure.

**Domain and refusals.** The forward refuses latitudes beyond ±90 degrees (the typed out-of-domain error, since beyond them the value is not a latitude) and wraps longitude into (−180, 180], in-range values untouched bit for bit. The inverse refuses the singular disc (Z = 0, horizontal radius at most a e², about 42.7 km around the Earth's center), where geodetic latitude is not single-valued, and refuses coordinate magnitudes beyond min(a 2^168, 2^511) m, the bound under which every intermediate is proven finite; the bound computes, the next representable magnitude refuses, and accuracy at the bound is demonstrated at the whole-domain figure. The polar-axis longitude is the documented convention, zero.

## Geocentric translations (EPSG:1031)

**Accuracy.** Transformation. Accuracy is the parameter set's stated figure (the caller's claim or a catalog source), carried per step.

**Arbiter.** The GN 7-2 1031 worked example (the sole arbiter for this variant) within 0.011 m of its 0.01 m print.

**Reference.** Within the 1e-8 m comparison tolerance over geocentric samples (cct backend).

**Round trip.** Within 1e-7 m (sign reversal is exact for translations).

**Domain.** Total. Refusals are construction-time. A transformation without a stated accuracy does not build (there is no default and no unknown accuracy), and a pipeline whose frames do not match the step's declared frame pair does not build.

## Position Vector transformation and Coordinate Frame rotation (EPSG:1033, EPSG:1032)

**Accuracy.** Transformation. Accuracy is the parameter set's stated figure, carried per step. The linearized rotation matrix is the method's definition; the inverse solves the forward system exactly, so forward then inverse reproduces the input to machine precision (the exact-7-parameter-inverse fitness note). The two conventions differ only in rotation sign, asserted bit-exactly on mirrored parameters.

**Arbiter.** The GN 7-2 worked example within 0.015 m of its 0.01 m print (with the derived input-propagation term); GIGS 5203 part 2 and GIGS 5204 part 2 (27 points each) at the published tolerances.

**Reference.** Forward within the 1e-8 m comparison tolerance (cct backend). The inverse diverges from the reference as recorded in DIVERGENCES.md DIV-001, with the engine on the correct side of the mutually agreed forward map.

**Round trip.** Within 1e-7 m, stress parameters included. The GIGS iterated round-trip tests (1,000 iterations at the part-2 first points) measured exact fixed points, with zero drift for both conventions.

**Domain.** Total; refusals are construction-time, as for EPSG:1031, with the frame-pair rule enforced in order and ensemble endpoints handled per the ensemble rules (an ensemble endpoint builds with the ensemble spread as its own accuracy contribution and a datum note; the strict posture refuses it).

## Mercator variant A (EPSG:9804)

**Accuracy.** Definitionally exact; carries the series-inverse fitness note. The inverse is GN 7-2's closed-form conformal-latitude series (coefficients verbatim from the note), truncated at e^8 as published. Truncation is characterized over the admitted eccentricity range e ≤ 0.12 by the ceiling C(e) = 0.15 e^10 rad (the constant bounds the measured K of 0.145 to 0.147 on [0, 0.15]); measured over 20,000 points per ellipsoid, Bessel 1841 1.922e-12 rad, WGS 84 1.951e-12 rad, and the e = 0.12 endpoint 9.041e-11 rad against its ceiling of 9.3e-11 rad, about 0.6 mm on an Earth-sized ellipsoid. Construction refuses e > 0.12 with the typed outside-characterized-range error.

**Forward accuracy, end to end** from degree input against the exact northing of the defining CRS: within 1.8e-9 m for |lat| < 45 degrees (measured 1.635e-9 m), and within 2.4e-8 m from 45 degrees to 1e-9 degree from the pole (measured 2.265e-8 m, flat across the whole approach; per point, the derived final-rounding bound 2^-52 [R k0 (3.5 psi + 5) + FN]). From 45 degrees poleward the forward evaluates through the exact colatitude 90 − |lat| (exact by Sterbenz's lemma), which removes the input conversion's pole-amplified rounding; the northing is tested monotone across the form change at 45 degrees. The forward evaluates the note's logarithm through the isometric latitude asinh(tan lat) − e atanh(e sin lat), proven identical in the kernel documentation (P8).

**Arbiter.** The GN 7-2 Makassar / NEIEZ worked example to its 0.01 m print, both directions with the published reverse intermediates; GIGS 5111 parts 1 and 2 (35 points each, Greenwich- and Jakarta-referenced) at the published tolerances.

**Reference.** Forward within the 1e-8 m comparison tolerance; inverse within the measured truncation ceiling per DIVERGENCES.md DIV-002 (asserted 2e-5 m, measured 1.1e-5 m). Near the pole (to 1e-8 degree) the forward is nearer the exact northing than the reference at every divergent sample, by up to 2.85 m at 1e-8 degree from the pole, per DIV-004.

**Round trip.** Within 2.0e-10 degree (derived: the measured truncation ceiling plus named margins) over structured samples including the antimeridian and latitudes poleward of 88 degrees. The GIGS 5111 iterated round-trip test (1,000 iterations at the part-1 first point, latitude 77.65 degrees) measured worst drift 8.2e-4 m of grid coordinate against the 0.006 m threshold. The systematic per-trip truncation accumulates linearly and stays inside the procedure's bound.

**Domain and refusals.** Latitudes at or beyond the poles refuse with the typed out-of-domain error (the open interval is the domain; no tiling cutoff and no advisory bound are imposed); longitude differences reduce onto the circle, into (−180, 180]. Construction refuses first eccentricities above 0.12, the characterized range of the inverse series (the input is valid and the method defined there; what is missing is a characterized result).

## Popular Visualisation Pseudo Mercator (EPSG:1024)

**Accuracy.** Definitionally exact for its own definition. Its fitness note says the method is a visualization convention, neither a conformal ellipsoidal projection nor a measurement surface. The forward evaluates ln tan(pi/4 + lat/2) as asinh(tan lat), proven identical in the kernel documentation (P8); measured against a 250-bit reference it is within 1.23 ulps of the isometric latitude everywhere, where the literal form erred by up to 6.5 m of northing at 1e-8 degree from the pole.

**Forward accuracy, end to end:** within 1.5e-9 m for |lat| < 45 degrees (measured 1.327e-9 m), and within 1.3e-8 m from 45 degrees to 1e-9 degree from the pole (measured 1.194e-8 m; the same derived final-rounding bound and colatitude evaluation as variant A, with FN = 0).

**Arbiter.** The GN 7-2 worked example (the sole arbiter for this method; GIGS publishes no conversion series for it) to its print with the derived input-rounding term, both directions with the published reverse intermediate.

**Reference.** Within the 1e-8 m comparison tolerance, both directions and the full 4326-to-3857 chain. Near the pole the forward is nearer the exact northing than the reference at all 68 approach samples, by up to 2.86 m at 1e-8 degree from the pole, per DIVERGENCES.md DIV-005.

**Round trip.** Within 1e-9 degree over structured samples, latitudes poleward of 88 degrees included; the registry's 88-degree advisory is documented, not a domain bound.

**Domain and refusals.** As variant A's latitude and longitude rules; no eccentricity bound applies (the method uses the semi-major axis only).

## Transverse Mercator, JHS formulas (EPSG:9807)

**Accuracy.** Definitionally exact for GN 7-2's JHS statement (Krüger's series, fourth order in n, coefficients verbatim from the note); carries both fitness notes, the series-inverse note and the formula-identity note (computed with the JHS (Krüger) formulas; more than 4 degrees from the central meridian, results differ from the USGS formulas for the same method, and the two must not be mixed).

**Characterized band:** conformal distance from the central meridian at most 0.6 in eta (about 3,813 km at the endpoint's rectifying radius). Measured against an anchored exact transverse Mercator reference (Thompson/Lee per Karney 2011; anchor reproduction 7.455 nm forward and 8.364 nm reverse over 258,000 rows against the published 9 nm ceiling): band truncation 5.160e-4 m and JHS round trip 5.051e-4 m at the admitted third-flattening endpoint (n = 0.0036261556571489315, the e = 0.12 equivalence); on WGS 84 the band measures 1.096e-5 m. The characterization is one figure for the whole admitted domain, the 90th meridian and the pole approach included. The statement is evaluated through algebraically identical well-conditioned forms, identities proven in the kernel documentation, with the worked example's printed intermediates reproduced by the forms (P8). Construction refuses third flattenings beyond the bound with the typed range error, pinned at the representable edge. The reverse iterates the note's Q'' update a fixed 9 evaluations (contraction constant e², a priori error under one ulp at the endpoint, tested bit-stable against continued iteration; no convergence test exists). The origin arc MO is within 8.296e-6 m of the exact meridian arc over origins including 2 arc seconds from the pole, and at an origin exactly on a pole the series returns the quarter-meridian arc B pi/2 bit for bit (swept at both poles over the admitted ellipsoid range).

**Arbiter.** The GN 7-2 OSGB36 / British National Grid worked example, every printed intermediate (n, B, MO, Q, beta, eta, xi, and the four Q'' iterates) to print precision; the chained grid values 577274.9838 / 69740.4923 at 0.5 mm (the note's own final line prints 577274.99 / 69740.50, a 6 to 8 mm print artifact against its own printed intermediates, documented and asserted at 11 mm; the reference implementation agrees with the chained values to 0.1 mm); GIGS 5101 JHS parts 1 through 4 (59 + 23 + 23 + 23 points) at the published tolerances; the UTM path demonstrated against GIGS point 61.

**Reference.** Against the named poder_engsager algorithm: near-meridian within 2.0e-6 m, band-wide within 6.0e-4 m, per DIVERGENCES.md DIV-003 (the reference's higher-order evaluation is nearer the exact mapping; the engine is exact against the authority's published fourth-order statement, and its truncation is characterized against the exact reference above).

**Round trip.** Within 2.5e-10 degree over structured samples including both poles, antimeridian longitude expressions reduced onto the circle, and the band edge. The GIGS 5101 iterated round-trip test (1,000 iterations at the part-1 first point) measured worst drift 1.6e-4 m of grid coordinate against the 0.006 m threshold.

**Domain and refusals.** The poles compute (the latitude refusal is only for inputs beyond them). The forward refuses longitudes more than 90 degrees from the origin after reduction onto the circle (the far-hemisphere alias); the reverse refuses rectified coordinates beyond the pole's image; both directions refuse points beyond the characterized band with the typed range error carrying the distance and the bound in meters, decided from exact-input quantities only. The equatorial point 90 degrees from the origin is the projection's own singular point and refuses as out of domain, detected exactly on the input, so no refusal field is ever infinite. Points exactly on the 90-degree meridian map onto the inverse's domain edge, so they may refuse on the way back by ulps.

## The elementary functions

Every elementary function the engine evaluates (the sine, cosine, and tangent and their combined form; the arctangent and the two-argument arctangent; the hyperbolic sine, cosine, and tangent and their inverses; the exponential; the hypotenuse; and the cube root), and every exact operation it uses, comes from one correctly rounded library, version-stamped below. A correctly rounded result is unique, so results are identical on every platform by construction. Thirteen of the fourteen functions are proven correctly rounded over their whole domains. The two-argument arctangent is proven faithful (its error is below one ulp) and is correctly rounded on every known hard case; the library estimates the chance that any input misrounds below 2^-100, which is an estimate, not a proof. A misrounding would move a longitude or latitude by one ulp, far below a millimeter.

Against 250-bit reference tables (219,487 points), the thirteen proven functions return the correctly rounded value at every point, and so does the two-argument arctangent at all 4,307 of its points. Table values whose result is subnormal are rounded once onto the subnormal grid and checked in exact arithmetic. A cross-check against two independent implementations covers one million seeded samples per function, with every disagreement beyond two ulps resolved against a 250-bit value. The exact operations agree bit for bit with the standard library's on every input class the engine presents, except the ordering of signed zeros in the minimum and maximum, where the library's fixed rule gives one answer on every platform. Special values follow IEEE 754, asserted case by case.

The library is required at version 0.1.3 or any later 0.1 release. Within 0.1 a proven function never changes a returned bit, so every figure in this report holds for any such release. The two-argument arctangent may change only to correct a misrounding, and then only in its last bit.

## Domains

Every operation above is total over finite input except as stated in its own section. The two Mercator methods and the Transverse Mercator refuse as described, the geographic/geocentric forward refuses latitudes beyond ±90 degrees and wraps longitude into (−180, 180] (in-range values untouched), and the geographic/geocentric inverse refuses the singular disc and magnitudes beyond min(a 2^168, 2^511) m. Points exactly on the Transverse Mercator's 90-degree meridian may refuse on the inverse by ulps. Per-point failures are typed errors with reasons. Infinity and NaN are never in-band signals, and a non-finite intermediate anywhere is caught by the executor's finiteness invariant as a typed error, never returned as data.

## Differences from the reference implementation

DIVERGENCES.md records five standing entries (DIV-001 through DIV-005), each version-stamped, with reproduction steps and a statement of which answer is correct and why, anchored to authoritative data where possible.

## GIGS results

Stated per Test Procedure, against IOGP's own criteria (IOGP Report 430-2 v2.0), under this reading. A point passes on the degree form or on ground displacement within the Cartesian form; height is always compared in meters; longitude differences are taken on the circle. Iterated round-trip (drift) results are measured at the procedure's named points over the full 1,000 iterations, against the procedure's threshold of 0.006 m or 0.00000006 degrees from the first calculated coordinates.

- **GIGS Test Procedure 5101 (Transverse Mercator): pass.** Parts 1 through 4, JHS formulas, at the published tolerances; drift at the part-1 first point: worst 1.6e-4 m over 1,000 iterations.
- **GIGS Test Procedure 5111 (Mercator (1SP)): pass.** Parts 1 and 2 at the published tolerances; drift at the part-1 first point: worst 8.2e-4 m over 1,000 iterations.
- **GIGS Test Procedure 5201 (Geographic/geocentric conversions): pass.** Drift at the first and last points: worst 2.6e-8 m and an exact fixed point.
- **GIGS Test Procedure 5203 (Position Vector transformation): part 2 pass; part 1 not run** (method EPSG:9659 not implemented). Drift at the part-2 first point: an exact fixed point.
- **GIGS Test Procedure 5204 (Coordinate Frame rotation): part 2 pass; part 1 not run** (method EPSG:9659 not implemented). Drift at the part-2 first point: an exact fixed point.

No GIGS Level or Score is claimed, because the full Test Series evaluations, checklist items included, have not been run.

GIGS Test Dataset v2.1 © International Association of Oil and Gas Producers (IOGP), used under the GIGS Terms of Use v2.1. IOGP's ownership is acknowledged. These results do not constitute an endorsement by IOGP.

## Stamps

- geodesia 0.1.0; toolchain 1.97.1 (rust-version 1.88)
- math: elementa 0.1.3; module conformance digest 52aa38ffe2fb4969 over 219,487 evaluations
- Cross-platform byte identity: cross-target corpus of 219,672 lines (SHA-256 264fae35d3f858f3b14803d80b14150feaf1bfca31e2458860e884a723d9e164), carrying release digest 83ea28d6b21cb023 (134 outcomes from 20 operations) and module output digest 52aa38ffe2fb4969 (219,487 evaluations), byte-identical on x86-64 Windows (MSVC, release and debug) and Linux, aarch64 and armv7 Linux, and wasm32-wasip1
- Reference: C PROJ 9.6.2 via the proj crate =0.31.0 (library backend); C PROJ 9.9.0 (cct process backend); test-side cross-check library libm =0.2.16 (comparison suites only; never in the engine)
- EPSG Guidance Note 7-2: IOGP Report 373-07-2, July 2026 edition
- GIGS Test Dataset v2.1.0 (EPSG Dataset 10.019)
- Karney transverse Mercator test set: TMcoords.dat, md5 91b817eae34aef3cd8d67b5a4e8e798f (CC0)
- Exact-northing and geocentric far-field references: mpmath 1.4.1, 250 to 300 bits
