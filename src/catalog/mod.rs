// src/catalog/mod.rs

//! The catalog schema.
//!
//! [`CatalogData`] is a concrete data structure, not a caller-implementable
//! trait, holding geodetic objects keyed by their authority-qualified
//! identities. The engine consumes every catalog, including the core
//! catalog in [`core`], through this one lookup handle, so how a catalog's
//! tables are produced stays encapsulated behind it.
//!
//! Construction of a `CatalogData` is crate-internal. The core catalog's
//! tables are `'static` slices of `'static` entries, sorted under the
//! crate-private identity key and checked at compile time, so lookups are
//! binary searches over data the program carries ready-built, with no
//! setup on first use.

// ===========================================================================
// The compile-time confinement macro
// ===========================================================================

/// # Every `_static` constructor call sits inside `catalog_entry!`
///
/// `catalog_entry!(expr)` expands to an inline `const` block, which forces
/// the expression to evaluate at compile time wherever it appears. The
/// `_static` twins and [`CatalogData::from_static`] report a rule
/// violation by panicking, so inside this macro a panic is a compile
/// error and can never run in a program; outside it, the same call could
/// panic at runtime, which is why confinement to this macro is checked.
/// Crate-private on purpose and never exported.
macro_rules! catalog_entry {
    ($entry:expr) => {
        const { $entry }
    };
}

// No `use` is needed for the macro, because `macro_rules!` names reach
// child modules (`core`, the tests) by textual scope.

pub mod core;
pub mod entry;
pub(crate) mod loader;
pub mod record;
pub mod source;
pub mod validate;

pub use entry::{Entry, Status};
pub use source::{Catalog, CatalogIdentity, Catalogs, Completeness, LookupError, RecordCatalog};
pub use validate::{RecordError, RecordKind};

use alloc::boxed::Box;

use crate::authority::{ObjectId, compare_identities};
use crate::crs::Crs;
use crate::datum::GeodeticDatum;
use crate::ellipsoid::Ellipsoid;
use crate::method::Step;
use crate::prime_meridian::PrimeMeridian;
use crate::unit::Unit;

/// An identity-keyed collection of geodetic objects (units, ellipsoids,
/// prime meridians, datums, and CRSs).
///
/// The core catalog's one `static` owns the tables by value, and the
/// named constants return references into those tables, so a named
/// constant and its lookup are the same object by construction.
#[derive(Debug)]
pub struct CatalogData {
    pub(crate) units: &'static [Unit],
    pub(crate) ellipsoids: &'static [Ellipsoid],
    pub(crate) prime_meridians: &'static [PrimeMeridian],
    pub(crate) datums: &'static [GeodeticDatum],
    pub(crate) crss: &'static [Crs],
}

impl CatalogData {
    /// Builds catalog data from sorted `'static` tables. Crate-internal,
    /// and called only through `catalog_entry!`. Each table must be
    /// strictly increasing under the crate-private identity key, which
    /// rejects both an out-of-order table and a duplicate identity (two
    /// objects under one identity could answer the same lookup
    /// differently). A violation panics, so inside the macro it is a
    /// compile error.
    pub(crate) const fn from_static(
        units: &'static [Unit],
        ellipsoids: &'static [Ellipsoid],
        prime_meridians: &'static [PrimeMeridian],
        datums: &'static [GeodeticDatum],
        crss: &'static [Crs],
    ) -> Self {
        let mut index = 1;
        while index < units.len() {
            assert!(
                is_less(units[index - 1].id(), units[index].id()),
                "core catalog table out of order or duplicate: units"
            );
            index += 1;
        }
        let mut index = 1;
        while index < ellipsoids.len() {
            assert!(
                is_less(ellipsoids[index - 1].id(), ellipsoids[index].id()),
                "core catalog table out of order or duplicate: ellipsoids"
            );
            index += 1;
        }
        let mut index = 1;
        while index < prime_meridians.len() {
            assert!(
                is_less(prime_meridians[index - 1].id(), prime_meridians[index].id()),
                "core catalog table out of order or duplicate: prime meridians"
            );
            index += 1;
        }
        let mut index = 1;
        while index < datums.len() {
            assert!(
                is_less(datums[index - 1].id(), datums[index].id()),
                "core catalog table out of order or duplicate: datums"
            );
            index += 1;
        }
        let mut index = 1;
        while index < crss.len() {
            assert!(
                is_less(crss[index - 1].id(), crss[index].id()),
                "core catalog table out of order or duplicate: CRSs"
            );
            index += 1;
        }
        Self {
            units,
            ellipsoids,
            prime_meridians,
            datums,
            crss,
        }
    }

    /// Looks up a unit by identity.
    #[must_use]
    pub fn unit(&self, id: &ObjectId) -> Option<&Unit> {
        find(self.units, id, Unit::id)
    }

    /// Looks up an ellipsoid by identity.
    #[must_use]
    pub fn ellipsoid(&self, id: &ObjectId) -> Option<&Ellipsoid> {
        find(self.ellipsoids, id, Ellipsoid::id)
    }

    /// Looks up a prime meridian by identity.
    #[must_use]
    pub fn prime_meridian(&self, id: &ObjectId) -> Option<&PrimeMeridian> {
        find(self.prime_meridians, id, PrimeMeridian::id)
    }

    /// Looks up a datum by identity.
    #[must_use]
    pub fn datum(&self, id: &ObjectId) -> Option<&GeodeticDatum> {
        find(self.datums, id, GeodeticDatum::id)
    }

    /// Looks up a CRS by identity.
    #[must_use]
    pub fn crs(&self, id: &ObjectId) -> Option<&Crs> {
        find(self.crss, id, Crs::id)
    }
}

// ===========================================================================
// The core catalog through the trait
// ===========================================================================

impl Catalog for CatalogData {
    fn identity(&self) -> &'static CatalogIdentity {
        &core::CORE_IDENTITY
    }

    fn unit(&self, id: &ObjectId) -> Result<Entry<Unit>, LookupError> {
        core_entry(self.units, id, Unit::id, &core::UNIT_NAMES)
    }

    fn ellipsoid(&self, id: &ObjectId) -> Result<Entry<Ellipsoid>, LookupError> {
        core_entry(self.ellipsoids, id, Ellipsoid::id, &core::ELLIPSOID_NAMES)
    }

    fn prime_meridian(&self, id: &ObjectId) -> Result<Entry<PrimeMeridian>, LookupError> {
        core_entry(
            self.prime_meridians,
            id,
            PrimeMeridian::id,
            &core::PRIME_MERIDIAN_NAMES,
        )
    }

    fn datum(&self, id: &ObjectId) -> Result<Entry<GeodeticDatum>, LookupError> {
        core_entry(self.datums, id, GeodeticDatum::id, &core::DATUM_NAMES)
    }

    fn crs(&self, id: &ObjectId) -> Result<Entry<Crs>, LookupError> {
        core_entry(self.crss, id, Crs::id, &core::CRS_NAMES)
    }

    fn transformation(&self, id: &ObjectId) -> Result<Entry<Step>, LookupError> {
        // The core catalog's one transformation entry.
        if *id == ObjectId::epsg(1238) {
            return Ok(Entry::new(
                core::wgs72_to_wgs84(),
                Status::Current,
                core::WGS72_TO_WGS84_NAME,
                &core::CORE_IDENTITY,
                &[],
            ));
        }
        Err(LookupError::NotFound { id: id.clone() })
    }

    fn crs_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        Box::new(self.crss.iter().map(|crs| crs.id().clone()))
    }

    fn transformation_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        // `::core` in full: the sibling module `catalog::core` shadows
        // the bare `core::` path inside this module.
        Box::new(::core::iter::once(ObjectId::epsg(1238)))
    }
}

/// A core-catalog entry: the object cloned out of its table, current by
/// construction (the core's entries version with the crate), named from
/// the name table that sits beside the entries.
fn core_entry<T: Clone>(
    table: &[T],
    id: &ObjectId,
    id_of: fn(&T) -> &ObjectId,
    names: &[&'static str],
) -> Result<Entry<T>, LookupError> {
    let index = table
        .iter()
        .position(|value| id_of(value) == id)
        .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
    Ok(Entry::new(
        table[index].clone(),
        Status::Current,
        names[index],
        &core::CORE_IDENTITY,
        &[],
    ))
}

/// Binary search under the crate-private identity key; the tables are
/// sorted by construction (checked in `from_static` at compile time and
/// re-asserted by tests at runtime).
fn find<'t, T>(table: &'t [T], id: &ObjectId, id_of: fn(&T) -> &ObjectId) -> Option<&'t T> {
    // `::core` in full: the sibling module `catalog::core` shadows the
    // bare `core::` path inside this module.
    let mut low = 0;
    let mut high = table.len();
    while low < high {
        let middle = low + (high - low) / 2;
        match compare_identities(id_of(&table[middle]), id) {
            ::core::cmp::Ordering::Less => low = middle + 1,
            ::core::cmp::Ordering::Greater => high = middle,
            ::core::cmp::Ordering::Equal => return Some(&table[middle]),
        }
    }
    None
}

/// Strictly-less under the identity key, usable in `const` evaluation.
const fn is_less(a: &ObjectId, b: &ObjectId) -> bool {
    matches!(compare_identities(a, b), ::core::cmp::Ordering::Less)
}

// ===========================================================================
// Tests of the identity key and the sorted tables
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::core::core_catalog;
    use super::{CatalogData, compare_identities, find};
    use crate::authority::{Authority, Code, ObjectId};
    use crate::unit::Unit;

    fn ids() -> [ObjectId; 6] {
        [
            ObjectId::epsg(1024),
            ObjectId::epsg(9001),
            ObjectId::new(
                Authority::OGC,
                Code::text("CRS84").unwrap_or_else(|_| panic!("valid")),
            ),
            ObjectId::new(Authority::OGC, Code::Numeric(84)),
            ObjectId::new(
                Authority::custom("local").unwrap_or_else(|_| panic!("valid")),
                Code::Numeric(1),
            ),
            ObjectId::new(
                Authority::custom("local").unwrap_or_else(|_| panic!("valid")),
                Code::text("zone-a").unwrap_or_else(|_| panic!("valid")),
            ),
        ]
    }

    /// The key agrees with `Eq`, comparing `Equal` exactly when the
    /// identities are equal, so a binary search under the key finds
    /// exactly what a map under `Eq` would.
    #[test]
    fn catalog_key_agrees_with_identity_equality() {
        let ids = ids();
        for a in &ids {
            for b in &ids {
                assert_eq!(
                    compare_identities(a, b).is_eq(),
                    a == b,
                    "{a} vs {b}: key and Eq must agree"
                );
            }
        }
    }

    /// The key is a total order, antisymmetric and transitive over the
    /// sample set, with EPSG before OGC before custom and numeric
    /// before text.
    #[test]
    fn catalog_key_is_a_total_order() {
        let ids = ids();
        for a in &ids {
            for b in &ids {
                assert_eq!(
                    compare_identities(a, b),
                    compare_identities(b, a).reverse(),
                    "{a} vs {b}: antisymmetry"
                );
                for c in &ids {
                    if compare_identities(a, b).is_le() && compare_identities(b, c).is_le() {
                        assert!(
                            compare_identities(a, c).is_le(),
                            "{a} <= {b} <= {c}: transitivity"
                        );
                    }
                }
            }
        }
        assert!(
            compare_identities(&ObjectId::epsg(9999), &ids[2]).is_lt(),
            "EPSG orders before OGC"
        );
        assert!(
            compare_identities(&ids[3], &ids[4]).is_lt(),
            "OGC orders before custom"
        );
        assert!(
            compare_identities(&ids[3], &ids[2]).is_lt(),
            "a numeric code orders before a text code"
        );
    }

    /// Every core table is strictly increasing under the key at runtime
    /// too, re-asserting what `from_static` proved at compile time.
    #[test]
    fn catalog_core_tables_are_strictly_sorted() {
        fn sorted<T>(table: &[T], id_of: fn(&T) -> &ObjectId, what: &str) {
            for pair in table.windows(2) {
                assert!(
                    compare_identities(id_of(&pair[0]), id_of(&pair[1])).is_lt(),
                    "{what}: out of order"
                );
            }
        }
        let catalog = core_catalog();
        sorted(catalog.units, Unit::id, "units");
        sorted(
            catalog.ellipsoids,
            crate::ellipsoid::Ellipsoid::id,
            "ellipsoids",
        );
        sorted(
            catalog.prime_meridians,
            crate::prime_meridian::PrimeMeridian::id,
            "prime meridians",
        );
        sorted(catalog.datums, crate::datum::GeodeticDatum::id, "datums");
        sorted(catalog.crss, crate::crs::Crs::id, "CRSs");
    }

    /// The binary search finds every entry and refuses an absent one.
    #[test]
    fn catalog_lookup_finds_exactly_the_table() {
        let catalog = core_catalog();
        for unit in catalog.units {
            let found =
                find(catalog.units, unit.id(), Unit::id).unwrap_or_else(|| panic!("present"));
            assert!(core::ptr::eq(found, unit), "same object");
        }
        assert!(find(catalog.units, &ObjectId::epsg(4_294_967_295u32), Unit::id).is_none());
        let custom = ObjectId::new(
            Authority::custom("nowhere").unwrap_or_else(|_| panic!("valid")),
            Code::Numeric(1),
        );
        assert!(find(catalog.units, &custom, Unit::id).is_none());
    }

    /// `from_static` outside a `const` evaluation panics on a table that
    /// is not strictly increasing, so the compile-time check and the
    /// runtime behavior state the same rule.
    #[test]
    #[should_panic(expected = "core catalog table out of order or duplicate: units")]
    fn catalog_unsorted_table_is_refused() {
        static OUT_OF_ORDER: [Unit; 2] = [
            catalog_entry!(Unit::linear_static(ObjectId::epsg(9002), 0.3048)),
            catalog_entry!(Unit::linear_static(ObjectId::epsg(9001), 1.0)),
        ];
        let _ = CatalogData::from_static(&OUT_OF_ORDER, &[], &[], &[], &[]);
    }

    /// A duplicated identity is the same refusal, since strict increase
    /// admits no equal neighbors.
    #[test]
    #[should_panic(expected = "core catalog table out of order or duplicate: units")]
    fn catalog_duplicate_identity_is_refused() {
        static DUPLICATED: [Unit; 2] = [
            catalog_entry!(Unit::linear_static(ObjectId::epsg(9001), 1.0)),
            catalog_entry!(Unit::linear_static(ObjectId::epsg(9001), 1.0)),
        ];
        let _ = CatalogData::from_static(&DUPLICATED, &[], &[], &[], &[]);
    }
}
