// tests/reference/construction.rs

//! Construction errors: every variant is produced by at least one input,
//! and every error renders its reason.

use geodesia::catalog::core as cat;
use geodesia::{
    Authority, Axis, AxisDirection, Code, ConstructionError, Ellipsoid, EllipsoidalCs,
    EnsembleInfo, Epoch, GeographicBbox, ObjectId, PrimeMeridian, Unit, UnitKind,
};

#[test]
fn construction_refuses_a_non_finite_value() {
    // NaN and infinity never enter a core type.
    assert!(matches!(
        Ellipsoid::from_flattening(ObjectId::epsg(0), f64::NAN, 0.003),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    assert!(matches!(
        Ellipsoid::from_inverse_flattening(ObjectId::epsg(0), 6_378_137.0, f64::INFINITY),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    assert!(matches!(
        Epoch::new(f64::NAN),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    assert!(matches!(
        Unit::linear(ObjectId::epsg(0), f64::INFINITY),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    assert!(matches!(
        PrimeMeridian::new(ObjectId::epsg(0), f64::NAN, cat::degree().clone()),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
}

#[test]
fn construction_refuses_a_non_positive_value() {
    assert!(matches!(
        EnsembleInfo::new(0.0),
        Err(ConstructionError::NonPositiveValue { .. })
    ));
    assert!(matches!(
        Ellipsoid::from_flattening(ObjectId::epsg(0), -1.0, 0.003),
        Err(ConstructionError::NonPositiveValue { .. })
    ));
    assert!(matches!(
        Unit::angular(ObjectId::epsg(0), 0.0),
        Err(ConstructionError::NonPositiveValue { .. })
    ));
    // Domain violations use the same variant with the bound named in the
    // field text, here a latitude beyond 90 degrees.
    assert!(matches!(
        GeographicBbox::new(0.0, -91.0, 10.0, 10.0),
        Err(ConstructionError::NonPositiveValue { .. })
    ));
}

#[test]
fn construction_refuses_a_wrong_axis_count() {
    let one_axis = vec![Axis::new(AxisDirection::North, cat::degree().clone())];
    assert!(matches!(
        EllipsoidalCs::new(one_axis),
        Err(ConstructionError::AxisArity {
            expected_min: 2,
            expected_max: 3,
            got: 1
        })
    ));
    // The upper bound holds too. A fourth axis is refused, not ignored.
    let four_axes = vec![
        Axis::new(AxisDirection::North, cat::degree().clone()),
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::Up, cat::meter().clone()),
        Axis::new(AxisDirection::Down, cat::meter().clone()),
    ];
    assert!(matches!(
        EllipsoidalCs::new(four_axes),
        Err(ConstructionError::AxisArity {
            expected_min: 2,
            expected_max: 3,
            got: 4
        })
    ));
}

#[test]
fn construction_refuses_a_unit_of_the_wrong_kind() {
    // A latitude axis in meters is the classic silent-wrongness setup; it
    // must fail at construction, not at use.
    let axes = vec![
        Axis::new(AxisDirection::North, cat::meter().clone()),
        Axis::new(AxisDirection::East, cat::degree().clone()),
    ];
    assert!(matches!(
        EllipsoidalCs::new(axes),
        Err(ConstructionError::UnitKindMismatch {
            axis: Some(0),
            expected: UnitKind::Angular,
            ..
        })
    ));
}

#[test]
fn construction_refuses_a_repeated_axis_direction() {
    let axes = vec![
        Axis::new(AxisDirection::North, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
    ];
    assert!(matches!(
        EllipsoidalCs::new(axes),
        Err(ConstructionError::DuplicateAxisDirection {
            direction: AxisDirection::North
        })
    ));
}

#[test]
fn construction_refuses_invalid_text() {
    assert!(matches!(
        Code::text(""),
        Err(ConstructionError::InvalidText { .. })
    ));
    assert!(matches!(
        Code::text("has space"),
        Err(ConstructionError::InvalidText { .. })
    ));
    // Reserved well-known names cannot become custom authorities.
    assert!(matches!(
        Authority::custom("epsg"),
        Err(ConstructionError::InvalidText { .. })
    ));
}

#[test]
fn construction_errors_render_and_compare() {
    // The vocabulary is usable. Errors display a reason and compare for
    // test assertions.
    let err = ConstructionError::NonFiniteValue { field: "example" };
    assert_eq!(err.to_string(), "non-finite value for example");
    assert_eq!(err, err.clone());
}
