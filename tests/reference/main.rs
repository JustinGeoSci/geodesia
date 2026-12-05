// tests/reference/main.rs

//! The shipped tests for the reference model: units, ellipsoids, datums, coordinate
//! reference systems, extents, the core catalog, and the construction errors,
//! one module per subject.
//! Each module is self-contained apart from the shared test world in
//! `tests/common`; a static check keeps this list complete.

#[path = "../common/mod.rs"]
mod common;

mod catalog;
mod construction;
mod crs;
mod datum;
mod ellipsoid;
mod extent;
