// tests/catalog/records.rs

//! Records: plain data built through the `const` constructors, optional
//! fields through their setters, and the identity's rendering.

use geodesia::catalog::record::{
    CrsKindRecord, DatumRecord, DecimalValue, OperationKindRecord, OperationRecord, Provenance,
    RecordId, RecordStatus, UnitFactor, UnitKindRecord, UnitRecord,
};

#[test]
fn records_identity_renders_as_authority_and_code() {
    let id = RecordId::new("EPSG", 4326);
    assert_eq!(id.authority, "EPSG");
    assert_eq!(id.code, 4326);
    assert_eq!(id.to_string(), "EPSG:4326");
}

#[test]
fn records_new_fills_optional_fields_with_their_empty_values() {
    let unit = UnitRecord::new(
        RecordId::new("TEST", 1),
        "test unit",
        UnitKindRecord::Linear,
        UnitFactor::Ratio {
            numerator: DecimalValue::new("1"),
            denominator: DecimalValue::new("1"),
        },
    );
    assert!(matches!(unit.status, RecordStatus::Current));
    let datum = DatumRecord::new(
        RecordId::new("TEST", 2),
        "test datum",
        RecordId::new("TEST", 3),
        RecordId::new("TEST", 4),
    );
    assert!(datum.frame_epoch.is_none());
    assert!(datum.ensemble.is_none());
    assert!(datum.usages.is_empty());
    assert!(datum.provenance.remarks.is_none());
    assert!(datum.provenance.information_source.is_none());
}

#[test]
fn records_setters_fill_exactly_their_fields() {
    const SUCCESSORS: [RecordId; 2] = [RecordId::new("TEST", 7), RecordId::new("TEST", 8)];
    let datum = DatumRecord::new(
        RecordId::new("TEST", 2),
        "test datum",
        RecordId::new("TEST", 3),
        RecordId::new("TEST", 4),
    )
    .with_frame_epoch(DecimalValue::new("2010.0"))
    .with_provenance(
        Provenance::none()
            .with_remarks("test remark")
            .with_information_source("test source"),
    )
    .with_status(RecordStatus::Deprecated {
        successors: &SUCCESSORS,
        reason: Some("replaced"),
        date: Some("2020-01-01"),
    });
    assert_eq!(datum.frame_epoch.map(|epoch| epoch.digits), Some("2010.0"));
    assert_eq!(datum.provenance.remarks, Some("test remark"));
    assert_eq!(datum.provenance.information_source, Some("test source"));
    let RecordStatus::Deprecated {
        successors,
        reason,
        date,
    } = datum.status
    else {
        panic!("the status setter must record the deprecation");
    };
    assert_eq!(successors.len(), 2);
    assert_eq!(reason, Some("replaced"));
    assert_eq!(date, Some("2020-01-01"));
}

#[test]
fn records_operation_setters_carry_the_transformation_facts() {
    let operation = OperationRecord::new(
        RecordId::new("TEST", 50),
        "test operation",
        OperationKindRecord::Transformation,
        RecordId::new("EPSG", 1033),
        "Position Vector transformation (geocentric domain)",
        &[],
        true,
    )
    .with_crs_pair(RecordId::new("TEST", 20), RecordId::new("TEST", 21))
    .with_accuracy_m(DecimalValue::new("2.0"))
    .with_version("v1")
    .with_variant(3);
    assert_eq!(operation.source_crs.map(|id| id.code), Some(20));
    assert_eq!(operation.target_crs.map(|id| id.code), Some(21));
    assert_eq!(operation.accuracy_m.map(|a| a.digits), Some("2.0"));
    assert_eq!(operation.version, Some("v1"));
    assert_eq!(operation.variant, Some(3));
    assert!(operation.method_reversible);
    assert!(matches!(
        operation.kind,
        OperationKindRecord::Transformation
    ));
    assert!(matches!(CrsKindRecord::Projected, CrsKindRecord::Projected));
}

#[test]
fn records_build_at_compile_time() {
    // The whole shared world is `const`-built and `const`-validated (the
    // assertion in the world module); this asserts a few of its facts
    // arrived intact through the constructors.
    let tables = &crate::world::TABLES;
    assert_eq!(tables.units.len(), 6);
    assert_eq!(tables.ellipsoids.len(), 3);
    assert_eq!(tables.prime_meridians.len(), 2);
    assert_eq!(tables.datums.len(), 4);
    assert_eq!(tables.crss.len(), 7);
    assert_eq!(tables.operations.len(), 6);
    assert_eq!(tables.identity.dataset, "Test Dataset");
}
