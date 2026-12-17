//! The MapPolynomial curves in a linear DNG's `OpcodeList2`. Lightroom's JPEG XL DNGs
//! (panorama and HDR merges, for one) store gamma-encoded samples and give each channel a
//! polynomial back to linear light there; the rawler this fork uses applies them only to a
//! DNG's reduced-size proxies, so the full image came out too bright and pink (Plan item 52).
//! The DNG specification applies `OpcodeList2` to samples already scaled to 0–1 by the black
//! and white levels. Upstream's switch to `dnglab` (`7ab6241f`) applies every opcode and
//! replaces this.

use std::ops::Range;

use anyhow::{Result, anyhow};
use rawler::RawImageData;
use rawler::decoders::{Decoder, WellKnownIFD};
use rawler::formats::tiff::Value;
use rawler::rawimage::RawImage;
use rawler::tags::DngTag;
use rayon::prelude::*;

/// The DNG opcode ID of MapPolynomial.
const MAP_POLYNOMIAL: u32 = 8;

/// One MapPolynomial: the area, planes and pitches it covers and its coefficients, lowest
/// power first.
#[derive(Debug, PartialEq)]
struct MapPolynomial {
    rows: Range<usize>,
    columns: Range<usize>,
    planes: Range<usize>,
    row_pitch: usize,
    column_pitch: usize,
    coefficients: Vec<f64>,
}

impl MapPolynomial {
    fn map(&self, x: f32) -> f32 {
        let x = f64::from(x);
        self.coefficients
            .iter()
            .rev()
            .fold(0.0, |sum, c| sum * x + c) as f32
    }
}

/// The MapPolynomials of an opcode list, in order; other opcodes are skipped. Empty for a list
/// that ends early.
fn map_polynomials(list: &[u8]) -> Vec<MapPolynomial> {
    let u32_at = |at: usize| {
        list.get(at..at + 4)
            .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
    };
    let f64_at = |at: usize| {
        list.get(at..at + 8)
            .map(|b| f64::from_be_bytes(b.try_into().unwrap()))
    };
    let parse = || -> Option<Vec<MapPolynomial>> {
        let mut maps = Vec::new();
        let mut at = 4;
        for _ in 0..u32_at(0)? {
            let (id, size) = (u32_at(at)?, u32_at(at + 12)? as usize);
            let params = at + 16;
            at = params.checked_add(size)?;
            if id != MAP_POLYNOMIAL {
                log::debug!("DNG OpcodeList2: opcode {id} is not applied");
                continue;
            }
            let field = |i: usize| u32_at(params + 4 * i).map(|v| v as usize);
            let degree = field(8)?;
            maps.push(MapPolynomial {
                rows: field(0)?..field(2)?,
                columns: field(1)?..field(3)?,
                planes: field(4)?..field(4)? + field(5)?,
                row_pitch: field(6)?.max(1),
                column_pitch: field(7)?.max(1),
                coefficients: (0..=degree)
                    .map(|i| f64_at(params + 36 + 8 * i))
                    .collect::<Option<_>>()?,
            });
        }
        Some(maps)
    };
    parse().unwrap_or_else(|| {
        log::warn!("DNG OpcodeList2 is malformed and was not applied");
        Vec::new()
    })
}

/// Applies the MapPolynomials of a linear DNG's `OpcodeList2`, scaling its samples to 0–1
/// first; leaves a raw without them as it is.
pub fn apply_map_polynomials(raw_image: &mut RawImage, decoder: &dyn Decoder) -> Result<()> {
    let Ok(Some(ifd)) = decoder.ifd(WellKnownIFD::Raw) else {
        return Ok(());
    };
    let Some(entry) = ifd.get_entry(DngTag::OpcodeList2) else {
        return Ok(());
    };
    let (Value::Undefined(list) | Value::Byte(list)) = &entry.value else {
        return Ok(());
    };
    let maps = map_polynomials(list);
    if maps.is_empty() {
        return Ok(());
    }
    raw_image.apply_scaling()?;
    let (width, channels) = (raw_image.width, raw_image.cpp);
    let RawImageData::Float(samples) = &mut raw_image.data else {
        return Err(anyhow!("Scaled DNG samples are not floating point"));
    };
    for map in &maps {
        apply(map, samples, width, channels);
    }
    Ok(())
}

fn apply(map: &MapPolynomial, samples: &mut [f32], width: usize, channels: usize) {
    let columns = map.columns.start..map.columns.end.min(width);
    let planes = map.planes.start..map.planes.end.min(channels);
    samples
        .par_chunks_exact_mut(width * channels)
        .enumerate()
        .filter(|(row, _)| {
            map.rows.contains(row) && (row - map.rows.start).is_multiple_of(map.row_pitch)
        })
        .for_each(|(_, row)| {
            for column in columns.clone().step_by(map.column_pitch) {
                for plane in planes.clone() {
                    let sample = &mut row[column * channels + plane];
                    *sample = map.map(*sample);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opcode(id: u32, params: &[u8]) -> Vec<u8> {
        let mut bytes: Vec<u8> = [id, 0x0103_0000, 0, params.len() as u32]
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        bytes.extend_from_slice(params);
        bytes
    }

    fn map_polynomial(fields: [u32; 8], coefficients: &[f64]) -> Vec<u8> {
        let mut params: Vec<u8> = fields
            .iter()
            .chain(&[coefficients.len() as u32 - 1])
            .flat_map(|v| v.to_be_bytes())
            .collect();
        params.extend(coefficients.iter().flat_map(|c| c.to_be_bytes()));
        opcode(MAP_POLYNOMIAL, &params)
    }

    fn list(opcodes: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = (opcodes.len() as u32).to_be_bytes().to_vec();
        opcodes.iter().for_each(|o| bytes.extend_from_slice(o));
        bytes
    }

    #[test]
    fn reads_map_polynomials_and_skips_other_opcodes() {
        let bytes = list(&[
            opcode(9, &[1, 2, 3]),
            map_polynomial([0, 1, 4, 5, 2, 1, 1, 2], &[0.5, 0.25, 0.0, 0.125]),
        ]);
        assert_eq!(
            map_polynomials(&bytes),
            [MapPolynomial {
                rows: 0..4,
                columns: 1..5,
                planes: 2..3,
                row_pitch: 1,
                column_pitch: 2,
                coefficients: vec![0.5, 0.25, 0.0, 0.125],
            }]
        );
    }

    #[test]
    fn a_list_that_ends_early_gives_nothing() {
        let bytes = list(&[map_polynomial([0, 0, 1, 1, 0, 1, 1, 1], &[0.0, 1.0])]);
        assert!(map_polynomials(&bytes[..bytes.len() - 1]).is_empty());
        assert!(map_polynomials(&[]).is_empty());
    }

    #[test]
    fn maps_each_plane_within_its_area_and_pitch() {
        // Two rows of three RGB pixels; plane 1 (green) of rows 0–1, every second column.
        let bytes = list(&[map_polynomial(
            [0, 0, 2, 3, 1, 1, 1, 2],
            &[0.0, 0.5, 0.0, 0.25],
        )]);
        let [map] = map_polynomials(&bytes).try_into().unwrap();
        let mut samples = vec![1.0; 18];
        apply(&map, &mut samples, 3, 3);
        let mapped: Vec<usize> = (0..18).filter(|&i| samples[i] != 1.0).collect();
        assert_eq!(mapped, [1, 7, 10, 16]);
        assert_eq!(samples[1], 0.75);
    }

    /// The owner's Lightroom Classic panorama (`images/`, HANDOFF.md): a JPEG XL linear DNG
    /// whose curves bring full scale down to 0.228 (red), 0.432 (green) and 0.302 (blue), the
    /// sums of their coefficients, which its clipped highlights reach. Unmapped, it rendered
    /// pink and far too bright (Plan item 52).
    #[test]
    #[ignore = "needs the owner's panorama DNG in images/"]
    fn lightroom_panorama_is_mapped_to_linear_light() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../images/250823-0176-R7-RAW-Pano.dng");
        let bytes = std::fs::read(path).unwrap();
        let source = rawler::rawsource::RawSource::new_from_slice(&bytes);
        let decoder = rawler::get_decoder(&source).unwrap();
        let mut raw_image = decoder
            .raw_image(&source, &Default::default(), false)
            .unwrap();
        apply_map_polynomials(&mut raw_image, decoder.as_ref()).unwrap();
        let RawImageData::Float(samples) = &raw_image.data else {
            panic!("not scaled");
        };
        let highest: Vec<f32> = (0..3)
            .map(|c| {
                samples
                    .iter()
                    .skip(c)
                    .step_by(3)
                    .fold(0.0f32, |a, &b| a.max(b))
            })
            .collect();
        let full_scale = [0.2276, 0.4316, 0.3025];
        assert!(
            highest
                .iter()
                .zip(full_scale)
                .all(|(h, f)| (h - f).abs() < 1e-3),
            "{highest:?}"
        );
    }
}
