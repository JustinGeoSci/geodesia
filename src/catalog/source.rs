// src/catalog/source.rs

//! The `Catalog` trait, the lookup outcome, and the catalog identity.
//!
//! Every catalog is consumed through one object-safe trait): the
//! core catalog, the record-backed [`RecordCatalog`] a data crate
//! returns, and the ordered combined view [`Catalogs`]. A lookup returns
//! `Result<Entry<T>, LookupError>` with three distinct failures, and the
//! entry names the catalog that answered. The trait grows only by additions.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::fmt;

use crate::authority::{Authority, Code, ObjectId};
use crate::catalog::entry::{Entry, Status};
use crate::catalog::loader;
use crate::catalog::record::{CatalogTables, RecordId, RecordStatus};
use crate::catalog::validate::{RecordError, validate_tables};
use crate::crs::Crs;
use crate::datum::GeodeticDatum;
use crate::ellipsoid::Ellipsoid;
use crate::method::{PipelineConstructionError, Step};
use crate::prime_meridian::PrimeMeridian;
use crate::unit::Unit;

// ===========================================================================
// CatalogIdentity
// ===========================================================================

/// Whether a catalog carries its dataset whole or a regenerated subset,
/// so a subset can never pass for the full catalog in any explanation.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Completeness {
    /// The whole dataset.
    Complete,
    /// A regenerated subset, with its specification named.
    Subset {
        /// The subset specification's name.
        specification: &'static str,
    },
}

impl fmt::Display for Completeness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Completeness::Complete => f.write_str("complete"),
            Completeness::Subset { specification } => write!(f, "subset: {specification}"),
        }
    }
}

/// The identity of a catalog: which dataset and release it carries, which
/// crate delivers it, and whether it is complete. A catalog built from
/// externally licensed data also exposes its source's acknowledgment
/// and a pointer to its terms so that applications can surface them.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct CatalogIdentity {
    /// The dataset's name (`"EPSG Dataset"`; `"core catalog"`).
    pub dataset: &'static str,
    /// The dataset's release (`"12.013"`; the engine version for the
    /// core catalog, which versions with the crate).
    pub release: &'static str,
    /// The delivering crate's name.
    pub crate_name: &'static str,
    /// The delivering crate's version.
    pub crate_version: &'static str,
    /// Whether the catalog carries its dataset whole.
    pub completeness: Completeness,
    /// The source's required acknowledgment, where its terms require one;
    /// `None` for the core catalog.
    pub acknowledgment: Option<&'static str>,
    /// A pointer to the source's terms of use; `None` for the core
    /// catalog.
    pub terms: Option<&'static str>,
}

impl CatalogIdentity {
    /// Builds a catalog identity from its required fields; the
    /// acknowledgment and terms pointer start absent.
    #[must_use]
    pub const fn new(
        dataset: &'static str,
        release: &'static str,
        crate_name: &'static str,
        crate_version: &'static str,
        completeness: Completeness,
    ) -> Self {
        Self {
            dataset,
            release,
            crate_name,
            crate_version,
            completeness,
            acknowledgment: None,
            terms: None,
        }
    }

    /// Sets the source's acknowledgment text.
    #[must_use]
    pub const fn with_acknowledgment(mut self, acknowledgment: &'static str) -> Self {
        self.acknowledgment = Some(acknowledgment);
        self
    }

    /// Sets the pointer to the source's terms of use.
    #[must_use]
    pub const fn with_terms(mut self, terms: &'static str) -> Self {
        self.terms = Some(terms);
        self
    }
}

impl fmt::Display for CatalogIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} ({} {}, {})",
            self.dataset, self.release, self.crate_name, self.crate_version, self.completeness
        )
    }
}

// ===========================================================================
// LookupError
// ===========================================================================

/// A lookup's typed failure, with three distinct outcomes.
///
/// Non-exhaustive: variants may be added. Treat an unrecognized variant
/// as a lookup that did not succeed.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum LookupError {
    /// The identity is not in this catalog.
    NotFound {
        /// The identity looked up.
        id: ObjectId,
    },
    /// The identity is in the catalog, but its record breaks a rule. The
    /// data crate's compile-time assertions prove this unreachable for a
    /// released catalog; it remains typed, never a panic.
    InvalidRecord(RecordError),
    /// The identity is in the catalog and its record is valid, but no
    /// step can be built from it yet.
    NotBuildable {
        /// The record's status.
        status: Status,
        /// Why no step can be built.
        error: PipelineConstructionError,
    },
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LookupError::NotFound { id } => write!(f, "{id} is not in this catalog"),
            LookupError::InvalidRecord(error) => write!(f, "{error}"),
            LookupError::NotBuildable { error, .. } => {
                write!(
                    f,
                    "the identity is in the catalog but cannot be computed: {error}"
                )
            }
        }
    }
}

impl core::error::Error for LookupError {}

// ===========================================================================
// The Catalog trait
// ===========================================================================

/// An identity-keyed catalog of geodetic objects, consumed through
/// dynamic dispatch. Object-safe; grows only by additions.
pub trait Catalog {
    /// The catalog's identity.
    fn identity(&self) -> &'static CatalogIdentity;

    /// Looks up a unit.
    ///
    /// # Errors
    ///
    /// [`LookupError`], with not-found, invalid-record, and not-buildable
    /// distinct.
    fn unit(&self, id: &ObjectId) -> Result<Entry<Unit>, LookupError>;

    /// Looks up an ellipsoid.
    ///
    /// # Errors
    ///
    /// As [`Catalog::unit`].
    fn ellipsoid(&self, id: &ObjectId) -> Result<Entry<Ellipsoid>, LookupError>;

    /// Looks up a prime meridian.
    ///
    /// # Errors
    ///
    /// As [`Catalog::unit`].
    fn prime_meridian(&self, id: &ObjectId) -> Result<Entry<PrimeMeridian>, LookupError>;

    /// Looks up a geodetic datum.
    ///
    /// # Errors
    ///
    /// As [`Catalog::unit`].
    fn datum(&self, id: &ObjectId) -> Result<Entry<GeodeticDatum>, LookupError>;

    /// Looks up a coordinate reference system.
    ///
    /// # Errors
    ///
    /// As [`Catalog::unit`].
    fn crs(&self, id: &ObjectId) -> Result<Entry<Crs>, LookupError>;

    /// Looks up a coordinate transformation as a usable step.
    ///
    /// # Errors
    ///
    /// As [`Catalog::unit`]; a transformation whose method the engine
    /// does not implement, or which states no accuracy, is
    /// [`LookupError::NotBuildable`] with its reason (D9, D69).
    fn transformation(&self, id: &ObjectId) -> Result<Entry<Step>, LookupError>;

    /// The CRS identities this catalog holds, in key order; the minimal
    /// iteration operation selection needs.
    fn crs_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_>;

    /// The transformation identities this catalog holds, in key order.
    fn transformation_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_>;
}

// ===========================================================================
// RecordCatalog
// ===========================================================================

/// The record-backed catalog a data crate returns: validated tables
/// wrapped behind the trait, with lookups answered by binary search and
/// the loader.
#[derive(Clone, Copy, Debug)]
pub struct RecordCatalog {
    tables: &'static CatalogTables,
}

impl RecordCatalog {
    /// Validates the tables and wraps them. The validation is a backstop;
    /// a data crate already asserted the same rules at compile time.
    ///
    /// # Errors
    ///
    /// [`RecordError`], the first rule violation found.
    pub const fn new(tables: &'static CatalogTables) -> Result<Self, RecordError> {
        match validate_tables(tables) {
            Ok(()) => Ok(Self { tables }),
            Err(error) => Err(error),
        }
    }

    /// The wrapped tables.
    #[must_use]
    pub const fn tables(&self) -> &'static CatalogTables {
        self.tables
    }

    /// Binary search under the table key (authority bytes, then code).
    /// Only a numeric code can match a record identity.
    fn find<'t, T>(table: &'t [T], id: &ObjectId, id_of: fn(&T) -> &RecordId) -> Option<&'t T> {
        let Code::Numeric(code) = id.code() else {
            return None;
        };
        let authority = id.authority().as_str().as_bytes();
        let mut low = 0;
        let mut high = table.len();
        while low < high {
            let middle = low + (high - low) / 2;
            let candidate = id_of(&table[middle]);
            let ordering = candidate
                .authority
                .as_bytes()
                .cmp(authority)
                .then(candidate.code.cmp(code));
            match ordering {
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => return Some(&table[middle]),
            }
        }
        None
    }
}

/// The entry status of a record status with the date dropped.
pub(crate) fn entry_status(status: &RecordStatus) -> Status {
    match status {
        RecordStatus::Current => Status::Current,
        RecordStatus::Deprecated {
            successors, reason, ..
        } => Status::Deprecated {
            successors,
            reason: *reason,
        },
    }
}

impl Catalog for RecordCatalog {
    fn identity(&self) -> &'static CatalogIdentity {
        &self.tables.identity
    }

    fn unit(&self, id: &ObjectId) -> Result<Entry<Unit>, LookupError> {
        let record = Self::find(self.tables.units, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_unit_entry(self.tables, record)
    }

    fn ellipsoid(&self, id: &ObjectId) -> Result<Entry<Ellipsoid>, LookupError> {
        let record = Self::find(self.tables.ellipsoids, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_ellipsoid_entry(self.tables, record)
    }

    fn prime_meridian(&self, id: &ObjectId) -> Result<Entry<PrimeMeridian>, LookupError> {
        let record = Self::find(self.tables.prime_meridians, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_prime_meridian_entry(self.tables, record)
    }

    fn datum(&self, id: &ObjectId) -> Result<Entry<GeodeticDatum>, LookupError> {
        let record = Self::find(self.tables.datums, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_datum_entry(self.tables, record)
    }

    fn crs(&self, id: &ObjectId) -> Result<Entry<Crs>, LookupError> {
        let record = Self::find(self.tables.crss, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_crs_entry(self.tables, record)
    }

    fn transformation(&self, id: &ObjectId) -> Result<Entry<Step>, LookupError> {
        let record = Self::find(self.tables.operations, id, |r| &r.id)
            .ok_or_else(|| LookupError::NotFound { id: id.clone() })?;
        loader::load_operation_entry(self.tables, record)
    }

    fn crs_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        // The filter arm is unreachable through a validated catalog; the
        // lookup for any identity it could skip answers with its typed
        // error.
        Box::new(
            self.tables
                .crss
                .iter()
                .filter_map(|r| record_object_id(&r.id)),
        )
    }

    fn transformation_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        Box::new(
            self.tables
                .operations
                .iter()
                .filter(|r| {
                    matches!(
                        r.kind,
                        crate::catalog::record::OperationKindRecord::Transformation
                    )
                })
                .filter_map(|r| record_object_id(&r.id)),
        )
    }
}

/// The engine identity of a record identity, or `None` for an authority
/// name the identity constructors refuse. The validators prove every
/// authority name in validated tables convertible (a well-known authority
/// in its exact spelling, or a custom name satisfying the token rules),
/// so `None` is unreachable through a validated catalog and is answered
/// with a typed error, never a substitute identity.
pub(crate) fn record_object_id(id: &RecordId) -> Option<ObjectId> {
    let authority = match id.authority {
        "EPSG" => Authority::EPSG,
        "OGC" => Authority::OGC,
        name => Authority::custom(name).ok()?,
    };
    Some(ObjectId::new(authority, Code::Numeric(id.code)))
}

// ===========================================================================
// Catalogs, the ordered combined view
// ===========================================================================

/// The identity a combined view reports when it has no members.
static EMPTY_VIEW_IDENTITY: CatalogIdentity = CatalogIdentity {
    dataset: "combined view",
    release: "none",
    crate_name: "geodesia",
    crate_version: env!("CARGO_PKG_VERSION"),
    completeness: Completeness::Subset {
        specification: "no member catalogs",
    },
    acknowledgment: None,
    terms: None,
};

/// An ordered combined view over several catalogs: the first catalog
/// holding an identity answers, and the entry names it. The view is
/// safe because every catalog agrees wherever identities overlap.
pub struct Catalogs<'a> {
    members: Vec<&'a dyn Catalog>,
}

impl<'a> Catalogs<'a> {
    /// Builds the view over its members, in answer order.
    #[must_use]
    pub fn new(members: Vec<&'a dyn Catalog>) -> Self {
        Self { members }
    }

    /// The first member's answer that is not [`LookupError::NotFound`];
    /// not-found only when every member answers not-found.
    fn first_answer<T>(
        &self,
        id: &ObjectId,
        lookup: impl Fn(&'a dyn Catalog) -> Result<Entry<T>, LookupError>,
    ) -> Result<Entry<T>, LookupError> {
        for member in &self.members {
            match lookup(*member) {
                Err(LookupError::NotFound { .. }) => {}
                answer => return answer,
            }
        }
        Err(LookupError::NotFound { id: id.clone() })
    }
}

impl Catalog for Catalogs<'_> {
    /// A combined view has no dataset of its own; lookups name the
    /// answering catalog through their entries, and this reports the
    /// first member's identity (or a fixed empty-view identity).
    fn identity(&self) -> &'static CatalogIdentity {
        match self.members.first() {
            Some(member) => member.identity(),
            None => &EMPTY_VIEW_IDENTITY,
        }
    }

    fn unit(&self, id: &ObjectId) -> Result<Entry<Unit>, LookupError> {
        self.first_answer(id, |member| member.unit(id))
    }

    fn ellipsoid(&self, id: &ObjectId) -> Result<Entry<Ellipsoid>, LookupError> {
        self.first_answer(id, |member| member.ellipsoid(id))
    }

    fn prime_meridian(&self, id: &ObjectId) -> Result<Entry<PrimeMeridian>, LookupError> {
        self.first_answer(id, |member| member.prime_meridian(id))
    }

    fn datum(&self, id: &ObjectId) -> Result<Entry<GeodeticDatum>, LookupError> {
        self.first_answer(id, |member| member.datum(id))
    }

    fn crs(&self, id: &ObjectId) -> Result<Entry<Crs>, LookupError> {
        self.first_answer(id, |member| member.crs(id))
    }

    fn transformation(&self, id: &ObjectId) -> Result<Entry<Step>, LookupError> {
        self.first_answer(id, |member| member.transformation(id))
    }

    fn crs_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        Box::new(self.members.iter().flat_map(|member| member.crs_ids()))
    }

    fn transformation_ids(&self) -> Box<dyn Iterator<Item = ObjectId> + '_> {
        Box::new(
            self.members
                .iter()
                .flat_map(|member| member.transformation_ids()),
        )
    }
}
