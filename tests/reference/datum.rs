// tests/reference/datum.rs

//! Datum comparison: identity, single realizations, and ensembles.
//!
//! Identical identities are the same frame, ensemble or not; two
//! different single realizations are different frames; any pair with an
//! ensemble on one side is ambiguous up to the larger ensemble accuracy,
//! never plainly different. The registry supplies one real ensemble (WGS
//! 84, EPSG:6326), and a second is built under a custom authority so that
//! two-sided cases are covered.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{
    Authority, Code, ConstructionError, DatumSameness, EnsembleInfo, GeodeticDatum, ObjectId,
};

/// A synthetic datum ensemble under a custom authority, built through the
/// normal validated path, with no catalog entry.
fn synthetic_ensemble() -> Result<GeodeticDatum, ConstructionError> {
    let authority = Authority::custom("GEODESIA-TEST")?;
    let id = ObjectId::new(authority, Code::text("SYNTH-ENSEMBLE")?);
    GeodeticDatum::new(id, cat::grs80().clone(), cat::greenwich().clone())
        .ensemble(EnsembleInfo::new(3.5)?)
        .build()
}

#[test]
fn datum_same_identity_is_exact_and_authority_qualified() {
    assert!(cat::wgs84_geographic_2d().same_identity(cat::wgs84_geographic_2d()));
    assert!(!cat::wgs84_geographic_2d().same_identity(cat::ogc_crs84()));
    assert!(!cat::wgs84_geographic_2d().same_identity(cat::wgs84_geographic_3d()));
}

#[test]
fn datum_equal_identities_are_the_same_frame_even_for_ensembles() {
    // Identity-equal single realizations.
    assert!(matches!(
        cat::nad83_2011().same_frame_identity(cat::nad83_2011()),
        DatumSameness::SameFrame
    ));
    // Identity-equal ensembles name the same catalog entity.
    assert!(matches!(
        cat::wgs84_ensemble().same_frame_identity(cat::wgs84_ensemble()),
        DatumSameness::SameFrame
    ));
}

#[test]
fn datum_different_single_realizations_are_different_frames() {
    for (a, b) in [
        (cat::nad83(), cat::nad83_2011()),
        (cat::nad83_2011(), cat::wgs72()),
        (cat::nad83(), cat::wgs84_g2296()),
        (cat::wgs72(), cat::wgs84_g2296()),
    ] {
        assert!(matches!(
            a.same_frame_identity(b),
            DatumSameness::DifferentFrames
        ));
        assert!(matches!(
            b.same_frame_identity(a),
            DatumSameness::DifferentFrames
        ));
    }
}

#[test]
fn datum_one_sided_ensemble_is_ensemble_involved_both_ways() {
    // Ensemble as source.
    match cat::wgs84_ensemble().same_frame_identity(cat::nad83_2011()) {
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
    // Ensemble as target.
    match cat::nad83().same_frame_identity(cat::wgs84_ensemble()) {
        DatumSameness::EnsembleInvolved {
            ensemble_accuracy_m,
            source_is_ensemble,
            target_is_ensemble,
        } => {
            assert_eq!(ensemble_accuracy_m, 2.0);
            assert!(!source_is_ensemble);
            assert!(target_is_ensemble);
        }
        other => panic!("expected EnsembleInvolved, got {other:?}"),
    }
}

#[test]
fn datum_both_sides_ensemble_reports_the_worst_spread() -> Result<(), ConstructionError> {
    let synth = synthetic_ensemble()?;
    match cat::wgs84_ensemble().same_frame_identity(&synth) {
        DatumSameness::EnsembleInvolved {
            ensemble_accuracy_m,
            source_is_ensemble,
            target_is_ensemble,
        } => {
            // max(2.0, 3.5), since the ambiguity is bounded by the worst
            // spread.
            assert_eq!(ensemble_accuracy_m, 3.5);
            assert!(source_is_ensemble);
            assert!(target_is_ensemble);
        }
        other => panic!("expected EnsembleInvolved, got {other:?}"),
    }
    Ok(())
}

#[test]
fn datum_every_catalog_frame_pair_is_classified() -> Result<(), ConstructionError> {
    let synth = synthetic_ensemble()?;
    // (datum, is_ensemble) over every catalog frame plus the synthetic
    // ensemble.
    let world: Vec<(&GeodeticDatum, bool)> = vec![
        (cat::wgs84_ensemble(), true),
        (cat::wgs84_g2296(), false),
        (cat::nad83(), false),
        (cat::nad83_2011(), false),
        (cat::wgs72(), false),
        (&synth, true),
    ];
    for (a, a_ens) in &world {
        for (b, b_ens) in &world {
            let verdict = a.same_frame_identity(b);
            if a.id() == b.id() {
                assert!(
                    matches!(verdict, DatumSameness::SameFrame),
                    "{} vs {}",
                    a.id(),
                    b.id()
                );
            } else if *a_ens || *b_ens {
                assert!(
                    matches!(verdict, DatumSameness::EnsembleInvolved { .. }),
                    "{} vs {}",
                    a.id(),
                    b.id()
                );
            } else {
                assert!(
                    matches!(verdict, DatumSameness::DifferentFrames),
                    "{} vs {}",
                    a.id(),
                    b.id()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn datum_crs_comparison_delegates_to_the_datum() {
    // CRS-level same_datum answers exactly as the datum-level comparison.
    let via_crs = cat::nad83_2011_geographic_2d().same_datum(cat::wgs84_geographic_2d());
    let via_datum = cat::nad83_2011().same_frame_identity(cat::wgs84_ensemble());
    assert_eq!(via_crs, via_datum);
    // Projected CRSs compare through their base datum.
    assert!(matches!(
        cat::nad83_2011_north_carolina_ftus().same_datum(cat::nad83_2011_geographic_2d()),
        DatumSameness::SameFrame
    ));
}
