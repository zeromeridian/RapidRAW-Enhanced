//! Colour the UI draws but must not compute itself (AGENTS.md rule 2): the
//! shape of a tone curve and the hue ring of the colour wheels.

use crate::color::{Rgb, clamp01, lch_to_lab, oklab_to_srgb};
use crate::curve::MonotoneCurve;

/// `n` evenly spaced samples (x = 0..1) of the monotone curve through
/// `points` (0..255), for drawing a curve editor.
pub fn curve_samples(points: &[[f64; 2]], n: usize) -> Result<Vec<f64>, String> {
    let curve = MonotoneCurve::new(points)?;
    let n = n.max(2);
    Ok((0..n)
        .map(|i| curve.eval(i as f64 / (n - 1) as f64))
        .collect())
}

/// Display sRGB colours around the wheels' hue ring: OKLCh hue
/// `i × 360 / n` degrees at a moderate lightness and chroma, clipped to the
/// sRGB gamut. Hue 0 is the +a axis, as the grade layer's wheel hue.
pub fn wheel_ring(n: usize) -> Vec<Rgb> {
    (0..n)
        .map(|i| {
            let h = i as f64 * 360.0 / n as f64;
            oklab_to_srgb(lch_to_lab([0.72, 0.13, h])).map(clamp01)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_curve_samples_are_linear() {
        let s = curve_samples(&[[0.0, 0.0], [255.0, 255.0]], 5).unwrap();
        assert_eq!(s.len(), 5);
        for (i, v) in s.iter().enumerate() {
            assert!((v - i as f64 / 4.0).abs() < 1e-12);
        }
        assert!(curve_samples(&[[0.0, 0.0]], 5).is_err());
    }

    #[test]
    fn wheel_ring_is_in_gamut_and_starts_reddish() {
        let ring = wheel_ring(12);
        assert_eq!(ring.len(), 12);
        assert!(ring.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
        // OKLCh hue 0 is pinkish red: red > blue > green.
        let [r, g, b] = ring[0];
        assert!(r > b && b > g, "{:?}", ring[0]);
    }
}
