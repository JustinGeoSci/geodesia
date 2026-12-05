// tests/methods/transverse_mercator.rs

//! The transverse Mercator (EPSG:9807, the JHS formulas): the Guidance
//! Note 7-2 worked example to every printed intermediate, the domain and
//! band refusals pinned at their edges, the poles, round trips, and the
//! fitness notes.
//!
//! The example is OSGB36 / British National Grid on Airy 1830, natural
//! origin 49 N 2 W, scale 0.9996012717, FE 400000, FN -100000, and the
//! point 50 30 00 N, 00 30 00 E. The printed intermediates (n, B, MO, Q,
//! beta, eta, xi, and the four Q'' iterates) chain to E = 577274.9838,
//! N = 69740.4923. The note's own final line prints 577274.99 /
//! 69740.50, 6 to 8 mm from what its intermediates produce; both are
//! asserted, each at its own tolerance.

// The expectations recompute intermediates with the standard library's
// functions on purpose, so agreement with the engine's own arithmetic is
// evidence rather than a tautology.
#![allow(clippy::disallowed_methods)]

use geodesia::catalog::core as cat;
use geodesia::point::Coord2;
use geodesia::{
    Axis, AxisDirection, CartesianCs, ConversionParameter, ConversionRecord, Crs, EllipsoidalCs,
    ObjectId, Pipeline, ProjectionDirection, Step, TransformError, TransformOptions,
    TransverseMercatorParams,
};

// ===========================================================================
// The worked example's published values (GN 7-2, July 2026, page 65)
// ===========================================================================

/// Airy 1830: a and 1/f exactly as the example states them.
const AIRY_A: f64 = 6_377_563.396;
const AIRY_INVERSE_F: f64 = 299.324_964_6;

/// The example input: 00 30 00 E, 50 30 00 N, exact in degrees.
const OSGB_IN: [f64; 2] = [0.5, 50.5];
/// The example's printed final line, to 0.01 m.
const OSGB_PRINTED_OUT: [f64; 2] = [577_274.99, 69_740.50];
/// The value the example's own printed intermediates chain to (also the
/// reference implementation's value, PROJ 9.6.2 tmerc, Krueger
/// algorithm). The note's final line carries a legacy rounding artifact
/// of 6 to 8 mm against its own flow.
const OSGB_CHAINED_OUT: [f64; 2] = [577_274.983_8, 69_740.492_3];

/// The note's printed constants and intermediates, at print precision.
const PRINTED_N: f64 = 0.001_673_220_3;
const PRINTED_B: f64 = 6_366_914.609;
const PRINTED_M0: f64 = 5_429_228.602;
/// The four printed Q'' iterates of the reverse example.
const PRINTED_QPP: [f64; 4] = [
    1.024_316_683_8,
    1.024_330_666_7,
    1.024_330_704_6,
    1.024_330_704_7,
];
/// The printed Q' the iteration starts from.
const PRINTED_QP: f64 = 1.019_176_721_5;

fn ok<T, E: core::fmt::Debug>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("construction must succeed: {error:?}"),
    }
}

// ===========================================================================
// Test world
// ===========================================================================

fn local_id(code: &str) -> ObjectId {
    let authority = ok(geodesia::Authority::custom("GEODESIA-TEST"));
    ObjectId::new(authority, ok(geodesia::Code::text(code)))
}

fn lon_lat_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
    ]
}

fn east_north_meters() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::meter().clone()),
        Axis::new(AxisDirection::North, cat::meter().clone()),
    ]
}

fn airy_ellipsoid() -> geodesia::Ellipsoid {
    ok(geodesia::Ellipsoid::from_inverse_flattening(
        local_id("airy-1830"),
        AIRY_A,
        AIRY_INVERSE_F,
    ))
}

fn airy_datum() -> geodesia::GeodeticDatum {
    ok(geodesia::GeodeticDatum::new(
        local_id("osgb-datum"),
        airy_ellipsoid(),
        cat::greenwich().clone(),
    )
    .build())
}

fn geographic_lon_lat(code: &str, datum: geodesia::GeodeticDatum) -> Crs {
    let cs = ok(EllipsoidalCs::new(lon_lat_axes()));
    ok(Crs::geographic(local_id(code), datum, cs).build())
}

fn projected(code: &str, datum: geodesia::GeodeticDatum, conversion: ConversionRecord) -> Crs {
    let base = geodesia::GeographicBase::new(
        local_id("base"),
        datum,
        ok(EllipsoidalCs::new(lon_lat_axes())),
    );
    let cs = ok(CartesianCs::new(east_north_meters()));
    ok(Crs::projected(local_id(code), base, conversion, cs).build())
}

fn osgb_record() -> ConversionRecord {
    ConversionRecord::new(
        ObjectId::epsg(9807),
        vec![
            ok(ConversionParameter::new(
                "Latitude of natural origin",
                49.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Longitude of natural origin",
                -2.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Scale factor at natural origin",
                0.999_601_271_7,
                cat::unity().clone(),
            )),
            ok(ConversionParameter::new(
                "False easting",
                400_000.0,
                cat::meter().clone(),
            )),
            ok(ConversionParameter::new(
                "False northing",
                -100_000.0,
                cat::meter().clone(),
            )),
        ],
    )
}

fn osgb_params(direction: ProjectionDirection) -> TransverseMercatorParams {
    ok(TransverseMercatorParams::new(
        direction,
        &airy_ellipsoid(),
        49.0,
        -2.0,
        0.999_601_271_7,
        400_000.0,
        -100_000.0,
    ))
}

/// The forward OSGB pipeline: lon-lat degrees over Airy 1830 to the
/// grid, built through the record boundary so the worked example also exercises
/// `Step::from_record` for a 9807 record.
fn osgb_forward() -> Pipeline {
    let datum = airy_datum();
    let source = geographic_lon_lat("osgb-geographic", datum.clone());
    let target = projected("osgb-projected", datum, osgb_record());
    let step = ok(Step::from_record(
        &osgb_record(),
        geodesia::AccuracySource::CallerSupplied,
        Some(&airy_ellipsoid()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ));
    ok(Pipeline::builder(&source, &target).step(step).build())
}

fn one(pipeline: &Pipeline, point: [f64; 2]) -> geodesia::PointOutcome<Coord2> {
    let batch = pipeline.transform_2d(
        &[Coord2 {
            x: point[0],
            y: point[1],
        }],
        &TransformOptions::new(),
    );
    let mut outcomes = ok(batch).into_outcomes();
    outcomes.remove(0)
}

fn transformed(pipeline: &Pipeline, point: [f64; 2]) -> [f64; 2] {
    match one(pipeline, point).transformed() {
        Some(result) => [result.x, result.y],
        None => panic!("point must transform: {:?}", one(pipeline, point)),
    }
}

fn refused(pipeline: &Pipeline, point: [f64; 2]) -> TransformError {
    match one(pipeline, point).failure() {
        Some(error) => error.clone(),
        None => panic!("point must refuse"),
    }
}

// ===========================================================================
// The worked example, intermediates included
// ===========================================================================

#[test]
fn transverse_mercator_constants_reproduce_the_printed_intermediates() {
    // Each figure to its print precision, n to 1e-9 (printed to ten
    // digits) and B and MO to 0.5 mm (printed to the millimeter).
    let params = osgb_params(ProjectionDirection::GeographicToProjected);
    assert!((params.third_flattening() - PRINTED_N).abs() <= 1.0e-9);
    assert!((params.rectifying_radius_m() - PRINTED_B).abs() <= 5.0e-4);
    assert!((params.origin_arc_m() - PRINTED_M0).abs() <= 5.0e-4);
}

#[test]
fn transverse_mercator_osgb_example_reproduces_forward() {
    let result = transformed(&osgb_forward(), OSGB_IN);
    for axis in 0..2 {
        // Against the value the note's own intermediates chain to (and
        // the reference agrees with), at 0.5 mm.
        assert!(
            (result[axis] - OSGB_CHAINED_OUT[axis]).abs() <= 5.0e-4,
            "axis {axis}: computed {} chained {}",
            result[axis],
            OSGB_CHAINED_OUT[axis],
        );
        // Against the note's printed final line, at 11 mm, since the
        // line carries a documented 6 to 8 mm artifact against its own
        // printed intermediates (module docs).
        assert!(
            (result[axis] - OSGB_PRINTED_OUT[axis]).abs() <= 1.1e-2,
            "axis {axis}: computed {} printed {}",
            result[axis],
            OSGB_PRINTED_OUT[axis],
        );
    }
}

#[test]
fn transverse_mercator_osgb_example_reproduces_in_reverse() {
    let inverse = ok(osgb_forward().inverse());
    // From the chained grid values (printed to 0.1 mm), the input
    // reproduces to well under 1e-8 degree.
    let result = transformed(&inverse, OSGB_CHAINED_OUT);
    assert!((result[0] - OSGB_IN[0]).abs() <= 1.0e-8);
    assert!((result[1] - OSGB_IN[1]).abs() <= 1.0e-8);
    // From the note's printed final line, whose 6 to 8 mm artifact is
    // about 1e-7 degree of ground.
    let printed = transformed(&inverse, OSGB_PRINTED_OUT);
    assert!((printed[0] - OSGB_IN[0]).abs() <= 2.0e-7);
    assert!((printed[1] - OSGB_IN[1]).abs() <= 2.0e-7);
}

#[test]
fn transverse_mercator_reverse_iteration_reproduces_the_printed_iterates() {
    // The note prints Q' and four Q'' iterates to ten digits; the same
    // update, seeded from the printed Q' with the full-precision Airy
    // eccentricity, lands on every printed digit. This asserts the
    // engine's iteration formula is the note's, term for term; the
    // engine's own fixed count continues past the fourth iterate and
    // stays on the fixed point, which the last assertion checks by
    // running the update five more times.
    let f = 1.0 / AIRY_INVERSE_F;
    let e = (f * (2.0 - f)).sqrt();
    let mut qpp = PRINTED_QP + e * (e * PRINTED_QP.tanh()).atanh();
    for (index, printed) in PRINTED_QPP.iter().enumerate() {
        assert!(
            (qpp - printed).abs() <= 1.0e-10,
            "iterate {index}: computed {qpp} printed {printed}",
        );
        qpp = PRINTED_QP + e * (e * qpp.tanh()).atanh();
    }
    // The kernel runs nine evaluations, and the contraction proof puts
    // the ninth under one ulp. Running the update onward from there
    // changes nothing at all. The iteration sits bit-still on its fixed
    // point, so the fixed count and a continued iteration agree
    // exactly.
    for _ in PRINTED_QPP.len() + 1..9 {
        qpp = PRINTED_QP + e * (e * qpp.tanh()).atanh();
    }
    let at_fixed_count = qpp;
    for _ in 0..5 {
        qpp = PRINTED_QP + e * (e * qpp.tanh()).atanh();
    }
    // This test iterates on the platform std, whose atanh can be
    // thousands of ulps wrong (about 3.9e-13 relative at worst), so the
    // stillness is asserted at a tolerance that error cannot reach. Its
    // worst propagation into Q'' here is about 4e-15. The engine's own
    // bit-stillness, on the arithmetic it actually runs, is asserted in
    // the comparison suite.
    assert!(
        (qpp - at_fixed_count).abs() <= 1.0e-13,
        "the iteration must sit still on its fixed point",
    );
}

#[test]
fn transverse_mercator_evaluation_forms_reproduce_the_printed_flow() {
    // (P8) permits algebraically identical
    // evaluation forms only while they reproduce the note's worked
    // example intermediates to print precision. Restating the kernel's
    // forms here: forward Q, sin beta, eta0, xi0 against the printed
    // Q = 1.0191767215, beta = 0.8781064142, eta0 = 0.0278629616,
    // xi0 = 0.8785743280; reverse xi0', eta0', Q' against the printed
    // 0.8785743280, 0.0278629616, 1.0191767215 (beta' = 0.8781064142
    // checked through its tangent identity). Print precision is ten
    // decimals, asserted at 1e-10.
    let f = 1.0 / AIRY_INVERSE_F;
    let e = (f * (2.0 - f)).sqrt();
    let lat = 50.5_f64.to_radians();
    let dlon = 2.5_f64.to_radians();
    let q = lat.tan().asinh() - e * (e * lat.sin()).atanh();
    assert!((q - 1.019_176_721_5).abs() <= 1.0e-10, "Q = {q}");
    let (sin_beta, cos_beta) = (q.tanh(), 1.0 / q.cosh());
    assert!((sin_beta - 0.878_106_414_2_f64.sin()).abs() <= 1.0e-10);
    assert!((cos_beta - 0.878_106_414_2_f64.cos()).abs() <= 1.0e-10);
    let eta0 = (cos_beta * dlon.sin()).atanh();
    assert!((eta0 - 0.027_862_961_6).abs() <= 1.0e-10, "eta0 = {eta0}");
    let xi0 = sin_beta.atan2(cos_beta * dlon.cos());
    assert!((xi0 - 0.878_574_328_0).abs() <= 1.0e-10, "xi0 = {xi0}");
    // Reverse. The printed conformal pair recovers the printed Q'
    // through identity 3, with beta' checked through its tangent.
    let xi0p = 0.878_574_328_0_f64;
    let eta0p = 0.027_862_961_6_f64;
    let denominator = eta0p.sinh().hypot(xi0p.cos());
    let tan_betap = xi0p.sin() / denominator;
    assert!(
        (tan_betap - 0.878_106_414_2_f64.tan()).abs() <= 1.0e-9,
        "tan beta' = {tan_betap}"
    );
    let qp = tan_betap.asinh();
    assert!((qp - 1.019_176_721_5).abs() <= 1.0e-10, "Q' = {qp}");
}

// ===========================================================================
// Typed refusals and the pinned edges
// ===========================================================================

#[test]
fn transverse_mercator_latitude_beyond_the_pole_refuses() {
    for lat in [90.000_1, -90.000_1, 91.0] {
        let error = refused(&osgb_forward(), [0.5, lat]);
        assert_eq!(
            error.to_string(),
            "outside the domain of EPSG:9807: latitudes must lie between -90 and 90 degrees \
             inclusive; the poles themselves are in domain and project to finite points",
        );
    }
}

#[test]
fn transverse_mercator_far_hemisphere_refuses_forward() {
    // Beyond 90 degrees from the origin (after reduction onto the
    // circle) the formulas alias; the refusal is typed and byte-stated.
    // 178 E is 180 degrees from the 2 W origin; 120 W reduces to 118
    // degrees away on the other side.
    for lon in [178.0, -120.0, -2.0 + 90.000_1] {
        let error = refused(&osgb_forward(), [lon, 60.0]);
        assert_eq!(
            error.to_string(),
            "outside the domain of EPSG:9807: longitudes must lie within 90 degrees of the \
             longitude of origin; farther points alias onto the near hemisphere under these \
             formulas",
        );
    }
    // A longitude 270 degrees east of the origin is 90 degrees west of
    // it on the circle, in the near hemisphere, so the band check
    // decides, not the hemisphere check.
    let error = refused(&osgb_forward(), [-2.0 + 270.0, 0.5]);
    assert!(matches!(
        error,
        TransformError::OutsideCharacterizedRange { .. }
    ));
}

#[test]
fn transverse_mercator_ninety_degrees_out_computes_off_the_equator() {
    // At 70 N the meridian 90 degrees from the origin lies inside the
    // band (eta about 0.34) and computes; the hemisphere check refuses
    // only beyond 90.
    let result = transformed(&osgb_forward(), [-2.0 + 90.0, 70.0]);
    assert!(result[0].is_finite() && result[1].is_finite());
    let back = transformed(&ok(osgb_forward().inverse()), result);
    assert!((back[0] - 88.0).abs() <= 1.0e-8);
    assert!((back[1] - 70.0).abs() <= 1.0e-8);
}

#[test]
fn transverse_mercator_singularity_approach_refuses_with_the_range_error() {
    // Along the equator toward 90 degrees out, eta grows without bound.
    // Every point past the band refuses with the range error, never
    // with a non-finite result, and every refusal field is finite.
    for lon in [
        -2.0 + 33.0,
        -2.0 + 60.0,
        -2.0 + 89.999_99,
        -2.0 + 89.999_999,
    ] {
        let error = refused(&osgb_forward(), [lon, 0.0]);
        let TransformError::OutsideCharacterizedRange {
            quantity,
            value,
            maximum,
            ..
        } = error
        else {
            panic!("the approach must refuse with the range error, got {error:?}");
        };
        assert_eq!(quantity, "distance from central meridian");
        assert!(value.is_finite(), "the approach's distance is finite");
        let b = osgb_params(ProjectionDirection::GeographicToProjected).rectifying_radius_m();
        assert!((maximum - b * 0.6).abs() <= 1.0e-6);
    }
}

#[test]
fn transverse_mercator_singular_point_refuses_out_of_domain() {
    // The equator 90 degrees from the origin is the projection's own
    // singular point, an out-of-domain fact like Mercator's pole. It is
    // detected exactly on the input where the conformal argument
    // reaches 1, so no infinite quantity is ever formed. The second
    // sample sits inside the rounding neighborhood where sin of the
    // longitude difference is 1 in f64.
    for lon in [-2.0 + 90.0, -2.0 + 90.0 - 1.0e-7] {
        let error = refused(&osgb_forward(), [lon, 0.0]);
        assert_eq!(
            error.to_string(),
            "outside the domain of EPSG:9807: the equator 90 degrees from the longitude of \
             origin is the method's singular point, at infinite distance from the central \
             meridian",
        );
    }
}

#[test]
fn transverse_mercator_refusal_fields_are_always_finite() {
    // Every TM refusal path, exercised with its most hostile inputs.
    // Wherever a range refusal is returned, its value and maximum are
    // finite, and no other refusal carries numbers at all. The
    // construction-time bound refusal's fields are checked through the
    // construction probe.
    let forward = osgb_forward();
    let inverse = ok(forward.inverse());
    let hostile_forward: Vec<[f64; 2]> = vec![
        [-2.0 + 90.0, 0.0],
        [-2.0 + 90.0 - 1.0e-9, 0.0],
        [-2.0 + 89.999_999, 0.0],
        [-2.0 + 89.999_999, 1.0e-12],
        [-2.0 + 90.0, 1.0e-300],
        [-2.0 + 45.0, 0.0],
        [-2.0 - 90.0, 0.0],
        [150.0, 30.0],
        [0.5, 90.000_1],
    ];
    for point in hostile_forward {
        if let Some(TransformError::OutsideCharacterizedRange { value, maximum, .. }) =
            one(&forward, point).failure()
        {
            assert!(
                value.is_finite() && maximum.is_finite(),
                "infinite refusal field at {point:?}"
            );
        }
    }
    let hostile_inverse: Vec<[f64; 2]> = vec![
        [1.0e15, 0.0],
        [-1.0e15, 0.0],
        [f64::MAX, 0.0],
        [-f64::MAX, 69_740.0],
        [400_000.0, f64::MAX],
        [5.0e6, -5.0e9],
    ];
    for point in hostile_inverse {
        if let Some(TransformError::OutsideCharacterizedRange { value, maximum, .. }) =
            one(&inverse, point).failure()
        {
            assert!(
                value.is_finite() && maximum.is_finite(),
                "infinite refusal field at {point:?}"
            );
        }
    }
    // The easting whose scale-removed distance overflows f64 refuses as
    // out of domain, the stated alternative to an infinite field.
    let error = refused(&inverse, [f64::MAX, 69_740.0]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9807: the easting's distance from the central meridian \
         overflows double precision once the scale is removed; the point lies immeasurably \
         beyond the characterized band",
    );
}

#[test]
fn transverse_mercator_range_refusal_renders_its_wording() {
    // The byte-asserted rendering, on a finite in-band-adjacent point.
    // The per-point shape is the construction-time shape, with no step
    // prefix and no added field.
    let error = refused(&osgb_forward(), [-2.0 + 40.0, 0.0]);
    let TransformError::OutsideCharacterizedRange { value, maximum, .. } = error.clone() else {
        panic!("must be the range refusal");
    };
    assert_eq!(
        error.to_string(),
        format!(
            "outside the characterized range of EPSG:9807: distance from central meridian \
             {value} exceeds {maximum}; the defining series' truncation is characterized only \
             up to that value"
        ),
    );
}

#[test]
fn transverse_mercator_distance_bound_is_pinned_at_its_edge() {
    // The reverse direction reads the band quantity exactly from the
    // input easting, so the edge is pinned there. The largest easting
    // whose derived eta' does not exceed the band computes, and the
    // next ulp of eta' refuses. The walk below finds the exact easting
    // pair straddling the edge.
    let params = osgb_params(ProjectionDirection::ProjectedToGeographic);
    let b_ko = params.rectifying_radius_m() * params.scale_factor();
    let inverse = ok(osgb_forward().inverse());
    let mut easting = 400_000.0 + b_ko * 0.6;
    // Walk down to the last easting at or under the edge.
    while (easting - 400_000.0) / b_ko > 0.6 {
        easting = easting.next_down();
    }
    let eta_at_edge = (easting - 400_000.0) / b_ko;
    assert!(eta_at_edge <= 0.6);
    let result = transformed(&inverse, [easting, 69_740.0]);
    assert!(result[0].is_finite() && result[1].is_finite());
    // Walk up to the first easting past the edge. It refuses, and the
    // refusal reports the input distance and the band in meters.
    let mut beyond = easting.next_up();
    while (beyond - 400_000.0) / b_ko <= 0.6 {
        beyond = beyond.next_up();
    }
    let error = refused(&inverse, [beyond, 69_740.0]);
    let TransformError::OutsideCharacterizedRange {
        quantity,
        value,
        maximum,
        ..
    } = error
    else {
        panic!("past the edge must refuse with the range error");
    };
    assert_eq!(quantity, "distance from central meridian");
    assert_eq!(
        value.to_bits(),
        ((beyond - 400_000.0) / params.scale_factor()).to_bits()
    );
    assert_eq!(
        maximum.to_bits(),
        (params.rectifying_radius_m() * 0.6).to_bits()
    );
}

#[test]
fn transverse_mercator_reverse_beyond_the_pole_image_refuses() {
    let params = osgb_params(ProjectionDirection::ProjectedToGeographic);
    let b_ko = params.rectifying_radius_m() * params.scale_factor();
    let ko = params.scale_factor();
    let inverse = ok(osgb_forward().inverse());
    // The pole's image, where xi' = pi/2 exactly. At the image the
    // point computes, and one ulp of northing past it refuses.
    let mut northing =
        -100_000.0 + b_ko * core::f64::consts::FRAC_PI_2 - ko * params.origin_arc_m();
    while ((northing + 100_000.0) + ko * params.origin_arc_m()) / b_ko
        > core::f64::consts::FRAC_PI_2
    {
        northing = northing.next_down();
    }
    let at_image = transformed(&inverse, [400_000.0, northing]);
    assert!((at_image[1] - 90.0).abs() <= 1.0e-6);
    let mut beyond = northing.next_up();
    while ((beyond + 100_000.0) + ko * params.origin_arc_m()) / b_ko <= core::f64::consts::FRAC_PI_2
    {
        beyond = beyond.next_up();
    }
    let error = refused(&inverse, [400_000.0, beyond]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9807: the rectified arc coordinate must lie within a \
         quarter circle of the equator; farther northings lie beyond the pole's image and \
         alias under these formulas",
    );
}

#[test]
fn transverse_mercator_poles_compute_and_invert_to_the_origin_meridian() {
    // The pole is in domain. eta is exactly zero there, so the easting
    // is exactly the false easting, and the northing is the pole's arc.
    let forward = osgb_forward();
    let north = transformed(&forward, [30.0, 90.0]);
    assert_eq!(north[0].to_bits(), 400_000.0_f64.to_bits());
    assert!(north[1].is_finite());
    // The reverse of the pole's image recovers the pole to rounding and
    // returns the longitude of origin by the documented convention.
    let back = transformed(&ok(forward.inverse()), north);
    assert!((back[1] - 90.0).abs() <= 1.0e-9, "latitude {}", back[1]);
    assert!((back[0] - -2.0).abs() <= 1.0e-9, "longitude {}", back[0]);
    // The south pole mirrors.
    let south = transformed(&forward, [137.0, -90.0]);
    assert_eq!(south[0].to_bits(), 400_000.0_f64.to_bits());
    assert!(south[1] < 0.0);
}

#[test]
fn transverse_mercator_third_flattening_bound_is_pinned_at_its_edge() {
    // The bound is the third flattening of the largest-flattening
    // ellipsoid variant A admits (e <= 0.12), so the two projections
    // accept exactly the same set. Three probes pin it. The flattening
    // whose eccentricity is exactly 0.12 constructs; one flattening ulp
    // up, eccentricity still 0.12 by rounding, n lands exactly on the
    // bound and constructs; one more ulp refuses with the fixed
    // wording.
    let build = |flattening: f64| {
        TransverseMercatorParams::new(
            ProjectionDirection::GeographicToProjected,
            &ok(geodesia::Ellipsoid::from_flattening(
                local_id("bound-probe"),
                6_377_563.396,
                flattening,
            )),
            0.0,
            3.0,
            0.999_6,
            500_000.0,
            0.0,
        )
    };
    let at_eccentricity_edge = ok(build(0.007_226_108_320_731_471));
    assert!(at_eccentricity_edge.third_flattening() < 0.003_626_155_657_148_931_5);
    let at_n_boundary = ok(build(0.007_226_108_320_731_472));
    assert_eq!(
        at_n_boundary.third_flattening().to_bits(),
        0.003_626_155_657_148_931_5_f64.to_bits(),
        "the largest admitted flattening must land exactly on the bound"
    );
    let Err(error) = build(0.007_226_108_320_731_473) else {
        panic!("past the bound must refuse");
    };
    let n_beyond = 0.007_226_108_320_731_473_f64 / (2.0 - 0.007_226_108_320_731_473);
    assert_eq!(
        error.to_string(),
        format!(
            "outside the characterized range of EPSG:9807: third flattening {n_beyond} \
             exceeds 0.0036261556571489315; the defining series' truncation is characterized \
             only up to that value"
        ),
    );
}

#[test]
fn transverse_mercator_polar_origin_arc_is_the_quarter_meridian() {
    // The registry's Gauss-Krueger zones for Argentina place the
    // natural origin at the south pole; the note's exact-pole special
    // case applies and MO is exactly -B pi/2.
    let params = ok(TransverseMercatorParams::new(
        ProjectionDirection::GeographicToProjected,
        cat::grs80(),
        -90.0,
        -60.0,
        1.0,
        5_500_000.0,
        0.0,
    ));
    assert_eq!(
        params.origin_arc_m().to_bits(),
        (params.rectifying_radius_m() * -core::f64::consts::FRAC_PI_2).to_bits(),
    );
}

// ===========================================================================
// Round trips at the measured ceiling
// ===========================================================================

/// A longitude difference on the circle.
fn circular_lon_difference(a: f64, b: f64) -> f64 {
    -((-(a - b) + 540.0).rem_euclid(360.0) - 180.0)
}

/// Structured samples in (lon deg, lat deg) for the OSGB world (origin
/// 2 W), covering mid-latitudes, the equator inside the band, high
/// latitudes near the band edge, the 90-degree meridian off the
/// equator, inputs across the antimeridian from the origin's longitude
/// expression, and both poles.
fn sample_lon_lat() -> Vec<[f64; 2]> {
    vec![
        [0.5, 50.5],
        [-2.0, 0.0],
        [28.0, 0.0],
        [-32.0, 10.0],
        [10.0, 80.0],
        // Longitude expressions across the antimeridian from the origin
        // reduce onto the circle into the near hemisphere: 358 E is the
        // origin meridian itself, 270 E is 88 degrees west of it.
        [358.0, 45.0],
        [270.0, 88.0],
        [30.0, 90.0],
        [137.0, -90.0],
        [-25.0, -55.0],
    ]
}

#[test]
fn transverse_mercator_round_trip_stays_within_its_bound() {
    // The asserted 2.5e-10 degree decomposes into named parts. The
    // measured worst JHS round trip inside the band at the admitted
    // third-flattening endpoint is 0.505 mm (the characterization
    // sweep, re-run in the comparison suite), which is 1.6e-10 degree
    // of latitude on this ellipsoid. The OSGB world's smaller n
    // measures far under that, and the headroom to 2.5e-10 covers the
    // f64 rounding contribution of the trip (under 1e-12 degree)
    // without reaching the next decade. Longitude is compared on the
    // circle and scaled by cos(latitude) to keep the same ground
    // meaning at high latitude. The poles compare latitude only, since
    // every meridian meets them.
    let forward = osgb_forward();
    let inverse = ok(forward.inverse());
    for [lon, lat] in sample_lon_lat() {
        let out = transformed(&forward, [lon, lat]);
        let back = transformed(&inverse, out);
        assert!(
            (back[1] - lat).abs() <= 2.5e-10,
            "latitude round trip moved {lat} to {}",
            back[1],
        );
        if lat.abs() < 90.0 {
            let ground = circular_lon_difference(back[0], lon).abs() * lat.to_radians().cos();
            assert!(
                ground <= 2.5e-10,
                "longitude round trip moved {lon} to {} at latitude {lat}",
                back[0],
            );
        }
    }
}

#[test]
fn transverse_mercator_ninety_degree_meridian_round_trips() {
    // The near-singular sliver along the |dlon| = 90 curve. Under the
    // proven evaluation forms the 90th meridian round-trips at the same
    // ceiling as everywhere else.
    let forward = osgb_forward();
    let inverse = ok(forward.inverse());
    for [lon, lat] in [[-2.0 + 90.0, 70.0], [-2.0 + 90.0, 60.0]] {
        let out = transformed(&forward, [lon, lat]);
        let back = transformed(&inverse, out);
        assert!((back[1] - lat).abs() <= 2.5e-10);
        let ground = circular_lon_difference(back[0], lon).abs() * lat.to_radians().cos();
        assert!(ground <= 2.5e-10, "moved {lon} to {} at {lat}", back[0]);
    }
}

#[test]
fn transverse_mercator_round_trip_holds_at_the_band_edge() {
    // Points at the band's inner edge, built from the reverse direction
    // where eta' is exact. Reverse then forward reproduces the grid
    // coordinate to under 0.6 mm (the measured truncation at the
    // endpoint bounds this world's smaller n from above).
    let params = osgb_params(ProjectionDirection::ProjectedToGeographic);
    let b_ko = params.rectifying_radius_m() * params.scale_factor();
    let forward = osgb_forward();
    let inverse = ok(forward.inverse());
    for xi_like in [-0.2_f64, 0.0, 0.3, 0.8] {
        let easting = 400_000.0 + b_ko * 0.599_9;
        let northing = -100_000.0
            + params.scale_factor()
                * (params.rectifying_radius_m() * xi_like - params.origin_arc_m());
        let geo = transformed(&inverse, [easting, northing]);
        let grid = transformed(&forward, geo);
        let distance = ((grid[0] - easting).powi(2) + (grid[1] - northing).powi(2)).sqrt();
        assert!(
            distance <= 6.0e-4,
            "band-edge round trip moved the grid point {distance} m at xi {xi_like}",
        );
    }
}

// ===========================================================================
// The fitness notes and the record boundary
// ===========================================================================

#[test]
fn transverse_mercator_explanation_carries_both_notes() {
    let explanation = osgb_forward().explanation().to_string();
    // The series-inverse note, byte for byte.
    assert!(
        explanation.contains(
            "Inverse is the defining series; forward then inverse reproduces the input to \
             within its truncation, characterized in the tolerance report."
        ),
        "the series-inverse note must render: {explanation}"
    );
    // The formula-identity note, byte for byte.
    assert!(
        explanation.contains(
            "Computed with the JHS (Kr\u{fc}ger) formulas; more than 4\u{b0} from the central \
             meridian, results differ from the USGS formulas for the same method, and the two \
             must not be mixed."
        ),
        "the formula-identity note must render: {explanation}"
    );
    assert!(
        !explanation.contains("visualization convention"),
        "the Pseudo Mercator caveat must not leak onto 9807: {explanation}"
    );
    assert!(explanation.contains("EPSG:9807"), "{explanation}");
}

#[test]
fn transverse_mercator_record_without_its_scale_factor_refuses() {
    let record = ConversionRecord::new(
        ObjectId::epsg(9807),
        vec![
            ok(ConversionParameter::new(
                "Latitude of natural origin",
                49.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Longitude of natural origin",
                -2.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "False easting",
                400_000.0,
                cat::meter().clone(),
            )),
            ok(ConversionParameter::new(
                "False northing",
                -100_000.0,
                cat::meter().clone(),
            )),
        ],
    );
    let result = Step::from_record(
        &record,
        geodesia::AccuracySource::CallerSupplied,
        Some(&airy_ellipsoid()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    );
    let Err(error) = result else {
        panic!("a record without its scale factor must refuse");
    };
    assert_eq!(
        error.to_string(),
        "missing required parameter \"Scale factor at natural origin\"",
    );
}

#[test]
fn transverse_mercator_record_without_an_ellipsoid_refuses() {
    let result = Step::from_record(
        &osgb_record(),
        geodesia::AccuracySource::CallerSupplied,
        None,
        lon_lat_axes(),
        &east_north_meters(),
        None,
    );
    let Err(error) = result else {
        panic!("a projection record without its ellipsoid must refuse");
    };
    assert!(
        error
            .to_string()
            .contains("a projection record needs its base CRS's ellipsoid"),
        "{error}"
    );
}
