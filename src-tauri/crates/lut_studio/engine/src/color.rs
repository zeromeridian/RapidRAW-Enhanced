//! Colour conversions: display sRGB ↔ linear sRGB ↔ OKLab ↔ OKLCh.
//!
//! The sRGB transfer functions are extended to negative values by symmetry,
//! so out-of-range intermediate values survive a round trip (the chain only
//! clamps at the very end).

use std::sync::LazyLock;

pub type Rgb = [f64; 3];
pub type Mat3 = [[f64; 3]; 3];

/// Rec.709 / sRGB luma weights.
pub const LUMA_709: Rgb = [0.2126, 0.7152, 0.0722];

pub fn luma709(c: Rgb) -> f64 {
    LUMA_709[0] * c[0] + LUMA_709[1] * c[1] + LUMA_709[2] * c[2]
}

/// Clamp to 0–1, mapping NaN to 0 so a bad value can never reach a cube.
pub fn clamp01(v: f64) -> f64 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// Hermite smoothstep from 0 at `e0` to 1 at `e1`.
pub fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = clamp01((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

pub fn srgb_to_linear(v: f64) -> f64 {
    let a = v.abs();
    let l = if a <= 0.04045 {
        a / 12.92
    } else {
        ((a + 0.055) / 1.055).powf(2.4)
    };
    l.copysign(v)
}

pub fn linear_to_srgb(v: f64) -> f64 {
    let a = v.abs();
    let s = if a <= 0.0031308 {
        12.92 * a
    } else {
        1.055 * a.powf(1.0 / 2.4) - 0.055
    };
    s.copysign(v)
}

pub fn mul(m: &Mat3, v: Rgb) -> Rgb {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn invert(m: &Mat3) -> Mat3 {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let co = [
        [e * i - f * h, c * h - b * i, b * f - c * e],
        [f * g - d * i, a * i - c * g, c * d - a * f],
        [d * h - e * g, b * g - a * h, a * e - b * d],
    ];
    let det = a * co[0][0] + b * co[1][0] + c * co[2][0];
    co.map(|row| row.map(|x| x / det))
}

/// Linear sRGB → LMS, from Björn Ottosson's OKLab definition.
const RGB_TO_LMS: Mat3 = [
    [0.4122214708, 0.5363325363, 0.0514459929],
    [0.2119034982, 0.6806995451, 0.1073969566],
    [0.0883024619, 0.2817188376, 0.6299787005],
];
/// Cube-rooted LMS → OKLab.
const LMS_TO_LAB: Mat3 = [
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
];
// The inverses are computed from the forward matrices, not taken from the
// published (rounded) ones, so a round trip is exact to ~1e-15.
static LMS_TO_RGB: LazyLock<Mat3> = LazyLock::new(|| invert(&RGB_TO_LMS));
static LAB_TO_LMS: LazyLock<Mat3> = LazyLock::new(|| invert(&LMS_TO_LAB));

pub fn linear_to_oklab(rgb: Rgb) -> Rgb {
    mul(&LMS_TO_LAB, mul(&RGB_TO_LMS, rgb).map(f64::cbrt))
}

pub fn oklab_to_linear(lab: Rgb) -> Rgb {
    mul(&LMS_TO_RGB, mul(&LAB_TO_LMS, lab).map(|v| v * v * v))
}

pub fn srgb_to_oklab(rgb: Rgb) -> Rgb {
    linear_to_oklab(rgb.map(srgb_to_linear))
}

pub fn oklab_to_srgb(lab: Rgb) -> Rgb {
    oklab_to_linear(lab).map(linear_to_srgb)
}

/// OKLab → OKLCh: `[L, C, h]` with h in degrees, 0..360.
pub fn lab_to_lch([l, a, b]: Rgb) -> Rgb {
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    [l, a.hypot(b), h]
}

pub fn lch_to_lab([l, c, h]: Rgb) -> Rgb {
    let (s, co) = h.to_radians().sin_cos();
    [l, c * co, c * s]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Rgb, b: Rgb, tol: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
    }

    #[test]
    fn srgb_transfer_round_trips_including_negatives() {
        for i in -100..=200 {
            let v = i as f64 / 100.0;
            assert!((linear_to_srgb(srgb_to_linear(v)) - v).abs() < 1e-12, "{v}");
        }
        assert!((srgb_to_linear(0.5) - 0.214_041_140_5).abs() < 1e-9);
    }

    #[test]
    fn oklab_reference_values() {
        // White is L=1, a=b=0; black is 0.
        assert!(close(srgb_to_oklab([1.0; 3]), [1.0, 0.0, 0.0], 1e-6));
        assert!(close(srgb_to_oklab([0.0; 3]), [0.0; 3], 1e-12));
        // sRGB red, from Ottosson's reference implementation.
        assert!(close(
            srgb_to_oklab([1.0, 0.0, 0.0]),
            [0.627_955_4, 0.224_863_0, 0.125_846_3],
            1e-6
        ));
    }

    #[test]
    fn oklab_and_lch_round_trip() {
        for r in 0..=10 {
            for g in 0..=10 {
                for b in 0..=10 {
                    let c = [r as f64 / 10.0, g as f64 / 10.0, b as f64 / 10.0];
                    let lab = srgb_to_oklab(c);
                    assert!(close(oklab_to_srgb(lab), c, 1e-12), "{c:?}");
                    assert!(close(lch_to_lab(lab_to_lch(lab)), lab, 1e-12), "{c:?}");
                }
            }
        }
    }

    #[test]
    fn neutrals_have_no_chroma() {
        for i in 0..=20 {
            let v = i as f64 / 20.0;
            let [_, c, _] = lab_to_lch(srgb_to_oklab([v; 3]));
            assert!(c < 1e-6, "{v}: {c}");
        }
    }

    #[test]
    fn helpers() {
        assert_eq!(clamp01(f64::NAN), 0.0);
        assert_eq!(clamp01(-1.0), 0.0);
        assert_eq!(clamp01(2.0), 1.0);
        assert!((smoothstep(0.2, 0.4, 0.3) - 0.5).abs() < 1e-12);
        assert!((luma709([1.0; 3]) - 1.0).abs() < 1e-12);
        let m = [[2.0, 1.0, 0.0], [0.0, 1.0, 3.0], [1.0, 0.0, 1.0]];
        let id = mul(&invert(&m), mul(&m, [0.3, 0.5, 0.7]));
        assert!(close(id, [0.3, 0.5, 0.7], 1e-12));
    }
}
