// tests/pipelines/main.rs

//! The shipped tests for pipelines: building, transforming, inverting, the
//! per-point outcomes, the checking options, the explanation, and the
//! fitness notes, one module per subject.
//! Each module is self-contained apart from the shared test world in
//! `tests/common`; a static check keeps this list complete.

#[path = "../common/mod.rs"]
mod common;

mod build;
mod explanation;
mod fitness;
mod inverse;
mod options;
mod outcome;
mod transform;
