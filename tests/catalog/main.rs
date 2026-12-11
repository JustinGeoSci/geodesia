// tests/catalog/main.rs

//! The shipped tests for the catalog schema and loader: records and their
//! validators, the loader, lookup entries, the `Catalog` trait, combined
//! views, status in pipelines, reversibility, the catalog identity, and
//! the sexagesimal decoder, one module per subject.
//! Each module is self-contained apart from the shared test world in
//! `tests/common` and the shared record world in `world`; a static check
//! keeps this list complete.

#[path = "../common/mod.rs"]
mod common;

mod combined;
mod entry;
mod identity;
mod loader;
mod records;
mod reversibility;
mod sexagesimal;
mod status_pipelines;
mod trait_conformance;
mod validators;
mod world;
