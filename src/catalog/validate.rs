// src/catalog/validate.rs

//! The record validators.
//!
//! One rule set validates a record in two places: at compile time, inside
//! a data crate's `const` assertions, so an invalid record fails that
//! crate's build, and at lookup, in the engine's loader, where the same
//! functions run at runtime as a backstop that returns a typed error
//! and never panics in a running program.
//!
//! Every validator is a `pub const fn` returning `Result`. Structural
//! rules (identity text, axis arity, axis orientation, and which fields a
//! kind requires) are decided directly. Numeric rules are decided exactly on
//! the registry's decimal text, by sign and by comparison against decimal
//! constants, never through a binary `f64`; the loader's `f64` rules run
//! again at load through the public constructors.

use crate::catalog::record::{
    CatalogTables, CrsKindRecord, CrsRecord, DatumRecord, DecimalValue, EllipsoidRecord,
    EllipsoidShape, ExtentRecord, OperationKindRecord, OperationRecord, ParameterValue,
    PrimeMeridianRecord, RecordId, RecordStatus, UnitFactor, UnitRecord,
};

// ===========================================================================
// RecordError
// ===========================================================================

/// Which kind of record broke a rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum RecordKind {
    /// A unit record.
    Unit,
    /// An ellipsoid record.
    Ellipsoid,
    /// A prime meridian record.
    PrimeMeridian,
    /// A datum record.
    Datum,
    /// A CRS record.
    Crs,
    /// A coordinate operation record.
    Operation,
    /// The tables as a whole (order and cross-record rules).
    Tables,
}

impl core::fmt::Display for RecordKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            RecordKind::Unit => "unit",
            RecordKind::Ellipsoid => "ellipsoid",
            RecordKind::PrimeMeridian => "prime meridian",
            RecordKind::Datum => "datum",
            RecordKind::Crs => "CRS",
            RecordKind::Operation => "operation",
            RecordKind::Tables => "tables",
        })
    }
}

/// Which record and which field broke which rule. Heap-free and `Copy`,
/// because stable `const` evaluation cannot build or drop a heap-holding
/// error, and a `const` validator must return this one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordError {
    kind: RecordKind,
    code: u32,
    field: &'static str,
    rule: &'static str,
}

impl RecordError {
    pub(crate) const fn new(
        kind: RecordKind,
        code: u32,
        field: &'static str,
        rule: &'static str,
    ) -> Self {
        Self {
            kind,
            code,
            field,
            rule,
        }
    }

    /// The kind of record that broke the rule.
    #[must_use]
    pub const fn kind(&self) -> RecordKind {
        self.kind
    }

    /// The record's code.
    #[must_use]
    pub const fn code(&self) -> u32 {
        self.code
    }

    /// The field that broke the rule.
    #[must_use]
    pub const fn field(&self) -> &'static str {
        self.field
    }

    /// The rule the field broke.
    #[must_use]
    pub const fn rule(&self) -> &'static str {
        self.rule
    }
}

impl core::fmt::Display for RecordError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "invalid {} record {}: {} {}",
            self.kind, self.code, self.field, self.rule
        )
    }
}

impl core::error::Error for RecordError {}

// ===========================================================================
// Decimal text rules
// ===========================================================================
// The compile-time numeric rules are decided exactly on the decimal text.
// Grammar: an optional '-', digits, an optional '.' with optional
// fraction digits (the registry prints some whole numbers as "1."), and
// an optional exponent ('E' or 'e', an optional sign, then digits).

/// Whether the text satisfies the D82 decimal grammar.
pub(crate) const fn decimal_grammar_ok(text: &str) -> bool {
    // The digit tests are written as direct byte-range compares rather
    // than `is_ascii_digit` calls: the compile-time interpreter pushes
    // a call frame per invocation and these loops run once per byte of
    // every decimal in the catalog, so the call overhead dominates the
    // whole-catalog evaluation. The semantics are identical.
    let b = text.as_bytes();
    let mut i = 0;
    if i < b.len() && b[i] == b'-' {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
        i += 1;
    }
    if i == digits_start {
        return false;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        // The registry prints some whole-number values with a trailing
        // dot ("1."), so the fraction digits are optional; the digit
        // machinery below runs on digit ranges and an empty fraction
        // range exactly.
        while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
            i += 1;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == b.len()
}

/// The parsed shape of a validated decimal text: the byte ranges of its
/// integer and fraction digits and its exponent, exact on the text. The
/// ranges index `bytes` directly; sub-slicing in compile-time
/// evaluation costs a call frame per split, so the parts carry indexes
/// instead.
struct DecimalParts<'t> {
    negative: bool,
    bytes: &'t [u8],
    int_start: usize,
    int_len: usize,
    frac_start: usize,
    frac_len: usize,
    /// The exponent, clamped to about ten to the twelfth either way. The
    /// clamp is exact for every comparison the validators make, because
    /// range rules run before order rules and a clamped magnitude fails
    /// every range rule first.
    exponent: i64,
}

const EXPONENT_CLAMP: i64 = 1_000_000_000_000;

/// Splits a grammar-valid decimal text into its parts.
const fn decimal_parts(text: &str) -> DecimalParts<'_> {
    let b = text.as_bytes();
    let mut i = 0;
    let negative = !b.is_empty() && b[0] == b'-';
    if negative {
        i = 1;
    }
    let int_start = i;
    while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
        i += 1;
    }
    let int_end = i;
    let mut frac_start = i;
    let mut frac_end = i;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        frac_start = i;
        while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
            i += 1;
        }
        frac_end = i;
    }
    let mut exponent: i64 = 0;
    if i < b.len() {
        // The exponent marker.
        i += 1;
        let mut exp_negative = false;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            exp_negative = b[i] == b'-';
            i += 1;
        }
        while i < b.len() && b[i] >= b'0' && b[i] <= b'9' {
            if exponent < EXPONENT_CLAMP {
                exponent = exponent * 10 + ((b[i] - b'0') as i64);
            }
            i += 1;
        }
        if exponent > EXPONENT_CLAMP {
            exponent = EXPONENT_CLAMP;
        }
        if exp_negative {
            exponent = -exponent;
        }
    }
    DecimalParts {
        negative,
        bytes: b,
        int_start,
        int_len: int_end - int_start,
        frac_start,
        frac_len: frac_end - frac_start,
        exponent,
    }
}

/// The digit at position `i` of the conceptual digit sequence (integer
/// digits then fraction digits), or `b'0'` past its end.
const fn digit_at(p: &DecimalParts<'_>, i: usize) -> u8 {
    if i < p.int_len {
        p.bytes[p.int_start + i]
    } else if i - p.int_len < p.frac_len {
        p.bytes[p.frac_start + (i - p.int_len)]
    } else {
        b'0'
    }
}

/// Whether every digit of parsed parts is zero.
const fn parts_are_zero(p: &DecimalParts<'_>) -> bool {
    let mut i = p.int_start;
    while i < p.int_start + p.int_len {
        if p.bytes[i] != b'0' {
            return false;
        }
        i += 1;
    }
    let mut i = p.frac_start;
    while i < p.frac_start + p.frac_len {
        if p.bytes[i] != b'0' {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether every digit of a grammar-valid decimal text is zero.
pub(crate) const fn decimal_is_zero(text: &str) -> bool {
    parts_are_zero(&decimal_parts(text))
}

/// The decimal exponent of the leading nonzero digit (the value lies in
/// `[10^e, 10^(e+1))`), or `None` for zero.
const fn leading_exponent(p: &DecimalParts<'_>) -> Option<i64> {
    let total = p.int_len + p.frac_len;
    let mut first = 0;
    while first < total {
        if digit_at(p, first) != b'0' {
            // Help the cast lint: the index fits far below i64 range.
            #[allow(clippy::cast_possible_wrap)]
            let int_len = p.int_len as i64;
            #[allow(clippy::cast_possible_wrap)]
            let first_i = first as i64;
            return Some(int_len - 1 - first_i + p.exponent);
        }
        first += 1;
    }
    None
}

/// Compares two grammar-valid decimal texts exactly.
pub(crate) const fn decimal_cmp(a: &str, b: &str) -> core::cmp::Ordering {
    parts_cmp(&decimal_parts(a), &decimal_parts(b))
}

/// Compares two parsed decimals exactly; the comparison `decimal_cmp`
/// states, for callers that hold the parts already.
const fn parts_cmp(pa: &DecimalParts<'_>, pb: &DecimalParts<'_>) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    let za = parts_are_zero(pa);
    let zb = parts_are_zero(pb);
    if za && zb {
        return Ordering::Equal;
    }
    if za {
        return if pb.negative {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    if zb {
        return if pa.negative {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if pa.negative != pb.negative {
        return if pa.negative {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let magnitude = decimal_magnitude_cmp(pa, pb);
    if pa.negative {
        magnitude.reverse()
    } else {
        magnitude
    }
}

/// Compares two nonzero magnitudes by leading exponent, then digit by
/// digit from each number's first nonzero digit.
const fn decimal_magnitude_cmp(
    pa: &DecimalParts<'_>,
    pb: &DecimalParts<'_>,
) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    let (Some(ea), Some(eb)) = (leading_exponent(pa), leading_exponent(pb)) else {
        // Unreachable: the caller handled zeros. Equal changes nothing.
        return Ordering::Equal;
    };
    if ea < eb {
        return Ordering::Less;
    }
    if ea > eb {
        return Ordering::Greater;
    }
    // Align on the first nonzero digit of each and compare outward.
    let mut first_a = 0;
    while digit_at(pa, first_a) == b'0' {
        first_a += 1;
    }
    let mut first_b = 0;
    while digit_at(pb, first_b) == b'0' {
        first_b += 1;
    }
    let len_a = pa.int_len + pa.frac_len - first_a;
    let len_b = pb.int_len + pb.frac_len - first_b;
    let longest = if len_a > len_b { len_a } else { len_b };
    let mut i = 0;
    while i < longest {
        let da = digit_at(pa, first_a + i);
        let db = digit_at(pb, first_b + i);
        if da < db {
            return Ordering::Less;
        }
        if da > db {
            return Ordering::Greater;
        }
        i += 1;
    }
    Ordering::Equal
}

/// Whether a grammar-valid decimal text is strictly positive.
pub(crate) const fn decimal_is_positive(text: &str) -> bool {
    let p = decimal_parts(text);
    !parts_are_zero(&p) && !p.negative
}

// ===========================================================================
// Shared field rules
// ===========================================================================

/// The authority-name rule the identity constructors apply: the shared
/// token validator of the constructors themselves, plus the spelling rule a
/// record implies. A spelling of a well-known authority must be the constant's
/// exact spelling (`EPSG`, `OGC`), so one authority can never exist under two
/// unequal spellings, and the loader's `Authority::custom` call cannot refuse a
/// validated name.
const fn authority_ok(name: &str) -> bool {
    let b = name.as_bytes();
    // The exact spelling `EPSG` satisfies both rules below (four ASCII
    // alphanumerics, and the well-known authority's own spelling), so
    // its answer is true either way. Deciding it first, with inline
    // byte compares, spares the compile-time interpreter the token scan
    // and the case-folding calls for nearly every identity a registry
    // catalog carries; every other text takes the full path.
    if b.len() == 4 && b[0] == b'E' && b[1] == b'P' && b[2] == b'S' && b[3] == b'G' {
        return true;
    }
    if crate::authority::validate_token("authority name", name).is_err() {
        return false;
    }
    if eq_ignore_ascii_case(b, b"EPSG") {
        return eq_bytes(b, b"EPSG");
    }
    if eq_ignore_ascii_case(b, b"OGC") {
        return eq_bytes(b, b"OGC");
    }
    true
}

const fn eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

// The slice method clippy prefers is not callable in `const fn`, so the
// comparison is written out byte by byte.
#[allow(clippy::manual_ignore_case_cmp)]
const fn eq_ignore_ascii_case(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i].to_ascii_lowercase() != b[i].to_ascii_lowercase() {
            return false;
        }
        i += 1;
    }
    true
}

/// One record's error, with less ceremony at each rule site.
const fn err(
    kind: RecordKind,
    code: u32,
    field: &'static str,
    rule: &'static str,
) -> Result<(), RecordError> {
    Err(RecordError::new(kind, code, field, rule))
}

/// The rules every identity reference obeys.
const fn check_id(
    kind: RecordKind,
    code: u32,
    field: &'static str,
    id: &RecordId,
) -> Result<(), RecordError> {
    if !authority_ok(id.authority) {
        return err(
            kind,
            code,
            field,
            "must carry a valid authority name (a well-known authority in its exact spelling)",
        );
    }
    Ok(())
}

/// The rules a status obeys: each successor's identity is valid.
const fn check_status(
    kind: RecordKind,
    code: u32,
    status: &RecordStatus,
) -> Result<(), RecordError> {
    if let RecordStatus::Deprecated { successors, .. } = status {
        let mut i = 0;
        while i < successors.len() {
            if let Err(error) = check_id(kind, code, "status successor", &successors[i]) {
                return Err(error);
            }
            i += 1;
        }
    }
    Ok(())
}

/// The rules a decimal value obeys everywhere: the D82 grammar.
const fn check_decimal(
    kind: RecordKind,
    code: u32,
    field: &'static str,
    value: &DecimalValue,
) -> Result<(), RecordError> {
    if !decimal_grammar_ok(value.digits) {
        return err(kind, code, field, "must satisfy the decimal grammar");
    }
    Ok(())
}

// The extent domains, parsed once here rather than on every comparison.
const LONGITUDE_LOW: DecimalParts<'static> = decimal_parts("-180");
const LONGITUDE_HIGH: DecimalParts<'static> = decimal_parts("180");
const LATITUDE_LOW: DecimalParts<'static> = decimal_parts("-90");
const LATITUDE_HIGH: DecimalParts<'static> = decimal_parts("90");

/// One extent edge: the grammar, then its domain, on a single parse.
const fn check_edge<'t>(
    kind: RecordKind,
    code: u32,
    field: &'static str,
    value: &'t DecimalValue,
    low: &DecimalParts<'static>,
    high: &DecimalParts<'static>,
) -> Result<DecimalParts<'t>, RecordError> {
    use core::cmp::Ordering;
    if !decimal_grammar_ok(value.digits) {
        return Err(RecordError::new(
            kind,
            code,
            field,
            "must satisfy the decimal grammar",
        ));
    }
    let parts = decimal_parts(value.digits);
    if matches!(parts_cmp(&parts, low), Ordering::Less)
        || matches!(parts_cmp(&parts, high), Ordering::Greater)
    {
        return Err(RecordError::new(
            kind,
            code,
            field,
            "must lie within its domain",
        ));
    }
    Ok(parts)
}

/// The rules an extent obeys: a valid identity, a name, grammar-valid
/// edges, edges within their domains, and south at most north. Each
/// edge's text is parsed once and the parts reused for every comparison.
const fn check_extent(
    kind: RecordKind,
    code: u32,
    extent: &ExtentRecord,
) -> Result<(), RecordError> {
    use core::cmp::Ordering;
    if let Err(error) = check_id(kind, code, "extent id", &extent.id) {
        return Err(error);
    }
    if extent.name.is_empty() {
        return err(kind, code, "extent name", "must not be empty");
    }
    if let Err(error) = check_edge(
        kind,
        code,
        "extent west",
        &extent.west_deg,
        &LONGITUDE_LOW,
        &LONGITUDE_HIGH,
    ) {
        return Err(error);
    }
    if let Err(error) = check_edge(
        kind,
        code,
        "extent east",
        &extent.east_deg,
        &LONGITUDE_LOW,
        &LONGITUDE_HIGH,
    ) {
        return Err(error);
    }
    let south = match check_edge(
        kind,
        code,
        "extent south",
        &extent.south_deg,
        &LATITUDE_LOW,
        &LATITUDE_HIGH,
    ) {
        Ok(parts) => parts,
        Err(error) => return Err(error),
    };
    let north = match check_edge(
        kind,
        code,
        "extent north",
        &extent.north_deg,
        &LATITUDE_LOW,
        &LATITUDE_HIGH,
    ) {
        Ok(parts) => parts,
        Err(error) => return Err(error),
    };
    if matches!(parts_cmp(&south, &north), Ordering::Greater) {
        return err(
            kind,
            code,
            "extent south",
            "must not exceed the extent's north edge",
        );
    }
    Ok(())
}

/// The rules a usage list obeys.
const fn check_usages(
    kind: RecordKind,
    code: u32,
    usages: &[crate::catalog::record::UsageRecord],
) -> Result<(), RecordError> {
    let mut i = 0;
    while i < usages.len() {
        if let Err(error) = check_extent(kind, code, &usages[i].extent) {
            return Err(error);
        }
        i += 1;
    }
    Ok(())
}

// ===========================================================================
// Per-record validators
// ===========================================================================

/// Validates a unit record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid authority name, an empty
/// name, a factor outside the decimal grammar, a factor that is not
/// strictly positive, or a sexagesimal packing on a non-angular kind.
pub const fn validate_unit_record(r: &UnitRecord) -> Result<(), RecordError> {
    let kind = RecordKind::Unit;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    match &r.factor {
        UnitFactor::Ratio {
            numerator,
            denominator,
        } => {
            if let Err(error) = check_decimal(kind, code, "factor numerator", numerator) {
                return Err(error);
            }
            if let Err(error) = check_decimal(kind, code, "factor denominator", denominator) {
                return Err(error);
            }
            if !decimal_is_positive(numerator.digits) {
                return err(kind, code, "factor numerator", "must be strictly positive");
            }
            if !decimal_is_positive(denominator.digits) {
                return err(
                    kind,
                    code,
                    "factor denominator",
                    "must be strictly positive",
                );
            }
        }
        UnitFactor::Sexagesimal(_) => {
            if !matches!(r.kind, crate::catalog::record::UnitKindRecord::Angular) {
                return err(
                    kind,
                    code,
                    "factor",
                    "a sexagesimal packing applies to an angular unit only",
                );
            }
        }
    }
    check_status(kind, code, &r.status)
}

/// Validates an ellipsoid record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid identity, an empty name,
/// a semi-major axis that is not a strictly positive decimal, an inverse
/// flattening not greater than one, or a semi-minor axis that is not
/// positive or exceeds the semi-major axis.
pub const fn validate_ellipsoid_record(r: &EllipsoidRecord) -> Result<(), RecordError> {
    use core::cmp::Ordering;
    let kind = RecordKind::Ellipsoid;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    if let Err(error) = check_id(kind, code, "unit", &r.unit) {
        return Err(error);
    }
    if let Err(error) = check_decimal(kind, code, "semi_major", &r.semi_major) {
        return Err(error);
    }
    if !decimal_is_positive(r.semi_major.digits) {
        return err(kind, code, "semi_major", "must be positive");
    }
    match &r.shape {
        EllipsoidShape::InverseFlattening(value) => {
            if let Err(error) = check_decimal(kind, code, "inverse flattening", value) {
                return Err(error);
            }
            if !matches!(decimal_cmp(value.digits, "1"), Ordering::Greater) {
                return err(kind, code, "inverse flattening", "must exceed one");
            }
        }
        EllipsoidShape::SemiMinor(value) => {
            if let Err(error) = check_decimal(kind, code, "semi-minor axis", value) {
                return Err(error);
            }
            if !decimal_is_positive(value.digits) {
                return err(kind, code, "semi-minor axis", "must be positive");
            }
            if matches!(
                decimal_cmp(value.digits, r.semi_major.digits),
                Ordering::Greater
            ) {
                return err(
                    kind,
                    code,
                    "semi-minor axis",
                    "must not exceed the semi-major axis",
                );
            }
        }
        EllipsoidShape::Sphere => {}
    }
    check_status(kind, code, &r.status)
}

/// Validates a prime meridian record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid identity, an empty name,
/// or a longitude outside the decimal grammar.
pub const fn validate_prime_meridian_record(r: &PrimeMeridianRecord) -> Result<(), RecordError> {
    let kind = RecordKind::PrimeMeridian;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    if let Err(error) = check_id(kind, code, "unit", &r.unit) {
        return Err(error);
    }
    if let Err(error) = check_decimal(kind, code, "greenwich_longitude", &r.greenwich_longitude) {
        return Err(error);
    }
    check_status(kind, code, &r.status)
}

/// Validates a datum record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid identity or reference, an
/// empty name, a frame epoch outside the decimal grammar, an ensemble
/// accuracy that is not strictly positive, or an invalid usage.
pub const fn validate_datum_record(r: &DatumRecord) -> Result<(), RecordError> {
    let kind = RecordKind::Datum;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    if let Err(error) = check_id(kind, code, "ellipsoid", &r.ellipsoid) {
        return Err(error);
    }
    if let Err(error) = check_id(kind, code, "prime_meridian", &r.prime_meridian) {
        return Err(error);
    }
    if let Some(epoch) = &r.frame_epoch
        && let Err(error) = check_decimal(kind, code, "frame_epoch", epoch)
    {
        return Err(error);
    }
    if let Some(ensemble) = &r.ensemble {
        if let Err(error) = check_decimal(kind, code, "ensemble accuracy", &ensemble.accuracy_m) {
            return Err(error);
        }
        if !decimal_is_positive(ensemble.accuracy_m.digits) {
            return err(kind, code, "ensemble accuracy", "must be strictly positive");
        }
        let mut i = 0;
        while i < ensemble.members.len() {
            if let Err(error) = check_id(kind, code, "ensemble member", &ensemble.members[i]) {
                return Err(error);
            }
            i += 1;
        }
    }
    if let Err(error) = check_usages(kind, code, r.usages) {
        return Err(error);
    }
    check_status(kind, code, &r.status)
}

/// The orientation texts the engine recognizes, each with the axis
/// direction it loads as.
const RECOGNIZED_ORIENTATIONS: [&str; 9] = [
    "north",
    "south",
    "east",
    "west",
    "up",
    "down",
    "geocentricX",
    "geocentricY",
    "geocentricZ",
];

const fn orientation_recognized(text: &str) -> bool {
    let mut i = 0;
    while i < RECOGNIZED_ORIENTATIONS.len() {
        if eq_bytes(text.as_bytes(), RECOGNIZED_ORIENTATIONS[i].as_bytes()) {
            return true;
        }
        i += 1;
    }
    false
}

/// The axis count each CRS kind requires.
const fn required_axes(kind: CrsKindRecord) -> usize {
    match kind {
        CrsKindRecord::Geographic2D | CrsKindRecord::Projected => 2,
        CrsKindRecord::Geographic3D | CrsKindRecord::Geocentric => 3,
    }
}

/// Validates a CRS record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid identity or reference, an
/// empty name, a kind missing its required references or carrying the
/// other kind's, the wrong axis count, an axis without its name or
/// abbreviation, an unrecognized orientation, axis orders that are not
/// one through the count in sequence, or an invalid usage.
pub const fn validate_crs_record(r: &CrsRecord) -> Result<(), RecordError> {
    let kind = RecordKind::Crs;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    if let Err(error) = check_crs_references(r) {
        return Err(error);
    }
    if r.axes.len() != required_axes(r.kind) {
        return err(kind, code, "axes", "must match the kind's axis count");
    }
    let mut i = 0;
    while i < r.axes.len() {
        let axis = &r.axes[i];
        if axis.name.is_empty() {
            return err(kind, code, "axis name", "must not be empty");
        }
        if axis.abbreviation.is_empty() {
            return err(kind, code, "axis abbreviation", "must not be empty");
        }
        if !orientation_recognized(axis.orientation) {
            return err(kind, code, "axis orientation", "must be a recognized text");
        }
        // The axes come in registry order, so each order field is its
        // 1-based position; the cast is exact for i < 255 and the arity
        // rule already bounded the count.
        #[allow(clippy::cast_possible_truncation)]
        let expected = (i + 1) as u8;
        if axis.order != expected {
            return err(
                kind,
                code,
                "axis order",
                "must run from one upward in sequence",
            );
        }
        if let Err(error) = check_id(kind, code, "axis unit", &axis.unit) {
            return Err(error);
        }
        // Two axes of one system never share an orientation, the record
        // form of the constructors' duplicate-direction rule.
        let mut earlier = 0;
        while earlier < i {
            if eq_bytes(
                r.axes[earlier].orientation.as_bytes(),
                axis.orientation.as_bytes(),
            ) {
                return err(
                    kind,
                    code,
                    "axis orientation",
                    "must not repeat another axis's orientation",
                );
            }
            earlier += 1;
        }
        i += 1;
    }
    if let Err(error) = check_usages(kind, code, r.usages) {
        return Err(error);
    }
    check_status(kind, code, &r.status)
}

/// The kind-specific reference rules of a CRS record.
const fn check_crs_references(r: &CrsRecord) -> Result<(), RecordError> {
    let kind = RecordKind::Crs;
    let code = r.id.code;
    match r.kind {
        CrsKindRecord::Geographic2D | CrsKindRecord::Geographic3D | CrsKindRecord::Geocentric => {
            let Some(datum) = &r.datum else {
                return err(kind, code, "datum", "is required for this kind");
            };
            if let Err(error) = check_id(kind, code, "datum", datum) {
                return Err(error);
            }
            if r.base_crs.is_some() || r.conversion.is_some() {
                return err(kind, code, "base_crs", "applies to projected records only");
            }
        }
        CrsKindRecord::Projected => {
            let (Some(base), Some(conversion)) = (&r.base_crs, &r.conversion) else {
                return err(
                    kind,
                    code,
                    "base_crs",
                    "a projected record needs its base and conversion",
                );
            };
            if let Err(error) = check_id(kind, code, "base_crs", base) {
                return Err(error);
            }
            if let Err(error) = check_id(kind, code, "conversion", conversion) {
                return Err(error);
            }
            if r.datum.is_some() {
                return err(
                    kind,
                    code,
                    "datum",
                    "a projected record carries its datum through its base",
                );
            }
        }
    }
    Ok(())
}

/// Validates a coordinate operation record.
///
/// # Errors
///
/// Returns the first rule violation: an invalid identity or reference; an
/// empty name or method name; a transformation without its CRS pair or a
/// conversion with one; an invalid parameter; an accuracy that is not a
/// strictly positive decimal; or an invalid usage.
pub const fn validate_operation_record(r: &OperationRecord) -> Result<(), RecordError> {
    let kind = RecordKind::Operation;
    let code = r.id.code;
    if let Err(error) = check_id(kind, code, "id", &r.id) {
        return Err(error);
    }
    if r.name.is_empty() {
        return err(kind, code, "name", "must not be empty");
    }
    if let Err(error) = check_id(kind, code, "method", &r.method) {
        return Err(error);
    }
    if r.method_name.is_empty() {
        return err(kind, code, "method_name", "must not be empty");
    }
    match r.kind {
        OperationKindRecord::Transformation => {
            let (Some(source), Some(target)) = (&r.source_crs, &r.target_crs) else {
                return err(
                    kind,
                    code,
                    "source_crs",
                    "a transformation needs its CRS pair",
                );
            };
            if let Err(error) = check_id(kind, code, "source_crs", source) {
                return Err(error);
            }
            if let Err(error) = check_id(kind, code, "target_crs", target) {
                return Err(error);
            }
        }
        OperationKindRecord::Conversion => {
            if r.source_crs.is_some() || r.target_crs.is_some() {
                return err(kind, code, "source_crs", "a conversion carries no CRS pair");
            }
        }
    }
    let mut i = 0;
    while i < r.parameters.len() {
        let parameter = &r.parameters[i];
        if parameter.name.is_empty() {
            return err(kind, code, "parameter name", "must not be empty");
        }
        match &parameter.value {
            ParameterValue::Value { value, unit } => {
                if let Err(error) = check_decimal(kind, code, "parameter value", value) {
                    return Err(error);
                }
                if let Err(error) = check_id(kind, code, "parameter unit", unit) {
                    return Err(error);
                }
            }
            ParameterValue::File(name) => {
                if name.is_empty() {
                    return err(kind, code, "parameter file", "must not be empty");
                }
            }
            ParameterValue::Reference(reference) => {
                if let Err(error) = check_id(kind, code, "parameter reference", reference) {
                    return Err(error);
                }
            }
        }
        i += 1;
    }
    if let Some(accuracy) = &r.accuracy_m {
        if let Err(error) = check_decimal(kind, code, "accuracy_m", accuracy) {
            return Err(error);
        }
        // Zero is admitted: the registry states an exact operation (a
        // prime-meridian shift, a longitude rotation) as accuracy 0.
        if !decimal_is_positive(accuracy.digits) && !decimal_is_zero(accuracy.digits) {
            return err(kind, code, "accuracy_m", "must not be negative");
        }
    }
    if let Err(error) = check_usages(kind, code, r.usages) {
        return Err(error);
    }
    check_status(kind, code, &r.status)
}

// ===========================================================================
// Whole-table validation
// ===========================================================================

/// The table key: authority names by bytes, then codes by value.
const fn id_less(a: &RecordId, b: &RecordId) -> bool {
    use core::cmp::Ordering;
    match cmp_bytes(a.authority.as_bytes(), b.authority.as_bytes()) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => a.code < b.code,
    }
}

const fn cmp_bytes(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    let shorter = if a.len() < b.len() { a.len() } else { b.len() };
    let mut i = 0;
    while i < shorter {
        if a[i] < b[i] {
            return Ordering::Less;
        }
        if a[i] > b[i] {
            return Ordering::Greater;
        }
        i += 1;
    }
    if a.len() < b.len() {
        Ordering::Less
    } else if a.len() > b.len() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

const fn ids_equal(a: &RecordId, b: &RecordId) -> bool {
    eq_bytes(a.authority.as_bytes(), b.authority.as_bytes()) && a.code == b.code
}

// The lookups below run by binary search under the table key. The
// reference checks that call them run only after `validate_table_order`
// has proven every table strictly sorted under `id_less`, so the search
// is exact; on an unsorted slice outside that path it would merely miss,
// never read out of bounds. The search matters in `const` evaluation,
// where the interpreter walks a full catalog's references: a linear scan
// is quadratic in the catalog and takes hours interpreted, the binary
// search minutes, with identical results.
//
// When the table's first and last rows both carry the target's
// authority, the strict (authority, code) order puts every row between
// them under that authority too, so the search compares integer codes
// alone, exactly; otherwise it compares whole identities. A registry
// catalog is single-authority, so its lookups take the integer search.
macro_rules! sorted_lookup {
    ($name:ident, $field:ident, $record:ty) => {
        const fn $name<'t>(t: &'t CatalogTables, id: &RecordId) -> Option<&'t $record> {
            let table = t.$field;
            let len = table.len();
            if len == 0 {
                return None;
            }
            let authority = id.authority.as_bytes();
            let uniform = eq_bytes(table[0].id.authority.as_bytes(), authority)
                && eq_bytes(table[len - 1].id.authority.as_bytes(), authority);
            let mut low = 0;
            let mut high = len;
            while low < high {
                let middle = low + (high - low) / 2;
                let row = &table[middle].id;
                if uniform {
                    if row.code == id.code {
                        return Some(&table[middle]);
                    }
                    if row.code < id.code {
                        low = middle + 1;
                    } else {
                        high = middle;
                    }
                } else {
                    if ids_equal(row, id) {
                        return Some(&table[middle]);
                    }
                    if id_less(row, id) {
                        low = middle + 1;
                    } else {
                        high = middle;
                    }
                }
            }
            None
        }
    };
}

sorted_lookup!(unit_lookup, units, UnitRecord);
sorted_lookup!(ellipsoid_lookup, ellipsoids, EllipsoidRecord);
sorted_lookup!(prime_meridian_lookup, prime_meridians, PrimeMeridianRecord);
sorted_lookup!(datum_lookup, datums, DatumRecord);
sorted_lookup!(crs_lookup, crss, CrsRecord);
sorted_lookup!(operation_lookup, operations, OperationRecord);

/// Whether a unit table holds an identity.
const fn unit_exists(t: &CatalogTables, id: &RecordId) -> bool {
    unit_lookup(t, id).is_some()
}

const fn ellipsoid_exists(t: &CatalogTables, id: &RecordId) -> bool {
    ellipsoid_lookup(t, id).is_some()
}

const fn prime_meridian_exists(t: &CatalogTables, id: &RecordId) -> bool {
    prime_meridian_lookup(t, id).is_some()
}

const fn datum_exists(t: &CatalogTables, id: &RecordId) -> bool {
    datum_lookup(t, id).is_some()
}

/// Validates every record of a catalog's tables, plus the key order
/// (strictly increasing by authority bytes then code), the referential
/// integrity of every identity reference, and the cross-record rules (an
/// ensemble's members exist; a projected CRS's base is a geographic
/// record and its conversion is a conversion record).
///
/// # Errors
///
/// Returns the first violation found, in table order: units, ellipsoids,
/// prime meridians, datums, CRSs, and operations.
pub const fn validate_tables(t: &CatalogTables) -> Result<(), RecordError> {
    if let Err(error) = validate_table_records(t) {
        return Err(error);
    }
    if let Err(error) = validate_table_order(t) {
        return Err(error);
    }
    validate_table_references(t)
}

/// Every record passes its own validator.
const fn validate_table_records(t: &CatalogTables) -> Result<(), RecordError> {
    let mut i = 0;
    while i < t.units.len() {
        if let Err(error) = validate_unit_record(&t.units[i]) {
            return Err(error);
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.ellipsoids.len() {
        if let Err(error) = validate_ellipsoid_record(&t.ellipsoids[i]) {
            return Err(error);
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.prime_meridians.len() {
        if let Err(error) = validate_prime_meridian_record(&t.prime_meridians[i]) {
            return Err(error);
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.datums.len() {
        if let Err(error) = validate_datum_record(&t.datums[i]) {
            return Err(error);
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.crss.len() {
        if let Err(error) = validate_crs_record(&t.crss[i]) {
            return Err(error);
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.operations.len() {
        if let Err(error) = validate_operation_record(&t.operations[i]) {
            return Err(error);
        }
        i += 1;
    }
    Ok(())
}

/// Every table is strictly increasing under the key, so a duplicate or a
/// misordered entry is refused.
const fn validate_table_order(t: &CatalogTables) -> Result<(), RecordError> {
    let kind = RecordKind::Tables;
    let mut i = 1;
    while i < t.units.len() {
        if !id_less(&t.units[i - 1].id, &t.units[i].id) {
            return err(kind, t.units[i].id.code, "units", "must be strictly sorted");
        }
        i += 1;
    }
    let mut i = 1;
    while i < t.ellipsoids.len() {
        if !id_less(&t.ellipsoids[i - 1].id, &t.ellipsoids[i].id) {
            return err(
                kind,
                t.ellipsoids[i].id.code,
                "ellipsoids",
                "must be strictly sorted",
            );
        }
        i += 1;
    }
    let mut i = 1;
    while i < t.prime_meridians.len() {
        if !id_less(&t.prime_meridians[i - 1].id, &t.prime_meridians[i].id) {
            return err(
                kind,
                t.prime_meridians[i].id.code,
                "prime_meridians",
                "must be strictly sorted",
            );
        }
        i += 1;
    }
    let mut i = 1;
    while i < t.datums.len() {
        if !id_less(&t.datums[i - 1].id, &t.datums[i].id) {
            return err(
                kind,
                t.datums[i].id.code,
                "datums",
                "must be strictly sorted",
            );
        }
        i += 1;
    }
    let mut i = 1;
    while i < t.crss.len() {
        if !id_less(&t.crss[i - 1].id, &t.crss[i].id) {
            return err(kind, t.crss[i].id.code, "crss", "must be strictly sorted");
        }
        i += 1;
    }
    let mut i = 1;
    while i < t.operations.len() {
        if !id_less(&t.operations[i - 1].id, &t.operations[i].id) {
            return err(
                kind,
                t.operations[i].id.code,
                "operations",
                "must be strictly sorted",
            );
        }
        i += 1;
    }
    Ok(())
}

/// Every identity reference resolves in the right table, and the
/// cross-record rules hold.
const fn validate_table_references(t: &CatalogTables) -> Result<(), RecordError> {
    if let Err(error) = validate_unit_and_datum_references(t) {
        return Err(error);
    }
    if let Err(error) = validate_crs_references_in_tables(t) {
        return Err(error);
    }
    validate_operation_references(t)
}

const fn validate_unit_and_datum_references(t: &CatalogTables) -> Result<(), RecordError> {
    let kind = RecordKind::Tables;
    let mut i = 0;
    while i < t.ellipsoids.len() {
        if !unit_exists(t, &t.ellipsoids[i].unit) {
            return err(
                kind,
                t.ellipsoids[i].id.code,
                "ellipsoid unit",
                "must exist",
            );
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.prime_meridians.len() {
        if !unit_exists(t, &t.prime_meridians[i].unit) {
            return err(
                kind,
                t.prime_meridians[i].id.code,
                "prime meridian unit",
                "must exist",
            );
        }
        i += 1;
    }
    let mut i = 0;
    while i < t.datums.len() {
        let datum = &t.datums[i];
        if !ellipsoid_exists(t, &datum.ellipsoid) {
            return err(kind, datum.id.code, "datum ellipsoid", "must exist");
        }
        if !prime_meridian_exists(t, &datum.prime_meridian) {
            return err(kind, datum.id.code, "datum prime meridian", "must exist");
        }
        if let Some(ensemble) = &datum.ensemble {
            let mut m = 0;
            while m < ensemble.members.len() {
                if !datum_exists(t, &ensemble.members[m]) {
                    return err(kind, datum.id.code, "ensemble member", "must exist");
                }
                m += 1;
            }
        }
        i += 1;
    }
    Ok(())
}

/// The unit kind an axis must reference, the record form of the
/// constructors' per-direction rule: on an ellipsoidal system the compass
/// orientations are angular and the vertical ones linear; on a Cartesian
/// system (geocentric and projected records) every axis is linear.
const fn axis_unit_kind_fits(
    crs_kind: crate::catalog::record::CrsKindRecord,
    orientation: &str,
    unit_kind: crate::catalog::record::UnitKindRecord,
) -> bool {
    use crate::catalog::record::UnitKindRecord;
    let compass = eq_bytes(orientation.as_bytes(), b"north")
        || eq_bytes(orientation.as_bytes(), b"south")
        || eq_bytes(orientation.as_bytes(), b"east")
        || eq_bytes(orientation.as_bytes(), b"west");
    match crs_kind {
        CrsKindRecord::Geographic2D | CrsKindRecord::Geographic3D => {
            if compass {
                matches!(unit_kind, UnitKindRecord::Angular)
            } else {
                matches!(unit_kind, UnitKindRecord::Linear)
            }
        }
        _ => matches!(unit_kind, UnitKindRecord::Linear),
    }
}

const fn validate_crs_references_in_tables(t: &CatalogTables) -> Result<(), RecordError> {
    let kind = RecordKind::Tables;
    let mut i = 0;
    while i < t.crss.len() {
        let crs = &t.crss[i];
        if let Some(datum) = &crs.datum
            && !datum_exists(t, datum)
        {
            return err(kind, crs.id.code, "CRS datum", "must exist");
        }
        let mut a = 0;
        while a < crs.axes.len() {
            let Some(unit) = unit_lookup(t, &crs.axes[a].unit) else {
                return err(kind, crs.id.code, "axis unit", "must exist");
            };
            if !axis_unit_kind_fits(crs.kind, crs.axes[a].orientation, unit.kind) {
                return err(
                    kind,
                    crs.id.code,
                    "axis unit",
                    "must fit the axis orientation's kind",
                );
            }
            a += 1;
        }
        if let Some(base) = &crs.base_crs {
            let Some(base_record) = crs_lookup(t, base) else {
                return err(kind, crs.id.code, "base CRS", "must exist");
            };
            if !matches!(
                base_record.kind,
                CrsKindRecord::Geographic2D | CrsKindRecord::Geographic3D
            ) {
                return err(kind, crs.id.code, "base CRS", "must be geographic");
            }
        }
        if let Some(conversion) = &crs.conversion {
            let Some(operation) = operation_lookup(t, conversion) else {
                return err(kind, crs.id.code, "conversion", "must exist");
            };
            if !matches!(operation.kind, OperationKindRecord::Conversion) {
                return err(kind, crs.id.code, "conversion", "must be a conversion");
            }
        }
        i += 1;
    }
    Ok(())
}

const fn validate_operation_references(t: &CatalogTables) -> Result<(), RecordError> {
    let kind = RecordKind::Tables;
    let mut i = 0;
    while i < t.operations.len() {
        let operation = &t.operations[i];
        if let Some(source) = &operation.source_crs
            && crs_lookup(t, source).is_none()
        {
            return err(kind, operation.id.code, "source CRS", "must exist");
        }
        if let Some(target) = &operation.target_crs
            && crs_lookup(t, target).is_none()
        {
            return err(kind, operation.id.code, "target CRS", "must exist");
        }
        let mut p = 0;
        while p < operation.parameters.len() {
            if let ParameterValue::Value { unit, .. } = &operation.parameters[p].value
                && !unit_exists(t, unit)
            {
                return err(kind, operation.id.code, "parameter unit", "must exist");
            }
            p += 1;
        }
        i += 1;
    }
    Ok(())
}
