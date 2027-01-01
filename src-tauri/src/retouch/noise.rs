/// One step of SplitMix64: a well-mixed number for any `z`, the same on every device.
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Standard normal noise that depends only on the position.
pub fn gaussian_noise(x: u32, y: u32) -> f32 {
    let a = mix64(((y as u64) << 32) | x as u64);
    let b = mix64(a);
    let u1 = ((a >> 40) as f32 + 1.0) / (1u32 << 24) as f32;
    let u2 = (b >> 40) as f32 / (1u32 << 24) as f32;
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}

#[cfg(test)]
mod tests {
    use super::gaussian_noise;

    #[test]
    fn noise_has_zero_mean_and_unit_variance() {
        let values: Vec<f32> = (0..96 * 96).map(|i| gaussian_noise(i, 3)).collect();
        let count = values.len() as f32;
        let mean = values.iter().sum::<f32>() / count;
        let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count;
        assert!(mean.abs() < 0.05, "{mean}");
        assert!((variance - 1.0).abs() < 0.05, "{variance}");
    }
}
