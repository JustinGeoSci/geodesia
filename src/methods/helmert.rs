// src/methods/helmert.rs

//! The Helmert kernels, geocentric translations and the 7-parameter
//! transformation under both registered conventions, with the exact
//! inverse of the forward system.

// ===========================================================================
// Helmert transformations, geocentric domain (EPSG:1031, 1033, 1032).
//
// Formulas as the registry states them (transcribed from EPSG Guidance
// Note 7-2; registry renderings verified):
//
// Geocentric translations (1031):
//   Xt = Xs + tX;  Yt = Ys + tY;  Zt = Zs + tZ
//
// Position Vector transformation (1033), M = 1 + dS:
//   (Xt)       (  1   -rZ  +rY) (Xs)   (tX)
//   (Yt) = M * ( +rZ   1   -rX) (Ys) + (tY)
//   (Zt)       ( -rY  +rX   1 ) (Zs)   (tZ)
//
// Coordinate Frame rotation (1032), same translations and scale, the
// rotation signs transposed:
//   (Xt)       (  1   +rZ  -rY) (Xs)   (tX)
//   (Yt) = M * ( -rZ   1   +rX) (Ys) + (tY)
//   (Zt)       ( +rY  -rX   1 ) (Zs)   (tZ)
//
// The same rotation that is positive under one convention is negative
// under the other; the convention is therefore the method identity, never
// a parameter. Rotations arrive in arc seconds and convert by the exact
// definition 1 arcsec = pi / 648000 rad; the scale difference arrives in
// parts per million, M = 1 + dS * 1e-6.
//
// # The inverse is the exact solve of the forward system
//
// The forward map is Xt = M R Xs + t with M = 1 + dS and R = I + K,
// where K is the skew matrix of the rotation vector r (in radians, with
// the convention's signs applied). The inverse recovers
//
//   Xs = R^-1 (Xt - t) / M
//
// and R^-1 has a closed form: for any skew matrix K of a vector r,
//
//   (I + K)^-1 = (I - K + r r^T) / (1 + |r|^2)
//
// verified by multiplying out, using K r = r x r = 0 and
// K^2 = r r^T - |r|^2 I:
//
//   (I + K)(I - K + r r^T) = I - K^2 + K r r^T + r r^T
//                          = I + |r|^2 I - r r^T + 0 + r r^T
//                          = (1 + |r|^2) I.
//
// The operation sequence is fixed, deterministic, and non-iterative,
// and forward-then-inverse reproduces the input to machine precision
// (the round-trip tests assert this for every variant) (D42).
//
// # Why sign-reversal is not the inverse here
//
// The registry's reversal note (negate every parameter, apply the same
// formula) is a *permission*, "within the accuracy of the
// transformation", not a definition of the inverse. For the 3-parameter
// method sign-reversal is exact and is what `reversed()` does. For the
// 7-parameter methods it leaves a residual, because the linearized
// rotation matrices do not multiply to identity. Writing W for the skew
// matrix of the reversal's rotations, s for the scale difference as a
// fraction, X for the point and t for the translations, the
// forward-then-sign-reversed round trip gives
//
//   X'' - X = -(W^2 + s^2 (I - W^2)) X - (s I + W - s W) t
//
// bounded by
//
//   |X'' - X| <= (2 r^2 + s^2) |X| + (r + s + s r) |t|.
//
// The t-term is first order in rotation and scale. Under translations of
// several hundred meters and a scale difference near 20 ppm it reaches
// centimeters, well beyond a millimeter-level round-trip tolerance. The
// sign-reversed form is kept only as test material.
// ===========================================================================

use crate::method::{GeocentricTranslationsParams, HelmertSevenParams};

/// Radians per arc second, by the exact definition of the arc second.
const RADIANS_PER_ARCSEC: f64 = core::f64::consts::PI / 648_000.0;

/// Geocentric translations (EPSG:1031), which are addition and nothing
/// else.
pub(crate) fn apply_translations(params: &GeocentricTranslationsParams, p: [f64; 3]) -> [f64; 3] {
    let [tx, ty, tz] = params.translations_m();
    [p[0] + tx, p[1] + ty, p[2] + tz]
}

/// Position Vector transformation (EPSG:1033).
pub(crate) fn apply_position_vector(params: &HelmertSevenParams, p: [f64; 3]) -> [f64; 3] {
    apply_seven(params, p, Convention::PositionVector)
}

/// Coordinate Frame rotation (EPSG:1032).
pub(crate) fn apply_coordinate_frame(params: &HelmertSevenParams, p: [f64; 3]) -> [f64; 3] {
    apply_seven(params, p, Convention::CoordinateFrame)
}

#[derive(Clone, Copy)]
enum Convention {
    PositionVector,
    CoordinateFrame,
}

fn apply_seven(params: &HelmertSevenParams, point: [f64; 3], convention: Convention) -> [f64; 3] {
    let [tx, ty, tz] = params.translations_m();
    let [rx, ry, rz] = params
        .rotations_arcsec()
        .map(|arcsec| arcsec * RADIANS_PER_ARCSEC);
    // The Coordinate Frame rotation is the Position Vector formula with
    // the rotation signs transposed; negating the angles here keeps one
    // matrix expression and zero duplicated sign conventions.
    let (rx, ry, rz) = match convention {
        Convention::PositionVector => (rx, ry, rz),
        Convention::CoordinateFrame => (-rx, -ry, -rz),
    };
    let scale = 1.0 + params.scale_ppm() * 1.0e-6;
    if params.is_reverse() {
        // The exact solve of the forward system (header). It undoes the
        // translation and scale, then applies R^-1 by its closed form.
        let scaled = [
            (point[0] - tx) / scale,
            (point[1] - ty) / scale,
            (point[2] - tz) / scale,
        ];
        let dot = rx * scaled[0] + ry * scaled[1] + rz * scaled[2];
        let det = 1.0 + rx * rx + ry * ry + rz * rz;
        return [
            (scaled[0] + rz * scaled[1] - ry * scaled[2] + rx * dot) / det,
            (-rz * scaled[0] + scaled[1] + rx * scaled[2] + ry * dot) / det,
            (ry * scaled[0] - rx * scaled[1] + scaled[2] + rz * dot) / det,
        ];
    }
    let [px, py, pz] = point;
    [
        scale * (px - rz * py + ry * pz) + tx,
        scale * (rz * px + py - rx * pz) + ty,
        scale * (-ry * px + rx * py + pz) + tz,
    ]
}
