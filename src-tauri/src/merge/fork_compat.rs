//! What upstream's `merge/` (`19c99d4c`) takes from modules ThisIsRAW does not have, mapped to
//! the fork (`PHOTO_MERGE_PLAN.md`, "Upstream at `19c99d4c`"): the colour helpers of
//! upstream's `render/color_space.rs` for the fork's working space, the export memory
//! estimate, and the unique output writer. The rest of `merge/` stays upstream's code, so later
//! upstream fixes apply by path.

use crate::memory_budget::image_pixel_count;
use glam::DMat3;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The fork's working space: linear RGB with sRGB primaries and a D65 white
/// (`image_processing::pipeline_rgb_to_xyz_matrix`); upstream's is Rec. 2020 since
/// `5705db6e`, which the fork never took.
#[derive(Clone, Copy)]
pub struct WorkingSpace;

pub const WORKING: WorkingSpace = WorkingSpace;

impl WorkingSpace {
    pub fn to_xyz(self) -> DMat3 {
        crate::image_processing::pipeline_rgb_to_xyz_matrix().as_dmat3()
    }
}

static WORKING_LUMA: LazyLock<[f32; 3]> =
    LazyLock::new(|| WORKING.to_xyz().row(1).as_vec3().to_array());

/// Relative luminance of a working-space pixel (Rec. 709 weights for the fork's primaries).
pub fn luminance(rgb: &[f32]) -> f32 {
    let [r, g, b] = *WORKING_LUMA;
    r * rgb[0] + g * rgb[1] + b * rgb[2]
}

const SRGB_POWER: f32 = 1.0 / 2.4;
const SRGB_OFFSET: f32 = 0.055;
const SRGB_SLOPE: f32 = 12.92;
const SRGB_CUTOFF: f32 = 0.0031308;

pub fn srgb_encode(linear: f32) -> f32 {
    if linear <= SRGB_CUTOFF {
        linear.max(0.0) * SRGB_SLOPE
    } else {
        (1.0 + SRGB_OFFSET) * linear.powf(SRGB_POWER) - SRGB_OFFSET
    }
}

pub fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= SRGB_CUTOFF * SRGB_SLOPE {
        encoded / SRGB_SLOPE
    } else {
        ((encoded + SRGB_OFFSET) / (1.0 + SRGB_OFFSET)).powf(1.0 / SRGB_POWER)
    }
}

const TRANSFER_STEPS: usize = 4095;

type TransferTable = [f32; TRANSFER_STEPS + 2];

/// The sRGB transfer curve through lookup tables within 0–1 and exactly outside, as
/// upstream's `SrgbTransfer`.
pub struct SrgbTransfer {
    decode: TransferTable,
    encode_from_sqrt: TransferTable,
}

fn transfer_table(curve: impl Fn(f32) -> f32) -> TransferTable {
    std::array::from_fn(|i| curve(i.min(TRANSFER_STEPS) as f32 / TRANSFER_STEPS as f32))
}

#[inline]
fn interpolate(table: &TransferTable, position: f32) -> f32 {
    let scaled = position * TRANSFER_STEPS as f32;
    let index = (scaled as usize).min(TRANSFER_STEPS);
    table[index] + (table[index + 1] - table[index]) * (scaled - index as f32)
}

impl SrgbTransfer {
    #[inline]
    pub fn decode(&self, c: f32) -> f32 {
        if (0.0..=1.0).contains(&c) {
            interpolate(&self.decode, c)
        } else {
            srgb_decode(c)
        }
    }

    #[inline]
    pub fn encode(&self, c: f32) -> f32 {
        if c > SRGB_CUTOFF && c <= 1.0 {
            interpolate(&self.encode_from_sqrt, c.sqrt())
        } else {
            srgb_encode(c)
        }
    }
}

pub fn srgb_transfer() -> &'static SrgbTransfer {
    static TRANSFER: LazyLock<SrgbTransfer> = LazyLock::new(|| SrgbTransfer {
        decode: transfer_table(srgb_decode),
        encode_from_sqrt: transfer_table(|root| srgb_encode(root * root)),
    });
    &TRANSFER
}

/// Memory one full-size source takes while it decodes and is held as float RGB, as upstream's
/// `estimate_export_memory` for a TIFF export without masks or upscaling.
pub fn estimate_source_memory(path: &str, is_raw: bool) -> u64 {
    const FALLBACK: u64 = 4 * 1024 * 1024 * 1024;
    image_pixel_count(Path::new(path), is_raw)
        .map_or(FALLBACK, |pixels| pixels * if is_raw { 48 } else { 40 })
}

/// Writes `contents` under the first free `<stem>.<extension>` in `dir`, as upstream's
/// `write_unique_output`, with the fork's naming (`file_management::unique_output_path`).
pub fn write_unique_output(
    dir: &Path,
    stem: &str,
    extension: &str,
    contents: &[u8],
) -> std::io::Result<PathBuf> {
    let path = crate::file_management::unique_output_path(dir, stem, extension);
    std::fs::write(&path, contents)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{WORKING, luminance, srgb_transfer};

    /// White has luminance 1 and the Rec. 709 weights; the tables follow the exact curve.
    #[test]
    fn colour_helpers_match_the_fork_s_working_space() {
        assert!((luminance(&[1.0, 1.0, 1.0]) - 1.0).abs() < 1e-5);
        assert!((luminance(&[0.0, 1.0, 0.0]) - 0.7152).abs() < 1e-3);
        let white = WORKING.to_xyz() * glam::DVec3::ONE;
        assert!((white.x - 0.9505).abs() < 1e-3 && (white.z - 1.089).abs() < 1e-3);
        let transfer = srgb_transfer();
        for v in [0.0f32, 0.002, 0.18, 0.5, 1.0, 2.0] {
            assert!((transfer.decode(transfer.encode(v)) - v).abs() < 1e-4 * v.max(1.0));
        }
        assert!((transfer.encode(0.18) - 0.4613).abs() < 1e-3);
    }
}
