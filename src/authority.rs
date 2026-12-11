// src/authority.rs

//! Authority-qualified identities for geodetic objects.
//!
//! A bare integer code is ambiguous. `102100` means one thing to ESRI and
//! nothing to EPSG, and two authorities can assign the same number to
//! different objects. Every identity in this crate is therefore an
//! [`ObjectId`]: an [`Authority`] plus a [`Code`]. A caller-local escape
//! hatch is provided through [`Authority::custom`], so objects that no
//! registry publishes can still be identified without pretending to carry a
//! registry's name.

use alloc::borrow::Cow;
use core::cmp::Ordering;
use core::fmt;

use crate::error::ConstructionError;

// ===========================================================================
// Authority
// ===========================================================================

/// The namespace that assigned an object's code.
///
/// Well-known authorities are provided as constants ([`Authority::EPSG`],
/// [`Authority::OGC`]). Anything else, including a caller-local identity
/// for a hand-built object, goes through [`Authority::custom`], which
/// validates the name and refuses the reserved well-known names, so one
/// authority can never exist under two unequal spellings.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Authority(AuthorityRepr);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum AuthorityRepr {
    Epsg,
    Ogc,
    Custom(Cow<'static, str>),
}

impl Authority {
    /// The IOGP EPSG Geodetic Parameter Dataset registry.
    pub const EPSG: Self = Self(AuthorityRepr::Epsg);

    /// The Open Geospatial Consortium.
    pub const OGC: Self = Self(AuthorityRepr::Ogc);

    /// A caller-defined authority, the escape hatch for identifying
    /// objects that no registry publishes.
    ///
    /// The name must be 1–64 characters, each ASCII alphanumeric or one of
    /// `-`, `_`, `.`, and must not spell a reserved well-known authority
    /// (`EPSG`, `OGC`, compared case-insensitively); the constants serve
    /// for those, so that identity comparison never splits one authority
    /// into two unequal values.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::InvalidText`] when the name is empty,
    /// too long, contains a disallowed character, or is reserved.
    pub fn custom(name: &str) -> Result<Self, ConstructionError> {
        validate_token("authority name", name)?;
        if name.eq_ignore_ascii_case("EPSG") || name.eq_ignore_ascii_case("OGC") {
            return Err(ConstructionError::InvalidText {
                field: "authority name",
                reason: "reserved well-known authority name; use the built-in constant",
            });
        }
        Ok(Self(AuthorityRepr::Custom(Cow::Owned(name.into()))))
    }

    /// The authority's name as text (`"EPSG"`, `"OGC"`, or the custom name).
    #[must_use]
    pub fn as_str(&self) -> &str {
        match &self.0 {
            AuthorityRepr::Epsg => "EPSG",
            AuthorityRepr::Ogc => "OGC",
            AuthorityRepr::Custom(name) => name,
        }
    }
}

impl fmt::Display for Authority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ===========================================================================
// Code
// ===========================================================================

/// An object code within an authority's namespace.
///
/// Two variants span the space of codes in use, numeric (the EPSG style)
/// and short text (the OGC style, `CRS84`), so the enum is closed on
/// purpose. A code that is neither a number nor text is not a code.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Code {
    /// A numeric code, such as EPSG `4326`.
    Numeric(u32),
    /// A validated text code, such as OGC `CRS84`.
    Text(TextCode),
}

impl Code {
    /// Builds a text code after validating it.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::InvalidText`] when the text is empty,
    /// longer than 64 characters, or contains a character outside ASCII
    /// alphanumerics and `-`, `_`, `.`.
    pub fn text(text: &str) -> Result<Self, ConstructionError> {
        match TextCode::new(text) {
            Ok(code) => Ok(Code::Text(code)),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`Code::text`], through
    /// [`TextCode::new_static`].
    pub(crate) const fn text_static(text: &'static str) -> Self {
        Code::Text(TextCode::new_static(text))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Code::Numeric(n) => write!(f, "{n}"),
            Code::Text(t) => f.write_str(t.as_str()),
        }
    }
}

/// A validated text code (see [`Code::Text`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TextCode(Cow<'static, str>);

impl TextCode {
    /// Builds a text code after validating it (rules under [`Code::text`]).
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::InvalidText`] under the same rules as
    /// [`Code::text`].
    pub fn new(text: &str) -> Result<Self, ConstructionError> {
        match validate_token("text code", text) {
            Ok(()) => Ok(Self(Cow::Owned(text.into()))),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`TextCode::new`]: the same validator on a
    /// `'static` borrow, panicking on a rule violation so that, inside a
    /// `const` evaluation, an invalid entry is a compile error. Reachable
    /// only through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(text: &'static str) -> Self {
        match validate_token("text code", text) {
            Ok(()) => Self(Cow::Borrowed(text)),
            Err(_) => panic!("invalid core catalog entry: TextCode"),
        }
    }

    /// The code as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// ===========================================================================
// ObjectId
// ===========================================================================

/// An authority-qualified identity, authority plus code.
///
/// `ObjectId` implements `Eq` and `Hash`, because identity equality is
/// exact and well-defined, so identities can key maps. (Composite
/// geodetic values such as a CRS do not implement `==`; their
/// comparisons are named functions, each answering one stated question.)
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ObjectId {
    authority: Authority,
    code: Code,
}

impl ObjectId {
    /// Builds an identity from an authority and a code.
    #[must_use]
    pub const fn new(authority: Authority, code: Code) -> Self {
        Self { authority, code }
    }

    /// Convenience for an EPSG numeric identity.
    #[must_use]
    pub const fn epsg(code: u32) -> Self {
        Self::new(Authority::EPSG, Code::Numeric(code))
    }

    /// The authority that assigned this identity.
    #[must_use]
    pub fn authority(&self) -> &Authority {
        &self.authority
    }

    /// The code within the authority's namespace.
    #[must_use]
    pub fn code(&self) -> &Code {
        &self.code
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.authority, self.code)
    }
}

// ===========================================================================
// Shared text validation
// ===========================================================================

/// # The shared validator is one `const fn`, byte by byte
///
/// The runtime constructors and the compile-time `_static` twins call
/// exactly this function, so the two paths cannot drift. The character
/// rule runs over bytes rather than `chars`. Every byte of a non-ASCII
/// character fails the ASCII test exactly as its `char` does, so the
/// accepted set is unchanged.
pub(crate) const fn validate_token(
    field: &'static str,
    text: &str,
) -> Result<(), ConstructionError> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Err(ConstructionError::InvalidText {
            field,
            reason: "must not be empty",
        });
    }
    if bytes.len() > 64 {
        return Err(ConstructionError::InvalidText {
            field,
            reason: "must be at most 64 characters",
        });
    }
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let allowed = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.');
        if !allowed {
            return Err(ConstructionError::InvalidText {
                field,
                reason: "characters must be ASCII alphanumeric or one of '-', '_', '.'",
            });
        }
        index += 1;
    }
    Ok(())
}

// ===========================================================================
// The catalog's identity key (crate-private; no public ordering)
// ===========================================================================

/// # One total order for the catalog's tables, never a public trait
///
/// The sorted-table lookup needs a total order on identities. Public
/// identity types deliberately carry no `Ord`, so the order lives here as
/// a crate-private `const fn`, usable both by the compile-time table
/// check and by the runtime binary search. Authorities order EPSG, then
/// OGC, then custom names by bytes; codes order numeric before text,
/// numeric by value, text by bytes. The order is consistent with `Eq`, so
/// two identities compare `Equal` exactly when they are equal.
pub(crate) const fn compare_identities(a: &ObjectId, b: &ObjectId) -> Ordering {
    let authority = compare_authorities(&a.authority, &b.authority);
    if !matches!(authority, Ordering::Equal) {
        return authority;
    }
    compare_codes(&a.code, &b.code)
}

const fn authority_rank(authority: &Authority) -> u8 {
    match &authority.0 {
        AuthorityRepr::Epsg => 0,
        AuthorityRepr::Ogc => 1,
        AuthorityRepr::Custom(_) => 2,
    }
}

const fn compare_authorities(a: &Authority, b: &Authority) -> Ordering {
    let (ra, rb) = (authority_rank(a), authority_rank(b));
    if ra < rb {
        return Ordering::Less;
    }
    if ra > rb {
        return Ordering::Greater;
    }
    match (&a.0, &b.0) {
        (AuthorityRepr::Custom(na), AuthorityRepr::Custom(nb)) => {
            compare_bytes(cow_bytes(na), cow_bytes(nb))
        }
        _ => Ordering::Equal,
    }
}

const fn compare_codes(a: &Code, b: &Code) -> Ordering {
    match (a, b) {
        (Code::Numeric(na), Code::Numeric(nb)) => {
            if *na < *nb {
                Ordering::Less
            } else if *na > *nb {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
        (Code::Numeric(_), Code::Text(_)) => Ordering::Less,
        (Code::Text(_), Code::Numeric(_)) => Ordering::Greater,
        (Code::Text(ta), Code::Text(tb)) => compare_bytes(cow_bytes(&ta.0), cow_bytes(&tb.0)),
    }
}

// The reference-to-Cow parameter is deliberate (clippy would prefer
// &str): the callers hold `Cow` fields, and `Cow::as_ref` is not
// `const`, so the `const` key function matches on the `Cow` itself.
#[allow(clippy::ptr_arg)]
const fn cow_bytes<'c>(text: &'c Cow<'static, str>) -> &'c [u8] {
    match text {
        Cow::Borrowed(s) => s.as_bytes(),
        Cow::Owned(s) => s.as_str().as_bytes(),
    }
}

const fn compare_bytes(a: &[u8], b: &[u8]) -> Ordering {
    let mut index = 0;
    let shorter = if a.len() < b.len() { a.len() } else { b.len() };
    while index < shorter {
        if a[index] < b[index] {
            return Ordering::Less;
        }
        if a[index] > b[index] {
            return Ordering::Greater;
        }
        index += 1;
    }
    if a.len() < b.len() {
        Ordering::Less
    } else if a.len() > b.len() {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}
