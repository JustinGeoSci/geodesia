// tests/methods/main.rs

//! The shipped tests for the coordinate operation methods, one module per
//! method family.
//! Each module is self-contained apart from the shared test world in
//! `tests/common`; a static check keeps this list complete.

#[path = "../common/mod.rs"]
mod common;

mod geocentric;
mod helmert;
mod lambert_conic;
mod mercator;
mod transverse_mercator;
