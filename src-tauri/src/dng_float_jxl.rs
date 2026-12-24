//! Floating-point DNGs compressed with JPEG XL, like Lightroom Classic's HDR merges, which the
//! rawler this fork uses cannot decode (it reads JPEG XL only into integers). Their tiles are
//! decoded here with jxl-oxide as upstream `dnglab` does (`decompressors/jpegxl.rs` at
//! `e3f7cded`), into floats on the scale of the DNG's WhiteLevel; rawler reads the rest of the
//! file. Upstream's switch to `dnglab` (`7ab6241f`) replaces this.

use anyhow::{Context, Result, anyhow, ensure};
use glam::Vec3;
use jxl_oxide::color::{ColourEncoding, ColourSpace, Primaries, TransferFunction, WhitePoint};
use jxl_oxide::image::BitDepth;
use jxl_oxide::{EnumColourEncoding, JxlImage, RenderingIntent};
use rawler::RawImageData;
use rawler::decoders::{Decoder, RawDecodeParams, WellKnownIFD};
use rawler::formats::tiff::IFD;
use rawler::rawimage::RawImage;
use rawler::rawsource::RawSource;
use rawler::tags::TiffCommonTag;
use rayon::prelude::*;

use crate::image_processing::pipeline_rgb_to_rec2020_matrix;

/// TIFF SampleFormat of IEEE floating point samples.
const SAMPLE_FORMAT_FLOAT: u32 = 3;
/// DNG Compression of JPEG XL.
pub(crate) const COMPRESSION_JPEG_XL: u32 = 52546;

/// The raw image of a floating-point JPEG XL DNG, `None` for any other file.
pub fn raw_image(
    decoder: &dyn Decoder,
    source: &RawSource,
    file_bytes: &[u8],
) -> Result<Option<RawImage>> {
    let Ok(Some(ifd)) = decoder.ifd(WellKnownIFD::Raw) else {
        return Ok(None);
    };
    let tag = |tag| ifd.get_entry(tag).map(|entry| entry.force_u32(0));
    if tag(TiffCommonTag::SampleFormat) != Some(SAMPLE_FORMAT_FLOAT)
        || tag(TiffCommonTag::Compression) != Some(COMPRESSION_JPEG_XL)
    {
        return Ok(None);
    }
    // Everything but the samples, which rawler cannot decode.
    let mut raw_image = decoder.raw_image(source, &RawDecodeParams::default(), true)?;
    let channels = raw_image.cpp;
    let samples = decode_tiles(
        &ifd,
        file_bytes,
        raw_image.width,
        raw_image.height,
        channels,
        |bytes| decode_tile(bytes, channels),
    )?;
    raw_image.data = RawImageData::Float(samples);
    Ok(Some(raw_image))
}

/// The samples of a tiled image, interleaved, cropped to `width` × `height`; `decode` turns one
/// tile's bytes into its samples and width. Each row of tiles is decoded in parallel into its
/// own band of the result. Also reads Lightroom's AI mask bitmaps (`lightroom_acr`).
pub(crate) fn decode_tiles(
    ifd: &IFD,
    file_bytes: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    decode: impl Fn(&[u8]) -> Result<(Vec<f32>, usize)> + Sync,
) -> Result<Vec<f32>> {
    let entry = |tag: TiffCommonTag| {
        ifd.get_entry(tag)
            .with_context(|| format!("The TIFF has no {tag:?}"))
    };
    let tile_width = entry(TiffCommonTag::TileWidth)?.force_usize(0);
    let tile_height = entry(TiffCommonTag::TileLength)?.force_usize(0);
    let offsets = entry(TiffCommonTag::TileOffsets)?;
    let lengths = entry(TiffCommonTag::TileByteCounts)?;
    ensure!(
        tile_width > 0 && tile_height > 0,
        "The TIFF has empty tiles"
    );
    let across = width.div_ceil(tile_width);
    ensure!(
        offsets.count() as usize >= across * height.div_ceil(tile_height),
        "The TIFF lists too few tiles"
    );

    let row = width * channels;
    let mut samples = vec![0.0; row * height];
    samples
        .par_chunks_mut(row * tile_height)
        .enumerate()
        .try_for_each(|(tile_row, band)| -> Result<()> {
            let band_rows = band.len() / row;
            for tile_column in 0..across {
                let index = tile_row * across + tile_column;
                let start = offsets.force_usize(index);
                let bytes = file_bytes
                    .get(start..start + lengths.force_usize(index))
                    .context("A TIFF tile lies outside the file")?;
                let (tile, rendered_width) = decode(bytes)?;
                let left = tile_column * tile_width;
                let copied = rendered_width.min(width - left) * channels;
                for (y, tile_line) in tile
                    .chunks_exact(rendered_width * channels)
                    .take(band_rows)
                    .enumerate()
                {
                    let at = y * row + left * channels;
                    band[at..at + copied].copy_from_slice(&tile_line[..copied]);
                }
            }
            Ok(())
        })?;
    Ok(samples)
}

/// One tile's samples, interleaved, and its width.
fn decode_tile(bytes: &[u8], channels: usize) -> Result<(Vec<f32>, usize)> {
    // 32-bit buffers, as libjxl and the DNG SDK decode: libjxl marks lossy images for 16-bit
    // ones, which the quantized coefficients of floats on the WhiteLevel scale overflow, and
    // jxl-oxide then fails or returns wrong pixels (jxl-oxide issue 456).
    let mut image = JxlImage::builder()
        .force_wide_buffers(true)
        .read(bytes)
        .map_err(|error| anyhow!("Failed to read a JPEG XL tile: {error}"))?;
    ensure!(
        matches!(
            image.image_header().metadata.bit_depth,
            BitDepth::FloatSample { .. }
        ),
        "The JPEG XL tile does not hold floating point samples"
    );
    let to_rec2100 = request_linear_srgb(&mut image);
    let frame = image
        .render_frame(0)
        .map_err(|error| anyhow!("Failed to render a JPEG XL tile: {error}"))?;
    let mut stream = frame.stream_no_alpha();
    ensure!(
        stream.channels() as usize == channels,
        "The JPEG XL tile has {} channels, the DNG {channels}",
        stream.channels()
    );
    let tile_width = stream.width() as usize;
    let mut samples = vec![0.0; tile_width * stream.height() as usize * channels];
    stream.write_to_buffer(&mut samples);
    if to_rec2100 {
        let matrix = pipeline_rgb_to_rec2020_matrix();
        for pixel in samples.as_chunks_mut::<3>().0 {
            *pixel = (matrix * Vec3::from_array(*pixel)).to_array();
        }
    }
    Ok((samples, tile_width))
}

/// Asks jxl-oxide for linear sRGB when a lossy (XYB) tile declares linear Rec. 2100 RGB, and
/// says so; the caller converts back by a plain matrix, as libjxl does. jxl-oxide 0.12 renders
/// such a tile in linear sRGB and gamut-maps it to Rec. 2100 within 0–1, which destroys
/// floats on the WhiteLevel scale and colours outside sRGB.
fn request_linear_srgb(image: &mut JxlImage) -> bool {
    let metadata = &image.image_header().metadata;
    let ColourEncoding::Enum(encoding) = &metadata.colour_encoding else {
        return false;
    };
    let linear_rec2100 = metadata.xyb_encoded
        && matches!(encoding.colour_space, ColourSpace::Rgb)
        && matches!(encoding.primaries, Primaries::Bt2100)
        && encoding.white_point == WhitePoint::D65
        && encoding.tf == TransferFunction::Linear;
    if linear_rec2100 {
        image.request_color_encoding(EnumColourEncoding::srgb_linear(RenderingIntent::Relative));
    }
    linear_rec2100
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's Lightroom Classic HDR merge (`images/`, HANDOFF.md): 16-bit floats in lossy
    /// JPEG XL tiles on the scale of WhiteLevel 32768, which rawler cannot decode.
    #[test]
    #[ignore = "needs the owner's HDR DNG in images/"]
    fn lightroom_hdr_is_decoded() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../images/261010-8443-XM5-RAW-HDR.dng");
        let bytes = std::fs::read(path).unwrap();
        let source = RawSource::new_from_slice(&bytes);
        let decoder = rawler::get_decoder(&source).unwrap();
        let raw_image = raw_image(decoder.as_ref(), &source, &bytes)
            .unwrap()
            .expect("a floating-point JPEG XL DNG");
        let RawImageData::Float(samples) = &raw_image.data else {
            panic!("not floating point");
        };
        assert_eq!(
            samples.len(),
            raw_image.width * raw_image.height * raw_image.cpp
        );
        assert!(samples.iter().all(|s| s.is_finite()));
        let (lowest, highest) = samples
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &s| (lo.min(s), hi.max(s)));
        let mean = samples.iter().map(|&s| f64::from(s)).sum::<f64>() / samples.len() as f64;
        println!("lowest {lowest}, highest {highest}, mean {mean}");
        assert!(highest > 1000.0 && mean > 10.0, "{highest} {mean}");
    }
}
