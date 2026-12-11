// tests/catalog/trait_conformance.rs

//! Trait conformance: one suite over every implementation (the core
//! catalog, a record-backed catalog, and a combined view), through
//! dynamic dispatch, the way selection will consume them.

use geodesia::ObjectId;
use geodesia::catalog::{Catalog, Catalogs, LookupError};

use crate::world::record_catalog;

/// The conformance suite every catalog must pass.
fn conforms(catalog: &dyn Catalog, what: &str) {
    // The identity names its dataset, release, and crate.
    let identity = catalog.identity();
    assert!(!identity.dataset.is_empty(), "{what}: dataset");
    assert!(!identity.release.is_empty(), "{what}: release");
    assert!(!identity.crate_name.is_empty(), "{what}: crate name");
    assert!(!identity.crate_version.is_empty(), "{what}: crate version");
    // An absent identity is not found, for every object kind, and the
    // error names the identity.
    let absent = ObjectId::epsg(999_999_999);
    for (lookup, kind) in [
        (catalog.unit(&absent).err().map(not_found_id), "unit"),
        (
            catalog.ellipsoid(&absent).err().map(not_found_id),
            "ellipsoid",
        ),
        (
            catalog.prime_meridian(&absent).err().map(not_found_id),
            "prime meridian",
        ),
        (catalog.datum(&absent).err().map(not_found_id), "datum"),
        (catalog.crs(&absent).err().map(not_found_id), "CRS"),
        (
            catalog.transformation(&absent).err().map(not_found_id),
            "transformation",
        ),
    ] {
        assert_eq!(lookup, Some(absent.clone()), "{what}: absent {kind}");
    }
    // Every listed CRS identity answers, and its entry names a catalog.
    let mut crs_count = 0;
    for id in catalog.crs_ids() {
        let entry = match catalog.crs(&id) {
            Ok(entry) => entry,
            Err(error) => panic!("{what}: a listed CRS must answer: {id}: {error}"),
        };
        assert!(!entry.name().is_empty(), "{what}: {id} has a name");
        assert!(
            !entry.catalog().dataset.is_empty(),
            "{what}: {id} names a catalog"
        );
        crs_count += 1;
    }
    assert!(crs_count > 0, "{what}: lists at least one CRS");
    // Every listed transformation identity answers with an entry or a
    // typed not-buildable reason; never not-found, never invalid.
    let mut transformation_count = 0;
    for id in catalog.transformation_ids() {
        match catalog.transformation(&id) {
            Ok(_) | Err(LookupError::NotBuildable { .. }) => {}
            Err(error) => panic!("{what}: a listed transformation must answer: {id}: {error}"),
        }
        transformation_count += 1;
    }
    assert!(
        transformation_count > 0,
        "{what}: lists at least one transformation"
    );
}

fn not_found_id(error: LookupError) -> ObjectId {
    match error {
        LookupError::NotFound { id } => id,
        other => panic!("an absent identity must be not found, got: {other}"),
    }
}

#[test]
fn trait_core_catalog_conforms() {
    conforms(geodesia::catalog::core::core_catalog(), "core");
}

#[test]
fn trait_record_catalog_conforms() {
    let catalog = record_catalog();
    conforms(&catalog, "record-backed");
}

#[test]
fn trait_combined_view_conforms() {
    let records = record_catalog();
    let members: Vec<&dyn Catalog> = vec![geodesia::catalog::core::core_catalog(), &records];
    let combined = Catalogs::new(members);
    conforms(&combined, "combined");
}

#[test]
fn trait_core_entries_carry_their_documented_names() {
    let core: &dyn Catalog = geodesia::catalog::core::core_catalog();
    let cases: [(ObjectId, &str); 4] = [
        (ObjectId::epsg(9001), "metre"),
        (ObjectId::epsg(9102), "degree"),
        (ObjectId::epsg(9003), "US survey foot"),
        (ObjectId::epsg(9201), "unity"),
    ];
    for (id, name) in cases {
        let entry = match core.unit(&id) {
            Ok(entry) => entry,
            Err(error) => panic!("a core unit must answer: {id}: {error}"),
        };
        assert_eq!(entry.name(), name, "{id}");
        assert_eq!(entry.catalog().dataset, "core catalog");
    }
    let datum = match core.datum(&ObjectId::epsg(6326)) {
        Ok(entry) => entry,
        Err(error) => panic!("the ensemble must answer: {error}"),
    };
    assert_eq!(datum.name(), "World Geodetic System 1984 ensemble");
    let crs = match core.crs(&ObjectId::epsg(3857)) {
        Ok(entry) => entry,
        Err(error) => panic!("the core CRS must answer: {error}"),
    };
    assert_eq!(crs.name(), "WGS 84 / Pseudo-Mercator");
}

#[test]
fn trait_core_transformation_is_the_catalog_entry() {
    let core: &dyn Catalog = geodesia::catalog::core::core_catalog();
    let entry = match core.transformation(&ObjectId::epsg(1238)) {
        Ok(entry) => entry,
        Err(error) => panic!("EPSG:1238 must answer: {error}"),
    };
    assert_eq!(entry.name(), "WGS 72 to WGS 84");
    let step = entry.value();
    let direct = geodesia::catalog::core::wgs72_to_wgs84();
    assert_eq!(step.method_id(), direct.method_id());
    assert_eq!(step.frame_pair(), direct.frame_pair());
    assert_eq!(step.parameter_source(), direct.parameter_source());
}
