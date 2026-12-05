// tests/reference/catalog.rs

//! The core catalog: every entry constructs, every named constant is the
//! catalog's own object, and every value matches its source.
//!
//! A constant and the lookup for the same identity return the same
//! `'static` object, so they are compared by address. Each numeric
//! expectation repeats the source-traced value recorded beside the
//! catalog entry; none is written from memory.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{Authority, Code, EnsembleStatus, ObjectId, UnitKind};

fn epsg(code: u32) -> ObjectId {
    ObjectId::epsg(code)
}

#[test]
fn catalog_unit_constants_are_catalog_lookups() {
    let catalog = cat::core_catalog();
    for (constant, code) in [
        (cat::meter(), 9001),
        (cat::degree(), 9102),
        (cat::us_survey_foot(), 9003),
    ] {
        let looked_up = catalog
            .unit(&epsg(code))
            .unwrap_or_else(|| panic!("EPSG:{code}"));
        assert!(
            core::ptr::eq(constant, looked_up),
            "EPSG:{code} must be one object"
        );
    }
}

#[test]
fn catalog_ellipsoid_and_meridian_constants_are_catalog_lookups() {
    let catalog = cat::core_catalog();
    for (constant, code) in [
        (cat::grs80(), 7019),
        (cat::wgs84_ellipsoid(), 7030),
        (cat::popular_visualisation_sphere(), 7059),
    ] {
        let looked_up = catalog
            .ellipsoid(&epsg(code))
            .unwrap_or_else(|| panic!("EPSG:{code}"));
        assert!(
            core::ptr::eq(constant, looked_up),
            "EPSG:{code} must be one object"
        );
    }
    let greenwich = catalog.prime_meridian(&epsg(8901));
    assert!(greenwich.is_some_and(|pm| core::ptr::eq(cat::greenwich(), pm)));
}

#[test]
fn catalog_frame_constants_are_catalog_lookups() {
    let catalog = cat::core_catalog();
    for (constant, code) in [
        (cat::wgs84_ensemble(), 6326),
        (cat::wgs84_g2296(), 1383),
        (cat::nad83(), 6269),
        (cat::nad83_2011(), 1116),
        (cat::wgs72(), 6322),
    ] {
        let looked_up = catalog
            .datum(&epsg(code))
            .unwrap_or_else(|| panic!("EPSG:{code}"));
        assert!(
            core::ptr::eq(constant, looked_up),
            "EPSG:{code} must be one object"
        );
    }
}

#[test]
fn catalog_crs_constants_are_catalog_lookups() {
    let catalog = cat::core_catalog();
    for (constant, code) in [
        (cat::wgs84_geographic_2d(), 4326),
        (cat::wgs84_geographic_3d(), 4979),
        (cat::wgs84_geocentric(), 4978),
        (cat::nad83_2011_geographic_2d(), 6318),
        (cat::wgs84_pseudo_mercator(), 3857),
        (cat::nad83_2011_north_carolina_ftus(), 6543),
    ] {
        let looked_up = catalog
            .crs(&epsg(code))
            .unwrap_or_else(|| panic!("EPSG:{code}"));
        assert!(
            core::ptr::eq(constant, looked_up),
            "EPSG:{code} must be one object"
        );
    }
    // OGC:CRS84 is the one non-EPSG identity.
    let crs84_id = ObjectId::new(
        Authority::OGC,
        match Code::text("CRS84") {
            Ok(code) => code,
            Err(error) => panic!("CRS84 is a valid code: {error}"),
        },
    );
    let looked_up = catalog.crs(&crs84_id);
    assert!(looked_up.is_some_and(|crs| core::ptr::eq(cat::ogc_crs84(), crs)));
}

#[test]
fn catalog_unit_values_match_their_sources() {
    // Meter: SI base, factor 1 (EPSG:9001).
    assert_eq!(cat::meter().kind(), UnitKind::Linear);
    assert_eq!(cat::meter().base_factor(), 1.0);
    // Degree: exactly pi/180 radians (EPSG:9102).
    assert_eq!(cat::degree().kind(), UnitKind::Angular);
    assert_eq!(cat::degree().base_factor(), core::f64::consts::PI / 180.0);
    // US survey foot: exactly 1200/3937 m (EPSG:9003).
    assert_eq!(cat::us_survey_foot().kind(), UnitKind::Linear);
    assert_eq!(cat::us_survey_foot().base_factor(), 1200.0 / 3937.0);
}

#[test]
fn catalog_ellipsoid_values_match_their_sources() {
    // GRS 1980 (EPSG:7019): a = 6378137, 1/f = 298.257222101.
    assert_eq!(cat::grs80().semi_major_m(), 6_378_137.0);
    assert_eq!(cat::grs80().inverse_flattening(), Some(298.257_222_101));
    // WGS 84 (EPSG:7030): a = 6378137, 1/f = 298.257223563.
    assert_eq!(cat::wgs84_ellipsoid().semi_major_m(), 6_378_137.0);
    assert_eq!(
        cat::wgs84_ellipsoid().inverse_flattening(),
        Some(298.257_223_563)
    );
    // Popular Visualisation Sphere (EPSG:7059): radius 6378137, sphere.
    assert!(cat::popular_visualisation_sphere().is_sphere());
    assert_eq!(
        cat::popular_visualisation_sphere().semi_major_m(),
        6_378_137.0
    );
    // Greenwich (EPSG:8901): longitude 0 degrees.
    assert_eq!(cat::greenwich().greenwich_longitude(), 0.0);
    assert_eq!(cat::greenwich().unit().id(), &epsg(9102));
}

#[test]
fn catalog_frame_values_match_their_sources() {
    // WGS 84 ensemble: accuracy 2.0 m; WGS 84 ellipsoid.
    assert_eq!(
        cat::wgs84_ensemble().ensemble_status(),
        EnsembleStatus::Ensemble { accuracy_m: 2.0 }
    );
    assert_eq!(cat::wgs84_ensemble().ellipsoid().id(), &epsg(7030));
    // G2296: dynamic, epoch 2024.0, WGS 84 ellipsoid.
    assert_eq!(
        cat::wgs84_g2296().frame_epoch().map(geodesia::Epoch::value),
        Some(2024.0)
    );
    assert_eq!(cat::wgs84_g2296().ellipsoid().id(), &epsg(7030));
    // NAD83 (EPSG:6269): single frame on GRS 1980.
    assert_eq!(
        cat::nad83().ensemble_status(),
        EnsembleStatus::SingleRealization
    );
    assert_eq!(cat::nad83().ellipsoid().id(), &epsg(7019));
    // NAD83(2011): single frame on GRS 1980, no frame epoch (static).
    assert!(cat::nad83_2011().frame_epoch().is_none());
    assert_eq!(cat::nad83_2011().ellipsoid().id(), &epsg(7019));
    // WGS 72: dynamic, epoch 1972.0, WGS 72 ellipsoid (EPSG:7043,
    // a = 6378135, 1/f = 298.26) embedded by value.
    assert_eq!(
        cat::wgs72().frame_epoch().map(geodesia::Epoch::value),
        Some(1972.0)
    );
    assert_eq!(cat::wgs72().ellipsoid().id(), &epsg(7043));
    assert_eq!(cat::wgs72().ellipsoid().semi_major_m(), 6_378_135.0);
    assert_eq!(cat::wgs72().ellipsoid().inverse_flattening(), Some(298.26));
}

#[test]
fn catalog_pseudo_mercator_matches_its_source() {
    // EPSG:3857: method 1024 on base 4326; all four parameters zero.
    let geodesia::CrsDefinition::Projected {
        base, conversion, ..
    } = cat::wgs84_pseudo_mercator().definition()
    else {
        panic!("EPSG:3857 must be projected");
    };
    assert_eq!(base.id(), &epsg(4326));
    assert_eq!(base.datum().id(), &epsg(6326));
    assert_eq!(conversion.method(), &epsg(1024));
    assert_eq!(conversion.parameters().len(), 4);
    for parameter in conversion.parameters() {
        assert_eq!(parameter.value(), 0.0);
    }
}

#[test]
fn catalog_north_carolina_zone_matches_its_source() {
    // EPSG:6543 defining parameters, registry values verified:
    // 33.75, -79, 36 + 10/60, 34 + 20/60 degrees; 2 000 000 and 0 ftUS.
    let geodesia::CrsDefinition::Projected { conversion, .. } =
        cat::nad83_2011_north_carolina_ftus().definition()
    else {
        panic!("EPSG:6543 must be projected");
    };
    let value_of = |name: &str| -> f64 {
        conversion
            .parameters()
            .iter()
            .find(|p| p.name() == name)
            .map_or_else(
                || panic!("missing parameter {name}"),
                geodesia::ConversionParameter::value,
            )
    };
    assert_eq!(value_of("Latitude of false origin"), 33.75);
    assert_eq!(value_of("Longitude of false origin"), -79.0);
    assert_eq!(
        value_of("Latitude of 1st standard parallel"),
        36.0 + 10.0 / 60.0
    );
    assert_eq!(
        value_of("Latitude of 2nd standard parallel"),
        34.0 + 20.0 / 60.0
    );
    assert_eq!(value_of("Easting at false origin"), 2_000_000.0);
    assert_eq!(value_of("Northing at false origin"), 0.0);
}

#[test]
fn catalog_extents_match_their_sources() {
    // EPSG:6318 area of use crosses the antimeridian:
    // BBOX[14.92,167.65,74.71,-63.88] in south, west, north, east order.
    let Some(geodesia::Extent::BoundingBox(bbox)) = cat::nad83_2011_geographic_2d().extent() else {
        panic!("EPSG:6318 must carry its bounding box");
    };
    assert!(bbox.crosses_antimeridian());
    assert_eq!(bbox.west_deg(), 167.65);
    assert_eq!(bbox.south_deg(), 14.92);
    assert_eq!(bbox.east_deg(), -63.88);
    assert_eq!(bbox.north_deg(), 74.71);

    // EPSG:3857: BBOX[-85.06,-180,85.06,180].
    let Some(geodesia::Extent::BoundingBox(bbox)) = cat::wgs84_pseudo_mercator().extent() else {
        panic!("EPSG:3857 must carry its bounding box");
    };
    assert_eq!(bbox.south_deg(), -85.06);
    assert_eq!(bbox.north_deg(), 85.06);
    assert!(!bbox.crosses_antimeridian());

    // EPSG:6543: BBOX[33.83,-84.33,36.59,-75.38].
    let Some(geodesia::Extent::BoundingBox(bbox)) = cat::nad83_2011_north_carolina_ftus().extent()
    else {
        panic!("EPSG:6543 must carry its bounding box");
    };
    assert_eq!(bbox.west_deg(), -84.33);
    assert_eq!(bbox.south_deg(), 33.83);
    assert_eq!(bbox.east_deg(), -75.38);
    assert_eq!(bbox.north_deg(), 36.59);
}

#[test]
fn catalog_crs_definitions_have_expected_shapes() {
    assert!(matches!(
        cat::wgs84_geographic_2d().definition(),
        geodesia::CrsDefinition::Geographic { .. }
    ));
    assert!(matches!(
        cat::wgs84_geographic_3d().definition(),
        geodesia::CrsDefinition::Geographic { .. }
    ));
    assert!(matches!(
        cat::wgs84_geocentric().definition(),
        geodesia::CrsDefinition::Geocentric { .. }
    ));
    // The 3D geographic CRS has three axes; the geocentric CRS's axes are
    // all linear meters.
    let geodesia::CrsDefinition::Geographic { cs, .. } = cat::wgs84_geographic_3d().definition()
    else {
        panic!("EPSG:4979 must be geographic");
    };
    assert_eq!(cs.dimension(), 3);
    let geodesia::CrsDefinition::Geocentric { cs, .. } = cat::wgs84_geocentric().definition()
    else {
        panic!("EPSG:4978 must be geocentric");
    };
    assert_eq!(cs.dimension(), 3);
    for axis in cs.axes() {
        assert_eq!(axis.unit().id(), &epsg(9001));
    }
}
