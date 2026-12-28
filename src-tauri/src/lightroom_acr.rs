//! Lightroom Classic's AI mask bitmaps, stored beside the photo in a `.acr` sidecar (Plan item
//! 162, owner decision 1; format read from the owner's corpus, `LIGHTROOM_MASKS_PLAN.md`).
//!
//! The file starts with `ACR\0`, a version, the RAW kind (`CR3\0`) and an entry count. Each
//! 32-byte entry holds a flag, the 16-byte `crs:MaskDigest` of the mask it stores, the data's
//! size and its offset. A mask's data is a 16-byte header (kind 2) and an 8-bit grey TIFF whose
//! tiles are compressed with JPEG XL, as in DNG 1.7; it covers the box at the mask's
//! `crs:Origin` in its `crs:FullMaskSize`, in the photo as the sensor holds it.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use image::GrayImage;
use jxl_oxide::JxlImage;
use rawler::formats::tiff::reader::TiffReader;
use rawler::formats::tiff::{GenericTiffReader, IFD};
use rawler::tags::TiffCommonTag;
use rayon::prelude::*;

/// TIFF Compression of JPEG XL (DNG 1.7).
const COMPRESSION_JPEG_XL: u32 = 52546;
const MAGIC: &[u8; 4] = b"ACR\0";
const HEADER_LEN: usize = 16;
const ENTRY_LEN: usize = 32;
/// The header before each stored item's data.
const ITEM_HEADER_LEN: usize = 16;
/// The kind of a stored item that is a mask bitmap; other kinds are skipped.
const MASK_KIND: u32 = 2;

/// A `.acr` sidecar, its masks found by their digest.
pub(crate) struct AcrMasks {
    bytes: Vec<u8>,
    /// Each mask's data: offset and length in `bytes`.
    entries: HashMap<String, (usize, usize)>,
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    let slice = bytes
        .get(at..at + 4)
        .context("The .acr file is shorter than its table")?;
    Ok(u32::from_le_bytes(slice.try_into().expect("four bytes")))
}

impl AcrMasks {
    /// The sidecar at `path`, `None` when there is none.
    pub(crate) fn read(path: &Path) -> Result<Option<Self>> {
        match std::fs::read(path) {
            Ok(bytes) => Self::parse(bytes).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(anyhow!("Could not read {}: {error}", path.display())),
        }
    }

    fn parse(bytes: Vec<u8>) -> Result<Self> {
        ensure!(bytes.starts_with(MAGIC), "Not a Lightroom .acr file");
        let count = u32_at(&bytes, 12)? as usize;
        let mut entries = HashMap::with_capacity(count);
        for index in 0..count {
            let at = HEADER_LEN + index * ENTRY_LEN;
            let digest: String = bytes
                .get(at + 4..at + 20)
                .context("The .acr file is shorter than its table")?
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect();
            let length = u32_at(&bytes, at + 20)? as usize;
            let offset = u32_at(&bytes, at + 28)? as usize;
            ensure!(
                offset
                    .checked_add(length)
                    .is_some_and(|end| end <= bytes.len()),
                "A .acr entry lies outside the file"
            );
            entries.insert(digest, (offset, length));
        }
        Ok(Self { bytes, entries })
    }

    /// Whether the sidecar stores the mask with this `crs:MaskDigest`.
    pub(crate) fn has(&self, digest: &str) -> bool {
        self.entries.contains_key(&digest.to_ascii_uppercase())
    }

    /// The bitmap of the mask with this `crs:MaskDigest`, `None` when the sidecar has none.
    pub(crate) fn mask(&self, digest: &str) -> Result<Option<GrayImage>> {
        let Some(&(offset, length)) = self.entries.get(&digest.to_ascii_uppercase()) else {
            return Ok(None);
        };
        let item = &self.bytes[offset..offset + length];
        if u32_at(item, 0)? != MASK_KIND {
            return Ok(None);
        }
        decode_mask(
            item.get(ITEM_HEADER_LEN..)
                .context("A .acr mask has no data")?,
        )
        .map(Some)
    }
}

/// An 8-bit grey TIFF with JPEG XL tiles.
fn decode_mask(tiff: &[u8]) -> Result<GrayImage> {
    let reader = GenericTiffReader::new_with_buffer(tiff, 0, 0, Some(1))
        .map_err(|error| anyhow!("Could not read a .acr mask: {error}"))?;
    let ifd = reader.root_ifd();
    let tag = |tag| ifd.get_entry(tag).map(|entry| entry.force_u32(0));
    ensure!(
        tag(TiffCommonTag::Compression) == Some(COMPRESSION_JPEG_XL)
            && tag(TiffCommonTag::BitsPerSample) == Some(8)
            && tag(TiffCommonTag::SamplesPerPixel).unwrap_or(1) == 1,
        "A .acr mask is not an 8-bit grey JPEG XL image"
    );
    let width = tag(TiffCommonTag::ImageWidth).context("A .acr mask has no width")?;
    let height = tag(TiffCommonTag::ImageLength).context("A .acr mask has no height")?;
    let samples = decode_tiles(ifd, tiff, width as usize, height as usize)?;
    let bytes = samples
        .iter()
        .map(|sample| (sample * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    GrayImage::from_raw(width, height, bytes).context("A .acr mask has the wrong size")
}

/// The samples of a tiled grey image, cropped to `width` × `height`. Each row of tiles is
/// decoded in parallel into its own band of the result.
fn decode_tiles(ifd: &IFD, tiff: &[u8], width: usize, height: usize) -> Result<Vec<f32>> {
    let entry = |tag: TiffCommonTag| {
        ifd.get_entry(tag)
            .with_context(|| format!("A .acr mask has no {tag:?}"))
    };
    let tile_width = entry(TiffCommonTag::TileWidth)?.force_usize(0);
    let tile_height = entry(TiffCommonTag::TileLength)?.force_usize(0);
    let offsets = entry(TiffCommonTag::TileOffsets)?;
    let lengths = entry(TiffCommonTag::TileByteCounts)?;
    ensure!(
        tile_width > 0 && tile_height > 0,
        "A .acr mask has empty tiles"
    );
    let across = width.div_ceil(tile_width);
    ensure!(
        offsets.count() as usize >= across * height.div_ceil(tile_height),
        "A .acr mask lists too few tiles"
    );

    let mut samples = vec![0.0; width * height];
    samples
        .par_chunks_mut(width * tile_height)
        .enumerate()
        .try_for_each(|(tile_row, band)| -> Result<()> {
            let band_rows = band.len() / width;
            for tile_column in 0..across {
                let index = tile_row * across + tile_column;
                let start = offsets.force_usize(index);
                let bytes = tiff
                    .get(start..start + lengths.force_usize(index))
                    .context("A .acr mask tile lies outside the file")?;
                let (tile, rendered_width) = decode_tile(bytes)?;
                let left = tile_column * tile_width;
                let copied = rendered_width.min(width - left);
                for (y, tile_line) in tile
                    .chunks_exact(rendered_width)
                    .take(band_rows)
                    .enumerate()
                {
                    let at = y * width + left;
                    band[at..at + copied].copy_from_slice(&tile_line[..copied]);
                }
            }
            Ok(())
        })?;
    Ok(samples)
}

/// One tile's samples (0–1) and its width.
fn decode_tile(bytes: &[u8]) -> Result<(Vec<f32>, usize)> {
    let image = JxlImage::builder()
        .read(bytes)
        .map_err(|error| anyhow!("Failed to read a JPEG XL tile: {error}"))?;
    let frame = image
        .render_frame(0)
        .map_err(|error| anyhow!("Failed to render a JPEG XL tile: {error}"))?;
    let mut stream = frame.stream_no_alpha();
    ensure!(stream.channels() == 1, "A .acr mask tile is not grey");
    let width = stream.width() as usize;
    let mut samples = vec![0.0; width * stream.height() as usize];
    stream.write_to_buffer(&mut samples);
    Ok((samples, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(digest: [u8; 16], length: u32, offset: u32) -> Vec<u8> {
        let mut bytes = vec![0; 4];
        bytes.extend(digest);
        bytes.extend(length.to_le_bytes());
        bytes.extend([0; 4]);
        bytes.extend(offset.to_le_bytes());
        bytes
    }

    #[test]
    fn entries_are_found_by_digest_and_other_kinds_skipped() {
        let mut bytes = b"ACR\0".to_vec();
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(b"CR3\0");
        bytes.extend(1u32.to_le_bytes());
        let offset = (HEADER_LEN + ENTRY_LEN) as u32;
        bytes.extend(entry([0xAB; 16], 16, offset));
        // An item of kind 5 (not a mask) and no data.
        bytes.extend(5u32.to_le_bytes());
        bytes.extend([0; 12]);
        let acr = AcrMasks::parse(bytes).unwrap();
        let digest = "AB".repeat(16);
        assert!(acr.has(&digest) && acr.has(&digest.to_lowercase()));
        assert!(acr.mask(&digest).unwrap().is_none());
        assert!(!acr.has(&"CD".repeat(16)));
    }

    #[test]
    fn a_table_past_the_end_is_refused() {
        let mut bytes = b"ACR\0".to_vec();
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(b"CR3\0");
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(entry([1; 16], 1000, 48));
        assert!(AcrMasks::parse(bytes).is_err());
        assert!(AcrMasks::parse(b"NOPE".to_vec()).is_err());
    }

    /// The owner's corpus: `260131`'s two Object masks, `260117`'s two-tile Snow mask.
    #[test]
    #[ignore = "needs the owner's corpus in images/lrc-corpus"]
    fn corpus_masks_decode() {
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../images/lrc-corpus");
        let acr = AcrMasks::read(&corpus.join("260131-1065-R7-RAW.acr"))
            .unwrap()
            .unwrap();
        let object = acr
            .mask("5F534E4BFAC90218B81772DA066EE61B")
            .unwrap()
            .unwrap();
        assert_eq!(object.dimensions(), (902, 1483));
        // The board is selected in the middle, the wall outside it is not.
        assert!(object.get_pixel(450, 300)[0] > 250);
        assert!(object.get_pixel(5, 5)[0] < 5);
        let acr = AcrMasks::read(&corpus.join("260117-0565-R7-RAW.acr"))
            .unwrap()
            .unwrap();
        let snow = acr
            .mask("1F047D7D99563AF300E5E8A21BB93DC7")
            .unwrap()
            .unwrap();
        assert_eq!(snow.dimensions(), (2880, 1922));
    }
}
