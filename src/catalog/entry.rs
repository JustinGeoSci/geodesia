// src/catalog/entry.rs

//! The lookup entry and the status vocabulary.
//!
//! A lookup returns an [`Entry`], the object together with its registry
//! status, its name, and the identity of the catalog that answered. The
//! entry is `#[must_use]` and never dereferences to the object, so the
//! status cannot be skipped by accident; the same status also travels
//! inside every [`crate::crs::Crs`] and [`crate::method::Step`] the
//! loader builds, so unwrapping the entry cannot lose a deprecation
//! before a pipeline is built.

use crate::catalog::record::{AxisRecord, RecordId};
use crate::catalog::source::CatalogIdentity;
use crate::crs::Crs;

// ===========================================================================
// Status
// ===========================================================================

/// The registry status of an object as a lookup reports it.
///
/// Non-exhaustive: more vocabulary may be added (supersession, say).
/// Treat an unrecognized variant as a status you cannot interpret, never
/// as current.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Status {
    /// The record is current.
    Current,
    /// The record is deprecated. It still yields exactly the definition
    /// it names, never a successor's (D77).
    Deprecated {
        /// The replacement records the registry names; possibly none.
        successors: &'static [RecordId],
        /// The registry's stated reason, where it gives one.
        reason: Option<&'static str>,
    },
}

impl Status {
    /// Whether this status is a deprecation.
    #[must_use]
    pub const fn is_deprecated(&self) -> bool {
        matches!(self, Status::Deprecated { .. })
    }
}

// ===========================================================================
// Entry
// ===========================================================================

/// A looked-up object with its status and descriptive fields. It never
/// dereferences to the object, so the status cannot be skipped by
/// accident.
#[must_use]
#[derive(Clone, Debug)]
pub struct Entry<T> {
    value: T,
    status: Status,
    name: &'static str,
    catalog: &'static CatalogIdentity,
    /// The axis records of a CRS entry, for [`Entry::<Crs>::axis_names`];
    /// empty for every other object kind, and for the core catalog,
    /// whose axis facts live in its documentation.
    axes: &'static [AxisRecord],
}

impl<T> Entry<T> {
    pub(crate) fn new(
        value: T,
        status: Status,
        name: &'static str,
        catalog: &'static CatalogIdentity,
        axes: &'static [AxisRecord],
    ) -> Self {
        Self {
            value,
            status,
            name,
            catalog,
            axes,
        }
    }

    /// The looked-up object.
    #[must_use]
    pub fn value(&self) -> &T {
        &self.value
    }

    /// The looked-up object, by value.
    #[must_use]
    pub fn into_value(self) -> T {
        self.value
    }

    /// The object's registry status.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status
    }

    /// The object's name, verbatim from its catalog.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The identity of the catalog that answered.
    #[must_use]
    pub fn catalog(&self) -> &'static CatalogIdentity {
        self.catalog
    }
}

impl Entry<Crs> {
    /// Axis names and abbreviations in axis order. Empty for a
    /// core-catalog CRS, whose axis facts live in its documentation.
    #[must_use]
    pub fn axis_names(&self) -> &'static [AxisRecord] {
        self.axes
    }
}
