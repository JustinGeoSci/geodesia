# Changelog

All notable changes to this crate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-10

Catalogs and Lambert Conic Conformal. Every result 0.1.0 computes is
unchanged, bit for bit.

### Changed (breaking)

- `AccuracySource` gains the `Catalog` variant, which attributes a stated
  accuracy to the catalog that supplied it, and is now `#[non_exhaustive]`.
  Migration: add a wildcard arm to any exhaustive `match`.
- `CrsBuilder::extent` is no longer a `const fn`. Migration: call it at run
  time.
- The core catalog no longer holds EPSG:7059 (the Popular Visualisation
  Sphere), and `catalog::core::popular_visualisation_sphere()` is removed.
  Migration: look EPSG:7059 up in `geodesia-epsg`, where it is reported as
  deprecated.

### Added

- The catalog schema: plain-data record types, `const fn` validators that
  share the constructors' rules, and a loader that builds validated objects
  from records and returns a typed error rather than panicking.
- The `Catalog` trait, implemented by the core catalog and by
  `RecordCatalog`, with `Entry`, `Status`, `LookupError`, `CatalogIdentity`,
  and the combined view `Catalogs`, which names the catalog that answered.
- Status in every `Crs` and `Step` a catalog builds: a deprecated component
  is named in the explanation with its successor, and
  `PipelineBuilder::strict` refuses it.
- The reversibility refusal: an operation whose method the authority marks
  not reversible is never inverted.
- `decode_sexagesimal` for packed sexagesimal values, decoded from their
  decimal digits.
- Time units, multi-box extents (`Extent::Boxes`), and
  `ParameterValue::Reference`.
- Lambert Conic Conformal (2SP), EPSG:9802, and (1SP), EPSG:9801, with the
  `EqualStandardParallels` refusal for a two-parallel definition whose
  parallels are equal.

## [0.1.0] - 2026-12-05

The initial release: coordinate reference systems, coordinate operations, and
pipelines, with characterized accuracy, typed refusals, and identical results
on every platform. `no_std` with `alloc`, and no unsafe code.

Operations: geographic/geocentric conversions (EPSG:9602), geocentric
translations (EPSG:1031), the Position Vector and Coordinate Frame
transformations (EPSG:1033, EPSG:1032), Mercator variant A (EPSG:9804), the
Popular Visualisation Pseudo Mercator (EPSG:1024), the Transverse Mercator by
the JHS formulas (EPSG:9807), axis order and height-depth reversals, and unit
conversion.

A pipeline is validated when it is built. For every point it returns a
transformed, degraded, or failed outcome with a typed reason, and it explains
its steps, composed accuracy, and area of use. Each operation's accuracy and
its agreement with authoritative test data are stated in the repository's
`TOLERANCE-REPORT.md`. Where results differ from the reference implementation, 
each difference is listed in the repository's `DIVERGENCES.md`, with which answer 
is correct and why.

[0.2.0]: https://github.com/JustinGeoSci/geodesia/releases/tag/v0.2.0
[0.1.0]: https://github.com/JustinGeoSci/geodesia/releases/tag/v0.1.0