# geodesia

Coordinate reference systems and coordinate operations engine.

Geodesia builds coordinate reference systems (CRSs), composes coordinate operations into pipelines, and transforms coordinates through them. Every step states its accuracy, every point that cannot be transformed carries a typed reason, and the same input gives the same bits on every platform.

## The guarantee

A result is either characterized or refused.

- **Every step states its accuracy.** A conversion is definitionally exact; a transformation carries a stated accuracy with its source. Fitness notes say in words where a method is unfit for a purpose. A pipeline composes its steps by conservative summation and keeps the per-step breakdown.
- **Every refusal is typed.** A pipeline that cannot be built correctly is refused at construction (a frame-pair mismatch, a missing accuracy, a parameter outside the characterized range). A point that cannot be transformed is a per-point error naming its reason: out of the method's domain, outside the characterized range, non-finite input. Infinity and NaN are never in-band signals.
- **The area of use is checked.** A point outside a step's stated area of use is computed and flagged as degraded by default, and refused under the strict posture.
- **Every pipeline explains itself.** It reports the operations used, the composed accuracy with its breakdown, the fitness notes, and the area of use.

## Operations

Every operation is a variant of `Method`, with validated parameters. "Exact" means the step computes the method's defining formula with no approximation beyond binary64 arithmetic itself; "stated" means the step carries the accuracy its parameter set's source states.

| Operation | Defined by | Accuracy | Fitness notes |
|---|---|---|---|
| Geographic/geocentric conversion | EPSG:9602 | Exact; closed-form inverse (Vermeille, 2011) | |
| Geocentric translations | EPSG:1031 | Stated | |
| Position Vector transformation | EPSG:1033 | Stated; exact inverse | Linearized rotation matrix |
| Coordinate Frame rotation | EPSG:1032 | Stated; exact inverse | Linearized rotation matrix |
| Mercator (variant A) | EPSG:9804 | Exact | Series inverse |
| Popular Visualisation Pseudo Mercator | EPSG:1024 | Exact | Visualization convention |
| Transverse Mercator (JHS formulas), UTM included | EPSG:9807 | Exact | Series inverse; JHS formula identity |
| Lambert Conic Conformal (2SP) | EPSG:9802 | Exact | |
| Lambert Conic Conformal (1SP) | EPSG:9801 | Exact | |
| Axis order reversal | EPSG:9843, EPSG:9844 | Exact | |
| Height-depth reversal | EPSG:1068 | Exact | |
| Unit conversion, per axis | Engine-defined | Exact | |

Steps compose into a `Pipeline`, validated at construction, whose accuracy is the conservative sum of its steps with the breakdown kept.

## EPSG catalog

The engine carries a small core catalog of independently sourced entries (units, ellipsoids, prime meridians, datums, and CRSs the engine's own tests and examples need), each with named constants. The full EPSG Geodetic Parameter Dataset is a separate crate, [`geodesia-epsg`](https://crates.io/crates/geodesia-epsg), which carries the registry's records under the EPSG Dataset Terms of Use.

Both implement the `Catalog` trait, so the same lookups work against either. A lookup returns the object with its status, current or deprecated with the registry's successors, and a deprecated code always yields the definition it names. Where the two catalogs hold the same EPSG identity they agree field for field, floats bit for bit, so a combined view over both (`Catalogs`) is safe and names the catalog that answered.

## Examples

Project the Transverse Mercator worked example of EPSG Guidance Note 7-2 into the British National Grid:

```rust
use geodesia::catalog::core as cat;
use geodesia::point::Coord2;
use geodesia::{
    Authority, Axis, AxisDirection, CartesianCs, Code, ConversionRecord, Crs, Ellipsoid,
    EllipsoidalCs, GeodeticDatum, Method, ObjectId, Pipeline, ProjectionDirection, Step,
    TransformOptions, TransverseMercatorParams,
};

fn id(code: &str) -> ObjectId {
    let authority = Authority::custom("EXAMPLE").expect("valid authority");
    ObjectId::new(authority, Code::text(code).expect("valid code"))
}
let lon_lat = || {
    vec![
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
    ]
};
let east_north = vec![
    Axis::new(AxisDirection::East, cat::meter().clone()),
    Axis::new(AxisDirection::North, cat::meter().clone()),
];
// Airy 1830, as the worked example states it.
let airy = Ellipsoid::from_inverse_flattening(id("airy-1830"), 6_377_563.396, 299.324_964_6)
    .expect("valid ellipsoid");
let datum = GeodeticDatum::new(id("osgb36"), airy.clone(), cat::greenwich().clone())
    .build()
    .expect("valid datum");
let source = Crs::geographic(
    id("osgb36-lon-lat"),
    datum.clone(),
    EllipsoidalCs::new(lon_lat()).expect("valid CS"),
)
.build()
.expect("valid CRS");
let base = geodesia::GeographicBase::new(
    id("osgb36-base"),
    datum,
    EllipsoidalCs::new(lon_lat()).expect("valid CS"),
);
let target = Crs::projected(
    id("british-national-grid"),
    base,
    ConversionRecord::new(ObjectId::epsg(9807), vec![]),
    CartesianCs::new(east_north).expect("valid CS"),
)
.build()
.expect("valid CRS");
// The British National Grid: origin 49 N, 2 W.
let params = TransverseMercatorParams::new(
    ProjectionDirection::GeographicToProjected,
    &airy,
    49.0,
    -2.0,
    0.999_601_271_7,
    400_000.0,
    -100_000.0,
)
.expect("valid parameters");
let step = Step::new(Method::TransverseMercator(params), lon_lat(), None).expect("valid step");
let grid = Pipeline::builder(&source, &target)
    .step(step)
    .build()
    .expect("valid pipeline");
let outcomes = grid
    .transform_2d(&[Coord2 { x: 0.5, y: 50.5 }], &TransformOptions::new())
    .expect("transform runs")
    .into_outcomes();
let projected = outcomes[0].transformed().expect("in domain");
assert!((projected.x - 577_274.99).abs() <= 0.01);
assert!((projected.y - 69_740.50).abs() <= 0.01);
```

## Tested targets

Byte-identical output on the cross-target corpus across:

| Target | How it was tested |
|---|---|
| `x86_64-pc-windows-msvc` | Native; release and debug profiles |
| `x86_64-unknown-linux-gnu` | Native, in WSL |
| `aarch64-unknown-linux-gnu` | Under QEMU user-mode emulation |
| `armv7-unknown-linux-gnueabihf` | Under QEMU user-mode emulation |
| `wasm32-wasip1` | Under wasmtime |
| `thumbv7em-none-eabihf` | Build only (`no_std` check); not executed |

## What it does not do

- **It does not select operations.** A pipeline is built from the steps the caller states or a catalog supplies; the engine validates them and records their source.
- **It reads no files.** It reads no geospatial formats and no datum-shift grids.
- **It does not parse definitions.** CRS values are built through the API or looked up in a catalog, not parsed from WKT or PROJ strings.

## Design

- `#![no_std]` with `alloc`. The engine needs an allocator, never an operating system, so it compiles for embedded and WASM targets as it is.
- `#![forbid(unsafe_code)]`.
- The core catalog is built at compile time. Every entry is validated during compilation, so an invalid entry is a compile error, and each lookup is a binary search over a table compiled into the program.
- Nothing is defaulted. Axis order, direction, and unit are stated per axis, and the datum and prime meridian are always explicit.
- Minimum supported Rust version: 1.88, edition 2024.

## Documentation

API documentation is on [docs.rs](https://docs.rs/geodesia). The [tolerance report](https://github.com/JustinGeoSci/geodesia/blob/main/TOLERANCE-REPORT.md) states each operation's measured accuracy, round-trip behavior, and domain boundaries, and the record of [differences from the reference implementation](https://github.com/JustinGeoSci/geodesia/blob/main/DIVERGENCES.md) lists every known disagreement with C PROJ and which answer is correct.

## Acknowledgments

The operations are validated against the worked examples of EPSG Guidance Note 7-2, against GIGS Test Procedures 5101, 5102, 5103, 5111, 5201, 5203, and 5204 (IOGP Report 430-2 v2.0; results in the [tolerance report](https://github.com/JustinGeoSci/geodesia/blob/main/TOLERANCE-REPORT.md)), and against C. F. F. Karney's transverse Mercator test set (Zenodo, doi:10.5281/zenodo.32470, CC0). The shipped tests use the Guidance Note's worked examples only; the conformance and comparison suites run outside this crate.

## References

- EPSG Guidance Note 7-2, *Coordinate Conversions and Transformations including Formulas* (IOGP Report 373-07-2).
- H. Vermeille. *An analytical method to transform geocentric into geodetic coordinates.* Journal of Geodesy 85(2), 2011.
- C. F. F. Karney. *Transverse Mercator with an accuracy of a few nanometers.* Journal of Geodesy 85(8), 2011.
- IOGP Report 430-2, *Geospatial Integrity of Geoscience Software (GIGS), User Guide*, v2.0.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. See also [NOTICE](NOTICE).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
