// tests/catalog/identity.rs

//! The catalog identity: which dataset and release answered, whether it
//! is complete, and the source's acknowledgment and terms pointer.

use geodesia::catalog::{Catalog, CatalogIdentity, Completeness};

use crate::world::record_catalog;

#[test]
fn identity_names_the_dataset_release_and_crate() {
    let catalog = record_catalog();
    let identity = catalog.identity();
    assert_eq!(identity.dataset, "Test Dataset");
    assert_eq!(identity.release, "1.0");
    assert_eq!(identity.crate_name, "geodesia-tests");
    assert_eq!(identity.crate_version, "0.0.0");
    assert!(matches!(identity.completeness, Completeness::Complete));
    assert_eq!(
        identity.to_string(),
        "Test Dataset 1.0 (geodesia-tests 0.0.0, complete)"
    );
}

#[test]
fn identity_exposes_the_acknowledgment_and_terms() {
    // Applications can surface the source's acknowledgment and terms.
    let catalog = record_catalog();
    let identity = catalog.identity();
    assert_eq!(identity.acknowledgment, Some("test acknowledgment text"));
    assert_eq!(identity.terms, Some("https://example.invalid/terms"));
}

#[test]
fn identity_of_the_core_catalog_versions_with_the_crate() {
    let core = geodesia::catalog::core::core_catalog();
    let identity = core.identity();
    assert_eq!(identity.dataset, "core catalog");
    assert_eq!(identity.release, env!("CARGO_PKG_VERSION"));
    assert_eq!(identity.crate_name, "geodesia");
    assert_eq!(identity.crate_version, env!("CARGO_PKG_VERSION"));
    assert!(matches!(identity.completeness, Completeness::Complete));
    assert!(identity.acknowledgment.is_none());
    assert!(identity.terms.is_none());
}

#[test]
fn identity_subset_says_so_in_its_rendering() {
    // A regenerated subset can never pass for the full catalog in any
    // explanation.
    let subset = CatalogIdentity::new(
        "Test Dataset",
        "1.0",
        "geodesia-tests",
        "0.0.0",
        Completeness::Subset {
            specification: "north-america",
        },
    );
    assert_eq!(
        subset.to_string(),
        "Test Dataset 1.0 (geodesia-tests 0.0.0, subset: north-america)"
    );
}
