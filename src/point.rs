// src/point.rs

//! Coordinate tuples.
//!
//! Points are bulk caller data, carried as bare `f64` tuples. Construction
//! is unvalidated on purpose, and the engine refuses NaN and infinity at
//! its own door instead, as a per-point failed outcome at transform entry.
//! Validating millions of points twice, once at construction and once at
//! the door, would buy nothing, and refusing them at the door is the check
//! that cannot be skipped.
//!
//! The coordinate kinds are sealed to exactly [`Coord2`] and
//! [`Coord3`].

/// A 2D coordinate tuple, in the axis order and units of the CRS it is
/// expressed in. The meaning of `x` and `y` is the CRS's first and second
/// axis; nothing about this type assumes an order or a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord2 {
    /// Value along the CRS's first axis.
    pub x: f64,
    /// Value along the CRS's second axis.
    pub y: f64,
}

impl Coord2 {
    /// Builds a 2D coordinate tuple. Unvalidated (module documentation).
    #[must_use]
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// A 3D coordinate tuple, in the axis order and units of the CRS it is
/// expressed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord3 {
    /// Value along the CRS's first axis.
    pub x: f64,
    /// Value along the CRS's second axis.
    pub y: f64,
    /// Value along the CRS's third axis.
    pub z: f64,
}

impl Coord3 {
    /// Builds a 3D coordinate tuple. Unvalidated (module documentation).
    #[must_use]
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

pub(crate) mod sealed {
    /// The sealing trait, implemented only inside this crate, so the set
    /// of coordinate kinds is closed here and grows only with the crate.
    /// It also carries the crate-internal array view the executor uses.
    pub trait Sealed: Copy {
        /// The number of meaningful components.
        const DIMENSION: usize;
        /// The components, padded with `0.0` beyond [`Self::DIMENSION`];
        /// the padding is never read.
        fn to_array(self) -> [f64; 3];
        /// Rebuilds the tuple from the first [`Self::DIMENSION`]
        /// components.
        fn from_array(components: [f64; 3]) -> Self;
    }
}

/// The sealed family of coordinate tuple kinds: [`Coord2`] and [`Coord3`].
///
/// Sealed so that the engine's per-kind guarantees (arity checking, the
/// executor's finiteness invariant) hold for every kind that can exist.
/// Only the crate itself can add a kind.
pub trait CoordKind: sealed::Sealed + core::fmt::Debug {}

impl sealed::Sealed for Coord2 {
    const DIMENSION: usize = 2;
    fn to_array(self) -> [f64; 3] {
        [self.x, self.y, 0.0]
    }
    fn from_array(components: [f64; 3]) -> Self {
        Self {
            x: components[0],
            y: components[1],
        }
    }
}

impl CoordKind for Coord2 {}

impl sealed::Sealed for Coord3 {
    const DIMENSION: usize = 3;
    fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
    fn from_array(components: [f64; 3]) -> Self {
        Self {
            x: components[0],
            y: components[1],
            z: components[2],
        }
    }
}

impl CoordKind for Coord3 {}
