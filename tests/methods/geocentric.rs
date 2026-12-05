// tests/methods/geocentric.rs

//! The geographic/geocentric conversion (EPSG:9602): the Guidance Note
//! 7-2 worked example, the closed-form inverse's published longitude
//! cases, the singular disc, the magnitude bound, round trips, and
//! construction checks.
//!
//! Sources: IOGP EPSG Guidance Note 7-2 (the North Sea worked example,
//! published to 0.01 m); Vermeille (2011), Journal of Geodesy
//! 85(2):105-117, doi:10.1007/s00190-010-0419-x (the Diomede longitude
//! cases).

// The expectations recompute intermediates with the standard library's
// functions on purpose, so agreement with the engine's own arithmetic is
// evidence rather than a tautology.
#![allow(clippy::disallowed_methods)]

use geodesia::catalog::core as cat;
use geodesia::{
    AxisOrderConfig, Coord3, GeocentricDirection, GeocentricParams, Method, Pipeline,
    PipelineConstructionError, PointOutcome, Step, TransformError, TransformOptions,
};

use crate::common::{lat_lon_height_axes, lon_lat_height_axes, lon_lat_height_crs, ok};

// ===========================================================================
// Shared construction
// ===========================================================================

fn forward_step() -> Step {
    ok(Step::new(
        Method::GeographicGeocentric(GeocentricParams::new(
            GeocentricDirection::GeographicToGeocentric,
            cat::wgs84_ellipsoid(),
        )),
        lon_lat_height_axes(),
        None,
    ))
}

fn forward_pipeline() -> Pipeline {
    ok(
        Pipeline::builder(&lon_lat_height_crs(), cat::wgs84_geocentric())
            .step(forward_step())
            .build(),
    )
}

fn one(pipeline: &Pipeline, point: Coord3) -> PointOutcome<Coord3> {
    match pipeline.transform_3d(&[point], &TransformOptions::new()) {
        Ok(batch) => {
            let mut outcomes = batch.into_outcomes();
            outcomes.remove(0)
        }
        Err(error) => panic!("batch must run: {error}"),
    }
}

fn transformed(pipeline: &Pipeline, point: Coord3) -> Coord3 {
    match one(pipeline, point).transformed() {
        Some(result) => result,
        None => panic!("point must transform"),
    }
}

/// Degrees, minutes, seconds to decimal degrees, exact test arithmetic.
fn dms(degrees: f64, minutes: f64, seconds: f64) -> f64 {
    degrees + minutes / 60.0 + seconds / 3600.0
}

// ===========================================================================
// The worked examples
// ===========================================================================

// The GN 7-2 worked example point: 53 deg 48 min 33.82 sec N,
// 2 deg 07 min 46.38 sec E, h = 73.0 m on WGS 84, published as
// X = 3771793.97 m, Y = 140253.34 m, Z = 5124304.35 m (0.01 m precision).
const GN72_LON: (f64, f64, f64) = (2.0, 7.0, 46.38);
const GN72_LAT: (f64, f64, f64) = (53.0, 48.0, 33.82);
const GN72_H: f64 = 73.0;
const GN72_X: f64 = 3_771_793.97;
const GN72_Y: f64 = 140_253.34;
const GN72_Z: f64 = 5_124_304.35;

#[test]
fn geocentric_gn72_worked_example_reproduces_forward() {
    let result = transformed(
        &forward_pipeline(),
        Coord3 {
            x: dms(GN72_LON.0, GN72_LON.1, GN72_LON.2),
            y: dms(GN72_LAT.0, GN72_LAT.1, GN72_LAT.2),
            z: GN72_H,
        },
    );
    // Published to 0.01 m. The true value sits within 0.005 m of the
    // print, and the computation is exact to nanometers, so 0.0051 m
    // covers print rounding and nothing else.
    assert!((result.x - GN72_X).abs() <= 0.0051, "X: {}", result.x);
    assert!((result.y - GN72_Y).abs() <= 0.0051, "Y: {}", result.y);
    assert!((result.z - GN72_Z).abs() <= 0.0051, "Z: {}", result.z);
}

#[test]
fn geocentric_gn72_worked_example_reproduces_inverse() {
    let inverse = ok(forward_pipeline().inverse());
    let result = transformed(
        &inverse,
        Coord3 {
            x: GN72_X,
            y: GN72_Y,
            z: GN72_Z,
        },
    );
    // The inputs carry 0.005 m of print rounding, which maps to about
    // 5e-8 degrees horizontally and about 0.01 m in height; the bounds
    // below are those propagated roundings with margin, not the method's
    // own error, which is at the nanometer scale.
    assert!((result.x - dms(GN72_LON.0, GN72_LON.1, GN72_LON.2)).abs() <= 2e-7);
    assert!((result.y - dms(GN72_LAT.0, GN72_LAT.1, GN72_LAT.2)).abs() <= 2e-7);
    assert!((result.z - GN72_H).abs() <= 0.02);
}

#[test]
fn geocentric_vermeille_diomede_longitudes_reproduce() {
    // Vermeille (2011), Sect. 9: the two Diomede islands straddling the
    // antimeridian, given in the paper in kilometers, longitudes
    // published to 0.01 degrees. The engine renders longitude in
    // (-180, 180], so the paper's +190.94 reads as -169.06 here.
    let inverse = ok(forward_pipeline().inverse());
    let little = transformed(
        &inverse,
        Coord3 {
            x: -2_578_000.0,
            y: -504_900.0,
            z: 5_792_900.0,
        },
    );
    assert!((little.x - -168.92).abs() <= 0.005, "lon: {}", little.x);
    let big = transformed(
        &inverse,
        Coord3 {
            x: -2_577_100.0,
            y: -498_100.0,
            z: 5_793_900.0,
        },
    );
    assert!((big.x - -169.06).abs() <= 0.005, "lon: {}", big.x);
}

// ===========================================================================
// Domain honesty at the published boundary
// ===========================================================================

#[test]
fn geocentric_singular_disc_is_refused() {
    let inverse = ok(forward_pipeline().inverse());
    // Inside the disc (Z = 0, radius below a e^2, about 42.7 km for
    // WGS 84), and the Earth's center itself.
    for point in [
        Coord3 {
            x: 42_000.0,
            y: 0.0,
            z: 0.0,
        },
        Coord3 {
            x: 10_000.0,
            y: 10_000.0,
            z: 0.0,
        },
        Coord3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
    ] {
        let outcome = one(&inverse, point);
        match outcome.failure() {
            Some(TransformError::OutOfDomain { method, detail }) => {
                assert_eq!(method.to_string(), "EPSG:9602");
                assert!(detail.contains("singular disc"), "detail: {detail}");
            }
            other => panic!("expected the out-of-domain refusal, got {other:?}"),
        }
    }
}

#[test]
fn geocentric_points_beside_the_disc_compute() {
    let inverse = ok(forward_pipeline().inverse());
    // Just outside the disc radius in the equatorial plane, and just off
    // the disc plane inside its radius. Both are in the published domain.
    for point in [
        Coord3 {
            x: 42_698.0,
            y: 0.0,
            z: 0.0,
        },
        Coord3 {
            x: 42_000.0,
            y: 0.0,
            z: 0.001,
        },
        Coord3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
    ] {
        assert!(
            one(&inverse, point).transformed().is_some(),
            "point beside the disc must compute: {point:?}",
        );
    }
}

// ===========================================================================
// Properties
// ===========================================================================

/// The structured sample of poles, equator, the antimeridian at both
/// signs, high altitude, deep negative height, and ordinary points.
fn structured_samples() -> Vec<Coord3> {
    vec![
        Coord3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        Coord3 {
            x: 2.2945,
            y: 48.8584,
            z: 35.0,
        },
        Coord3 {
            x: -80.0053,
            y: 35.2271,
            z: 240.5,
        },
        Coord3 {
            x: 12.4924,
            y: 90.0,
            z: 0.0,
        },
        Coord3 {
            x: -45.0,
            y: -90.0,
            z: 1000.0,
        },
        Coord3 {
            x: 180.0,
            y: -16.5,
            z: -120.25,
        },
        Coord3 {
            x: -180.0,
            y: 71.3,
            z: 4000.0,
        },
        Coord3 {
            x: 91.25,
            y: 0.0,
            z: 10_000_000.0,
        },
        Coord3 {
            x: -135.5,
            y: 52.75,
            z: -6000.0,
        },
        Coord3 {
            x: 179.999_999,
            y: -89.999_999,
            z: 12.5,
        },
    ]
}

#[test]
fn geocentric_round_trip_stays_within_its_bound() {
    let forward = forward_pipeline();
    let inverse = ok(forward.inverse());
    // The documented bound: 2e-8 m. Angular deltas convert through the
    // semi-major axis, the largest surface scale, so they are never
    // understated; at the poles the longitude is compared as the
    // convention, not as a distance.
    let a = cat::wgs84_ellipsoid().semi_major_m();
    let to_radians = core::f64::consts::PI / 180.0;
    for sample in structured_samples() {
        let round = transformed(&inverse, transformed(&forward, sample));
        let lat_m = (round.y - sample.y).abs() * to_radians * a;
        let h_m = (round.z - sample.z).abs();
        let lon_scale = (sample.y * to_radians).cos() * a;
        let mut lon_delta = (round.x - sample.x).abs();
        if lon_delta > 180.0 {
            lon_delta = 360.0 - lon_delta;
        }
        let lon_m = lon_delta * to_radians * lon_scale;
        assert!(
            lat_m <= 2e-8 && h_m <= 2e-8 && (lon_m <= 2e-8 || sample.y.abs() >= 90.0),
            "round trip exceeded 2e-8 m at {sample:?}: lat {lat_m:.3e} h {h_m:.3e} lon {lon_m:.3e}",
        );
    }
}

#[test]
fn geocentric_polar_axis_longitude_is_the_documented_convention() {
    let inverse = ok(forward_pipeline().inverse());
    for z in [6_356_752.3, -6_356_752.3, 1.0e7] {
        let result = transformed(&inverse, Coord3 { x: 0.0, y: 0.0, z });
        assert!(result.x == 0.0, "polar longitude is zero by convention");
        assert!(
            (result.y.abs() - 90.0).abs() <= 1e-12,
            "polar latitude: {}",
            result.y,
        );
    }
}

#[test]
fn geocentric_axis_swap_composes_with_the_conversion() {
    // EPSG:4979 orders latitude first, and the swap step brings it to
    // the kernel's fixed interface. The composed pipeline must agree
    // with the direct one exactly, because the swap moves values and
    // never changes them.
    let swap = ok(Step::new(
        Method::AxisOrderChange(AxisOrderConfig::GeographicSwap3D),
        lat_lon_height_axes(),
        None,
    ));
    let composed = ok(
        Pipeline::builder(crate::common::crs_4979(), cat::wgs84_geocentric())
            .step(swap)
            .step(forward_step())
            .build(),
    );
    let direct = forward_pipeline();
    for sample in structured_samples() {
        let via_composed = transformed(
            &composed,
            Coord3 {
                x: sample.y,
                y: sample.x,
                z: sample.z,
            },
        );
        let via_direct = transformed(&direct, sample);
        assert!(
            via_composed == via_direct,
            "composition changed bits at {sample:?}",
        );
    }
}

// ===========================================================================
// Construction validation
// ===========================================================================

#[test]
fn geocentric_refuses_a_wrong_interface() {
    // Latitude-first axes are not the kernel's interface; the step must
    // say so at construction, never reinterpret.
    let result = Step::new(
        Method::GeographicGeocentric(GeocentricParams::new(
            GeocentricDirection::GeographicToGeocentric,
            cat::wgs84_ellipsoid(),
        )),
        lat_lon_height_axes(),
        None,
    );
    assert!(matches!(
        result,
        Err(PipelineConstructionError::InvalidParameter { .. })
    ));
}

#[test]
fn geocentric_refuses_endpoints_on_different_frames() {
    // The conversion changes representation, not datum, so a
    // NAD83(2011) source against the WGS 84 ensemble geocentric target
    // must refuse at construction.
    let nad83_source = geodesia::Crs::geographic(
        crate::common::local_id("nad83-lon-lat-h"),
        cat::nad83_2011().clone(),
        match geodesia::EllipsoidalCs::new(lon_lat_height_axes()) {
            Ok(cs) => cs,
            Err(error) => panic!("cs must build: {error}"),
        },
    )
    .build();
    let nad83_source = match nad83_source {
        Ok(crs) => crs,
        Err(error) => panic!("source must build: {error}"),
    };
    let result = Pipeline::builder(&nad83_source, cat::wgs84_geocentric())
        .step(forward_step())
        .build();
    match result {
        Err(PipelineConstructionError::InvalidParameter { field, reason }) => {
            assert_eq!(field, "Geographic/geocentric conversions");
            assert!(reason.contains("same frame"), "reason: {reason}");
        }
        other => panic!("expected the frame refusal, got {other:?}"),
    }
}

#[test]
fn geocentric_accepts_endpoints_on_one_ensemble() {
    // Both endpoints reference the WGS 84 ensemble (EPSG:6326), the same
    // frame identity, so the conversion builds.
    assert_eq!(forward_pipeline().steps().len(), 1);
}

// ===========================================================================
// Vocabulary and explanation
// ===========================================================================

#[test]
fn geocentric_out_of_domain_error_renders_method_and_boundary() {
    let inverse = ok(forward_pipeline().inverse());
    let outcome = one(
        &inverse,
        Coord3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
    );
    let Some(error) = outcome.failure() else {
        panic!("the center must refuse");
    };
    let rendered = error.to_string();
    assert!(
        rendered.contains("outside the domain of EPSG:9602"),
        "rendered: {rendered}",
    );
    assert!(rendered.contains("singular disc"), "rendered: {rendered}");
}

#[test]
fn geocentric_explanation_names_the_method_identity() {
    let rendered = forward_pipeline().explanation().to_string();
    assert!(rendered.contains("EPSG:9602"), "rendered: {rendered}");
    assert!(
        rendered.contains("Geographic/geocentric conversions"),
        "rendered: {rendered}",
    );
}

// ===========================================================================
// The angle domain and the magnitude domain (D62)
// ===========================================================================

#[test]
fn geocentric_latitudes_beyond_the_poles_are_refused() {
    let forward = forward_pipeline();
    for lat in [90.000_000_000_000_02, -90.000_000_000_000_02, 91.0, -135.0] {
        let outcome = one(
            &forward,
            Coord3 {
                x: 10.0,
                y: lat,
                z: 0.0,
            },
        );
        match outcome.failure() {
            Some(error @ TransformError::OutOfDomain { .. }) => assert_eq!(
                error.to_string(),
                "outside the domain of EPSG:9602: latitudes must lie between -90 and 90 degrees \
                 inclusive; beyond them the value is not a latitude"
            ),
            other => panic!("expected the out-of-domain refusal, got {other:?}"),
        }
    }
    // The poles themselves are on the ellipsoid and convert.
    for lat in [90.0, -90.0] {
        let z = transformed(
            &forward,
            Coord3 {
                x: 0.0,
                y: lat,
                z: 0.0,
            },
        )
        .z;
        assert!((z.abs() - 6_356_752.314_245_179).abs() <= 1.0e-6);
    }
}

#[test]
fn geocentric_longitude_convention_is_the_shared_wrap() {
    let forward = forward_pipeline();
    // A whole-turn alias reaches the kernel through the wrapping rule,
    // whose degree arithmetic rounds the alias onto the in-range value
    // within an ulp or two. The converted point agrees to that same ulp
    // scale (the in-range input itself is untouched, bit for bit, as
    // the in-crate convention test pins).
    let close = |a: f64, b: f64| {
        let gap = a
            .to_bits()
            .cast_signed()
            .abs_diff(b.to_bits().cast_signed());
        gap <= 4 || (a - b).abs() <= 1.0e-9
    };
    for (lon, lat) in [(2.129_55, 53.809_394), (-179.5, -12.0), (180.0, 33.0)] {
        let base = transformed(
            &forward,
            Coord3 {
                x: lon,
                y: lat,
                z: 73.0,
            },
        );
        for turns in [360.0, -360.0, 720.0] {
            let wrapped = transformed(
                &forward,
                Coord3 {
                    x: lon + turns,
                    y: lat,
                    z: 73.0,
                },
            );
            assert!(close(base.x, wrapped.x), "{} vs {}", base.x, wrapped.x);
            assert!(close(base.y, wrapped.y), "{} vs {}", base.y, wrapped.y);
            assert!(close(base.z, wrapped.z), "{} vs {}", base.z, wrapped.z);
        }
    }
    // Exactly -180 takes the +180 convention, the same meridian and the
    // same point, component for component.
    let at_plus = transformed(
        &forward,
        Coord3 {
            x: 180.0,
            y: 10.0,
            z: 0.0,
        },
    );
    let at_minus = transformed(
        &forward,
        Coord3 {
            x: -180.0,
            y: 10.0,
            z: 0.0,
        },
    );
    assert_eq!(at_plus.x.to_bits(), at_minus.x.to_bits());
    assert_eq!(at_plus.y.to_bits(), at_minus.y.to_bits());
    assert_eq!(at_plus.z.to_bits(), at_minus.z.to_bits());
}

#[test]
fn geocentric_magnitude_bound_is_pinned_at_its_edge() {
    let inverse = ok(forward_pipeline().inverse());
    // M = a 2^168 for WGS 84 (far below the 2^511 cap), exact.
    let bound = 6_378_137.0 * 2.0_f64.powi(168);
    let beyond = f64::from_bits(bound.to_bits() + 1);
    // The bound itself computes, every component placement of it.
    for point in [
        Coord3 {
            x: bound,
            y: 0.0,
            z: 0.0,
        },
        Coord3 {
            x: bound,
            y: bound,
            z: bound,
        },
        Coord3 {
            x: 100.0,
            y: -bound,
            z: 4.2e6,
        },
    ] {
        assert!(
            one(&inverse, point).transformed().is_some(),
            "the bound must compute"
        );
    }
    // One representable step beyond refuses, on any component.
    for point in [
        Coord3 {
            x: beyond,
            y: 0.0,
            z: 0.0,
        },
        Coord3 {
            x: 4.2e6,
            y: beyond,
            z: 10.0,
        },
        Coord3 {
            x: 4.2e6,
            y: 10.0,
            z: -beyond,
        },
    ] {
        match one(&inverse, point).failure() {
            Some(error @ TransformError::OutOfDomain { .. }) => assert_eq!(
                error.to_string(),
                "outside the domain of EPSG:9602: the coordinate magnitude exceeds the bound \
                 within which every intermediate of the closed-form inverse is proven finite \
                 (2^168 times the semi-major axis, capped at 2^511 meters)"
            ),
            other => panic!("expected the out-of-domain refusal, got {other:?}"),
        }
    }
}
