// tests/reference/crs.rs

//! Coordinate reference systems: identity, axis order, and the datum
//! ambiguity report.
//!
//! The ambiguity report for a transformation from NAD83 to WGS 84 with no
//! realization chosen is asserted verbatim. EPSG:4326 and OGC:CRS84 share
//! a datum but not an identity, and the difference is their axis order.
//! Each numeric expectation is source-traced in a comment.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{
    AxisDirection, ConstructionError, Crs, CrsDefinition, DatumSameness, ObjectId, UnitKind,
    describe_datum_ambiguity,
};

/// EPSG:4269 (NAD83 geographic 2D), hand-built in the test world over the
/// catalog's NAD83 frame through the normal validated builder path.
/// Source for the definition: EPSG Geodetic Parameter Dataset, CRS 4269
/// (datum 6269; ellipsoidal CS, latitude north then longitude east, both
/// degree), verified against the registry's WKT renderings.
fn crs_4269() -> Result<Crs, ConstructionError> {
    let cs = geodesia::EllipsoidalCs::new(vec![
        geodesia::Axis::new(AxisDirection::North, cat::degree().clone()),
        geodesia::Axis::new(AxisDirection::East, cat::degree().clone()),
    ])?;
    Crs::geographic(ObjectId::epsg(4269), cat::nad83().clone(), cs).build()
}

#[test]
fn crs_catalog_entities_construct_through_constants() {
    // NAD83 (EPSG:6269): single frame, as the registry publishes it.
    let nad83 = cat::nad83();
    assert_eq!(nad83.id(), &ObjectId::epsg(6269));
    assert!(!nad83.is_ensemble());
    assert!(nad83.frame_epoch().is_none());

    // NAD83(2011) (EPSG:1116): static realization, no frame epoch.
    let nad83_2011 = cat::nad83_2011();
    assert_eq!(nad83_2011.id(), &ObjectId::epsg(1116));
    assert!(!nad83_2011.is_ensemble());
    assert!(nad83_2011.frame_epoch().is_none());

    // WGS 84 ensemble (EPSG:6326): ensemble accuracy 2.0 m (registry
    // ENSEMBLEACCURACY[2.0], verified).
    let ensemble = cat::wgs84_ensemble();
    assert!(ensemble.is_ensemble());
    let acc = ensemble.ensemble().map(geodesia::EnsembleInfo::accuracy_m);
    assert_eq!(acc, Some(2.0));

    // The State Plane zone (EPSG:6543) constructs through the same path.
    let zone = cat::nad83_2011_north_carolina_ftus();
    assert_eq!(zone.id(), &ObjectId::epsg(6543));
}

#[test]
fn crs_ambiguity_report_for_nad83_to_wgs84_is_verbatim() -> Result<(), ConstructionError> {
    // "Transform NAD83 -> WGS 84, no realization given": EPSG:4269 to
    // EPSG:4326. The characterized ambiguity is on the target side, the
    // WGS 84 ensemble (EPSG:6326, 2.0 m) carried by 4326's datum, and the
    // report must be produced from in-type data alone.
    let source = crs_4269()?;
    let target = cat::wgs84_geographic_2d();
    let report =
        describe_datum_ambiguity(&source, target).expect_some("ambiguity report must exist");

    // Structured facts first.
    assert_eq!(report.source_crs(), &ObjectId::epsg(4269));
    assert_eq!(report.target_crs(), &ObjectId::epsg(4326));
    assert_eq!(report.source_datum(), &ObjectId::epsg(6269));
    assert_eq!(report.target_datum(), &ObjectId::epsg(6326));
    assert_eq!(report.source_ensemble_accuracy_m(), None);
    assert_eq!(report.target_ensemble_accuracy_m(), Some(2.0));

    // The rendered message, asserted verbatim.
    let expected = "datum ambiguity: a transformation from EPSG:4269 to EPSG:4326 cannot be characterized without a realization choice\n  source datum EPSG:6269 identifies a single reference frame\n  target datum EPSG:6326 is a datum ensemble (ensemble accuracy 2 m); no member realization was given\n  ensemble member realizations are not identified by the loaded catalog; choose a coordinate reference system bound to an explicit realization to obtain a characterized transformation";
    assert_eq!(report.to_string(), expected);
    Ok(())
}

#[test]
fn crs_ambiguity_report_has_the_same_shape_reversed() -> Result<(), ConstructionError> {
    // The reverse direction reports the ensemble on the source side.
    let target = crs_4269()?;
    let source = cat::wgs84_geographic_2d();
    let report =
        describe_datum_ambiguity(source, &target).expect_some("ambiguity report must exist");
    assert_eq!(report.source_ensemble_accuracy_m(), Some(2.0));
    assert_eq!(report.target_ensemble_accuracy_m(), None);
    Ok(())
}

#[test]
fn crs_ambiguity_report_is_absent_when_nothing_is_ambiguous() -> Result<(), ConstructionError> {
    // Same datum identity on both sides (4326 vs CRS84), so there is
    // nothing to disambiguate.
    assert!(describe_datum_ambiguity(cat::wgs84_geographic_2d(), cat::ogc_crs84()).is_none());
    // Two single realizations (4269 vs 6318) pose a selection question,
    // not an identity ambiguity.
    let a = crs_4269()?;
    assert!(describe_datum_ambiguity(&a, cat::nad83_2011_geographic_2d()).is_none());
    Ok(())
}

#[test]
fn crs_crs84_and_4326_share_a_datum_but_not_an_identity() {
    let wgs84 = cat::wgs84_geographic_2d();
    let crs84 = cat::ogc_crs84();

    assert!(!wgs84.same_identity(crs84));
    assert!(matches!(wgs84.same_datum(crs84), DatumSameness::SameFrame));

    // And the difference that makes them non-interchangeable is axis
    // order.
    let (
        CrsDefinition::Geographic { cs: cs_4326, .. },
        CrsDefinition::Geographic { cs: cs_84, .. },
    ) = (wgs84.definition(), crs84.definition())
    else {
        panic!("both must be geographic");
    };
    assert_eq!(cs_4326.axes()[0].direction(), AxisDirection::North);
    assert_eq!(cs_4326.axes()[1].direction(), AxisDirection::East);
    assert_eq!(cs_84.axes()[0].direction(), AxisDirection::East);
    assert_eq!(cs_84.axes()[1].direction(), AxisDirection::North);
}

#[test]
fn crs_ensemble_and_member_are_ambiguous() {
    // WGS 84 ensemble (EPSG:6326) vs WGS 84 (G2296) (EPSG:1383). The
    // identities differ and one side is an ensemble, so the pair is never
    // plainly different.
    let sameness = cat::wgs84_ensemble().same_frame_identity(cat::wgs84_g2296());
    match sameness {
        DatumSameness::EnsembleInvolved {
            ensemble_accuracy_m,
            source_is_ensemble,
            target_is_ensemble,
        } => {
            assert_eq!(ensemble_accuracy_m, 2.0);
            assert!(source_is_ensemble);
            assert!(!target_is_ensemble);
        }
        other => panic!("expected EnsembleInvolved, got {other:?}"),
    }
}

#[test]
fn crs_dynamic_frame_epoch_is_readable() {
    // WGS 84 (G2296): frame reference epoch 2024.0 (registry
    // DYNAMIC[FRAMEEPOCH[2024]], verified).
    let epoch = cat::wgs84_g2296().frame_epoch();
    assert_eq!(epoch.map(geodesia::Epoch::value), Some(2024.0));
    // WGS 72: frame reference epoch 1972.0 (registry
    // DYNAMIC[FRAMEEPOCH[1972]], verified).
    let epoch72 = cat::wgs72().frame_epoch();
    assert_eq!(epoch72.map(geodesia::Epoch::value), Some(1972.0));
}

#[test]
fn crs_state_plane_zone_is_fully_stated() {
    // EPSG:6543: projected on NAD83(2011), Lambert Conic Conformal (2SP)
    // (EPSG:9802), easting/northing in US survey feet (EPSG:9003,
    // exactly 1200/3937 m). Sources as in the catalog entry comments.
    let zone = cat::nad83_2011_north_carolina_ftus();
    assert_eq!(zone.datum().id(), &ObjectId::epsg(1116));

    let CrsDefinition::Projected {
        base,
        conversion,
        cs,
    } = zone.definition()
    else {
        panic!("EPSG:6543 must be projected");
    };
    assert_eq!(base.id(), &ObjectId::epsg(6318));
    assert_eq!(conversion.method(), &ObjectId::epsg(9802));

    // Axis units: both axes US survey foot, exactly 1200/3937 m.
    for axis in cs.axes() {
        assert_eq!(axis.unit().kind(), UnitKind::Linear);
        assert_eq!(axis.unit().id(), &ObjectId::epsg(9003));
        assert_eq!(axis.unit().base_factor(), 1200.0 / 3937.0);
    }

    // Spot-check the defining parameters (registry values, verified).
    // The easting at false origin is exactly 2 000 000 ftUS.
    let easting = conversion
        .parameters()
        .iter()
        .find(|p| p.name() == "Easting at false origin")
        .expect_some("parameter must exist");
    assert_eq!(easting.value(), 2_000_000.0);
    assert_eq!(easting.unit().id(), &ObjectId::epsg(9003));
}

// ===========================================================================
// Small helper: Option::expect without the denied `expect` lint. The
// workspace denies expect/unwrap so that production code cannot use them;
// in tests, failure must still be loud, so this panics with the message.
// ===========================================================================

trait ExpectSome<T> {
    fn expect_some(self, message: &str) -> T;
}

impl<T> ExpectSome<T> for Option<T> {
    fn expect_some(self, message: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("{message}"),
        }
    }
}
