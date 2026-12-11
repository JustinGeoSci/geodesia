// src/extent.rs

//! Area-of-use extents.
//!
//! An [`Extent`] is a spatial extent of a stated kind. The kind provided is
//! the geographic bounding box, which is what registries actually publish.
//! Boxes that cross the antimeridian (west > east, as the Aleutian
//! Islands' do) are first-class.
//!
//! Containment answers carry a deliberate asymmetry. A point outside the
//! box is definitely outside the area of use, safe grounds for a loud
//! refusal; a point inside the box may still be outside the true area,
//! because the box is only the area's bounding rectangle.
//! [`Containment::WithinBoundingBox`] therefore never strengthens an
//! accuracy claim; only [`Containment::Outside`] is definitive.

use crate::error::ConstructionError;

// ===========================================================================
// Containment
// ===========================================================================

/// The answer to "is this point within this extent?".
///
/// Non-exhaustive: richer answers may be added (polygon containment,
/// say). Treat an unrecognized variant as containment not
/// established, never as grounds to strengthen an accuracy claim.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Containment {
    /// Definitely outside the area of use, because the point is outside
    /// its bounding extent. Safe grounds for a loud refusal.
    Outside,
    /// Inside the bounding box, which bounds the area of use but is not
    /// the area itself, so the point may still be outside the true area.
    /// This answer may inform ranking; it never strengthens an accuracy
    /// claim beyond what the catalog states.
    WithinBoundingBox,
}

// ===========================================================================
// GeographicBbox
// ===========================================================================

/// A geographic bounding box in degrees, antimeridian-aware.
///
/// `west > east` means the box crosses the antimeridian. It covers the
/// longitudes from `west` eastward across ±180° to `east`.
#[derive(Clone, Debug)]
pub struct GeographicBbox {
    west: f64,
    south: f64,
    east: f64,
    north: f64,
}

impl GeographicBbox {
    /// Builds a bounding box from its edges in degrees.
    ///
    /// Longitudes must lie in `[-180, 180]`; latitudes in `[-90, 90]` with
    /// `south <= north`. `west > east` is valid and means the box crosses
    /// the antimeridian.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when any edge is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when an edge lies outside
    ///   its domain or `south > north` (the `field` text names the
    ///   violated bound).
    pub fn new(
        west_deg: f64,
        south_deg: f64,
        east_deg: f64,
        north_deg: f64,
    ) -> Result<Self, ConstructionError> {
        match validate_bbox(west_deg, south_deg, east_deg, north_deg) {
            Ok(()) => Ok(Self {
                west: west_deg,
                south: south_deg,
                east: east_deg,
                north: north_deg,
            }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`GeographicBbox::new`]: the same
    /// validator, panicking on a rule violation so that, inside a `const`
    /// evaluation, an invalid entry is a compile error. Reachable only
    /// through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(
        west_deg: f64,
        south_deg: f64,
        east_deg: f64,
        north_deg: f64,
    ) -> Self {
        match validate_bbox(west_deg, south_deg, east_deg, north_deg) {
            Ok(()) => Self {
                west: west_deg,
                south: south_deg,
                east: east_deg,
                north: north_deg,
            },
            Err(_) => panic!("invalid core catalog entry: GeographicBbox"),
        }
    }

    /// West edge, degrees.
    #[must_use]
    pub fn west_deg(&self) -> f64 {
        self.west
    }

    /// South edge, degrees.
    #[must_use]
    pub fn south_deg(&self) -> f64 {
        self.south
    }

    /// East edge, degrees.
    #[must_use]
    pub fn east_deg(&self) -> f64 {
        self.east
    }

    /// North edge, degrees.
    #[must_use]
    pub fn north_deg(&self) -> f64 {
        self.north
    }

    /// Whether the box crosses the antimeridian (`west > east`).
    #[must_use]
    pub fn crosses_antimeridian(&self) -> bool {
        self.west > self.east
    }

    /// Tests a point (degrees) against the box.
    ///
    /// All four edges are inclusive (the box is closed). A point on an
    /// edge is within the bounding box, since registry boxes bound their
    /// areas and the area may touch its bound.
    ///
    /// The input longitude is first wrapped onto [-180°, 180°) by whole
    /// turns (so 190° tests as -170°), and ±180° are treated as the same
    /// meridian. A point at longitude 180° is within a box whose east edge
    /// is 180° and within one whose west edge is -180°. Latitude is not
    /// wrapped, so any finite latitude outside [-90°, 90°] is outside
    /// every box by ordinary comparison.
    ///
    /// The computation is comparisons plus the longitude wrap; no other
    /// arithmetic touches the coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] when either
    /// coordinate is NaN or infinite. A non-finite query is invalid data,
    /// and answering `Outside` for it would dress garbage up as a
    /// characterized answer.
    pub fn contains(
        &self,
        longitude_deg: f64,
        latitude_deg: f64,
    ) -> Result<Containment, ConstructionError> {
        if !longitude_deg.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "query longitude",
            });
        }
        if !latitude_deg.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "query latitude",
            });
        }
        if latitude_deg < self.south || latitude_deg > self.north {
            return Ok(Containment::Outside);
        }
        let wrapped = wrap_longitude(longitude_deg);
        // ±180° name the same meridian, so a query that wraps onto -180°
        // must also match boxes expressed with a +180° edge. The comparison
        // with -180.0 is deliberately exact, since wrap_longitude returns
        // the exact value -180.0 for every longitude that names that
        // meridian.
        #[allow(clippy::float_cmp)]
        let on_antimeridian = wrapped == -180.0;
        let inside =
            self.longitude_in_range(wrapped) || (on_antimeridian && self.longitude_in_range(180.0));
        Ok(if inside {
            Containment::WithinBoundingBox
        } else {
            Containment::Outside
        })
    }

    fn longitude_in_range(&self, longitude_deg: f64) -> bool {
        if self.crosses_antimeridian() {
            longitude_deg >= self.west || longitude_deg <= self.east
        } else {
            longitude_deg >= self.west && longitude_deg <= self.east
        }
    }
}

/// Wraps a finite longitude onto [-180, 180) by whole turns of 360°.
/// `rem_euclid` yields [0, 360), so the shifted result is exact up to the
/// one addition and one subtraction, which are exact for |longitude| small
/// enough to be a plausible coordinate and merely rounded otherwise.
fn wrap_longitude(longitude_deg: f64) -> f64 {
    crate::math::exact::rem_euclid(longitude_deg + 180.0, 360.0) - 180.0
}

/// The shared bbox validator; one `const fn` for both construction paths.
const fn validate_bbox(
    west_deg: f64,
    south_deg: f64,
    east_deg: f64,
    north_deg: f64,
) -> Result<(), ConstructionError> {
    if let Err(error) = check_range(
        west_deg,
        "west longitude",
        "west longitude (within [-180, 180] required)",
        180.0,
    ) {
        return Err(error);
    }
    if let Err(error) = check_range(
        east_deg,
        "east longitude",
        "east longitude (within [-180, 180] required)",
        180.0,
    ) {
        return Err(error);
    }
    if let Err(error) = check_range(
        south_deg,
        "south latitude",
        "south latitude (within [-90, 90] required)",
        90.0,
    ) {
        return Err(error);
    }
    if let Err(error) = check_range(
        north_deg,
        "north latitude",
        "north latitude (within [-90, 90] required)",
        90.0,
    ) {
        return Err(error);
    }
    if south_deg > north_deg {
        return Err(ConstructionError::NonPositiveValue {
            field: "north minus south latitude (south <= north required)",
        });
    }
    Ok(())
}

/// Shared by the runtime constructor and the compile-time twin; `const`
/// so the two paths cannot drift.
const fn check_range(
    value: f64,
    field: &'static str,
    domain_field: &'static str,
    bound: f64,
) -> Result<(), ConstructionError> {
    if !value.is_finite() {
        return Err(ConstructionError::NonFiniteValue { field });
    }
    if value < -bound || value > bound {
        return Err(ConstructionError::NonPositiveValue {
            field: domain_field, // domain violation; the text names the bound
        });
    }
    Ok(())
}

// ===========================================================================
// Extent
// ===========================================================================

/// A spatial extent, the area-of-use slot of a CRS.
///
/// Non-exhaustive: a new kind (polygons, say) may be added without a
/// semantic break. Treat an unrecognized variant as an extent you cannot
/// evaluate, with containment not established.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Extent {
    /// A geographic bounding box.
    BoundingBox(GeographicBbox),
    /// Several geographic bounding boxes, one per registry usage, in
    /// registry order (D85). A point is inside when any box contains
    /// it, so a point outside every box is definitely outside (D6). A
    /// single usage stays [`Extent::BoundingBox`]; this variant is meant
    /// to hold at least two boxes, and an empty list contains nothing.
    Boxes(alloc::vec::Vec<GeographicBbox>),
}

impl Extent {
    /// Tests a point (degrees) against the extent. Semantics and errors
    /// are those of [`GeographicBbox::contains`] for the bounding-box
    /// kind; the multi-box kind is inside when any box contains the
    /// point.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] when either
    /// coordinate is NaN or infinite.
    pub fn contains(
        &self,
        longitude_deg: f64,
        latitude_deg: f64,
    ) -> Result<Containment, ConstructionError> {
        match self {
            Extent::BoundingBox(bbox) => bbox.contains(longitude_deg, latitude_deg),
            Extent::Boxes(boxes) => {
                for bbox in boxes {
                    if matches!(
                        bbox.contains(longitude_deg, latitude_deg)?,
                        Containment::WithinBoundingBox
                    ) {
                        return Ok(Containment::WithinBoundingBox);
                    }
                }
                Ok(Containment::Outside)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::wrap_longitude;

    // Exact comparisons are intentional here, since the wrap is defined in
    // exact f64 arithmetic for these inputs.
    #[allow(clippy::float_cmp)]
    #[test]
    fn wrap_longitude_is_the_identity_in_range_and_wraps_whole_turns() {
        assert_eq!(wrap_longitude(0.0), 0.0);
        assert_eq!(wrap_longitude(-180.0), -180.0);
        assert_eq!(wrap_longitude(180.0), -180.0);
        assert_eq!(wrap_longitude(179.5), 179.5);
        assert_eq!(wrap_longitude(190.0), -170.0);
        assert_eq!(wrap_longitude(-190.0), 170.0);
        assert_eq!(wrap_longitude(360.0), 0.0);
        assert_eq!(wrap_longitude(540.0), -180.0);
    }
}
