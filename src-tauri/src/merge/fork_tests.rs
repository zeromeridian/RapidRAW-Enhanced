//! The fork's checks of Photo Merge against its own decoder and working space
//! (`PHOTO_MERGE_PLAN.md`, "Tests"), kept apart from upstream's files so later ports can be
//! checked against them.

use crate::merge::dng::{DngDescription, encode_linear_dng};
use crate::merge::raster::Raster;
use crate::merge::{MergeContext, MergeSession};

/// A panorama's uncovered corners go into the DNG as a transparency mask, which develops them
/// white (the Highlight Compression limit, as Lightroom panoramas since `2.46.15`) while the
/// covered pixels keep their values; across mask tiles and a partial last tile.
#[test]
fn merged_dng_marks_uncovered_pixels_transparent() {
    let (width, height) = (700usize, 530usize);
    let raster = Raster::from_data(width, height, 3, vec![0.25; width * height * 3]);
    let mut coverage = Raster::new(width, height, 1);
    coverage.data.iter_mut().enumerate().for_each(|(i, c)| {
        *c = if i % width + i / width > 300 {
            1.0
        } else {
            0.0
        }
    });
    let description = DngDescription {
        make: "",
        model: "",
        baseline_exposure: 0.0,
        coverage: Some(&coverage),
    };
    let bytes = encode_linear_dng(&raster, &description).unwrap();
    let clamp_limit = 2.5;
    let developed =
        crate::raw_processing::develop_raw_image(&bytes, false, clamp_limit, false, None)
            .unwrap()
            .image
            .to_rgb32f();
    for (x, y) in [(0u32, 0u32), (100, 150), (299, 0)] {
        assert_eq!(developed.get_pixel(x, y).0, [clamp_limit; 3], "({x}, {y})");
    }
    for (x, y) in [(699u32, 529u32), (400, 10), (10, 400), (600, 300)] {
        let p = developed.get_pixel(x, y).0;
        assert!(
            p.iter().all(|c| (c - 0.25).abs() < 1e-3),
            "({x}, {y}): {p:?}"
        );
    }
}

/// A scene with corners and edges everywhere for feature matching: random gray boxes on a
/// gentle gradient, the same on every run.
pub(super) fn textured_scene(width: u32, height: u32) -> image::RgbImage {
    let mut seed = 0x2545_f491_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut scene = image::RgbImage::from_fn(width, height, |x, y| {
        let v = (60 + x * 60 / width + y * 40 / height) as u8;
        image::Rgb([v, v, v])
    });
    for _ in 0..900 {
        let (x0, y0) = (next() % width, next() % height);
        let (w, h) = (4 + next() % 28, 4 + next() % 28);
        let shade = [
            (next() % 256) as u8,
            (next() % 256) as u8,
            (next() % 256) as u8,
        ];
        for y in y0..(y0 + h).min(height) {
            for x in x0..(x0 + w).min(width) {
                scene.put_pixel(x, y, image::Rgb(shade));
            }
        }
    }
    scene
}

/// Runs `check` with a context for `settings`-default merges without a GPU.
pub(super) fn with_context(check: impl FnOnce(&super::MergeContext)) {
    with_gpu_context(None, check);
}

pub(super) fn with_gpu_context(
    gpu: Option<&super::GpuContext>,
    check: impl FnOnce(&super::MergeContext),
) {
    let settings = crate::app_settings::AppSettings::default();
    let budget = crate::memory_budget::MemoryBudget::new(u64::MAX);
    check(&super::MergeContext {
        settings: &settings,
        memory_budget: &budget,
        progress: &|_| {},
        cancelled: &|| false,
        gpu,
    });
}

pub(super) fn save_frames(folder: &std::path::Path, frames: &[image::RgbImage]) -> Vec<String> {
    frames
        .iter()
        .enumerate()
        .map(|(i, frame)| {
            let path = folder.join(format!("frame{}.png", i + 1));
            frame.save(&path).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect()
}

/// Mean difference (0–1, display values) between the linear `image` and `scene`, away from the
/// frame's edges.
pub(super) fn mean_error(image: &super::raster::Raster, scene: &image::RgbImage) -> f64 {
    let transfer = super::fork_compat::srgb_transfer();
    let (mut sum, mut count) = (0.0f64, 0u32);
    for y in 30..scene.height() - 30 {
        for x in 30..scene.width() - 30 {
            let merged = transfer.encode(image.pixel(x as usize, y as usize)[1]);
            sum += f64::from((merged - f32::from(scene.get_pixel(x, y).0[1]) / 255.0).abs());
            count += 1;
        }
    }
    sum / f64::from(count)
}

pub(super) fn linear(image: &image::RgbImage) -> super::raster::Raster {
    let (width, height) = image.dimensions();
    let data = image.as_raw().iter().map(|&v| f32::from(v) / 255.0);
    super::raster::srgb_decoded(super::raster::Raster::from_data(
        width as usize,
        height as usize,
        3,
        data.collect(),
    ))
}

/// Two JPEG-like frames of one flat scene, shifted by a third of a frame, stitch into the
/// scene's size and place the overlap where it belongs (within a pixel).
#[test]
fn two_shifted_frames_stitch_into_the_scene() {
    let (frame_w, frame_h, shift) = (600u32, 400u32, 200u32);
    let scene = textured_scene(frame_w + shift, frame_h);
    let folder = tempfile::tempdir().unwrap();
    let paths: Vec<String> = [0, shift]
        .iter()
        .enumerate()
        .map(|(i, &left)| {
            let path = folder.path().join(format!("frame{i}.png"));
            image::imageops::crop_imm(&scene, left, 0, frame_w, frame_h)
                .to_image()
                .save(&path)
                .unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect();

    let settings = crate::app_settings::AppSettings::default();
    let budget = crate::memory_budget::MemoryBudget::new(u64::MAX);
    let context = MergeContext {
        settings: &settings,
        memory_budget: &budget,
        progress: &|_| {},
        cancelled: &|| false,
        gpu: None,
    };
    let mut session = crate::merge::panorama::build_session(&paths, &context).unwrap();
    let stitch = serde_json::json!({
        "projection": "perspective",
        "boundaryWarp": 0.0,
        "autoCrop": false,
        "exposureCompensation": false,
    });
    let output = session.render(&stitch, &context).unwrap();
    let image = output.image;
    println!("stitched {}x{}", image.width, image.height);
    assert!(
        image.width.abs_diff((frame_w + shift) as usize) <= 3
            && image.height.abs_diff(frame_h as usize) <= 3,
        "{}x{}",
        image.width,
        image.height
    );

    // The stitched scene matches the original where the frames overlap, at the best of a few
    // pixel offsets (the canvas may start a pixel or two off).
    let transfer = crate::merge::fork_compat::srgb_transfer();
    let error_at = |dx: i64, dy: i64| {
        let (mut sum, mut count) = (0.0f64, 0u32);
        for y in (40..frame_h as i64 - 40).step_by(7) {
            for x in (shift as i64 + 20..frame_w as i64 - 20).step_by(7) {
                let (sx, sy) = (x + dx, y + dy);
                if sx < 0 || sy < 0 || sx >= image.width as i64 || sy >= image.height as i64 {
                    continue;
                }
                let stitched = transfer.encode(image.pixel(sx as usize, sy as usize)[1]);
                let original = f32::from(scene.get_pixel(x as u32, y as u32).0[1]) / 255.0;
                sum += f64::from((stitched - original).abs());
                count += 1;
            }
        }
        sum / f64::from(count.max(1))
    };
    let best = (-3..=3)
        .flat_map(|dy| (-3..=3).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| (error_at(dx, dy), dx, dy))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    println!(
        "best offset ({}, {}), mean error {:.4}",
        best.1, best.2, best.0
    );
    assert!(best.0 < 0.02, "overlap misplaced: {best:?}");
}

/// A merged linear DNG develops back to the values written (half-float precision): gray stays
/// neutral, colours keep their working-space values, and light far above Highlight
/// Compression's 2.5 keeps its headroom (float DNGs are not clipped).
#[test]
fn merged_dng_develops_back_to_its_linear_values() {
    let patches: [[f32; 3]; 4] = [
        [0.18, 0.18, 0.18],
        [0.6, 0.3, 0.1],
        [0.05, 0.2, 0.7],
        [8.0, 8.0, 8.0],
    ];
    let (width, height) = (64usize, 48usize);
    let data = (0..width * height)
        .flat_map(|i| patches[(i % width) * patches.len() / width])
        .collect();
    let raster = Raster::from_data(width, height, 3, data);
    let description = DngDescription {
        make: "Fujifilm",
        model: "X-T5",
        baseline_exposure: 0.0,
        coverage: None,
    };
    let bytes = encode_linear_dng(&raster, &description).unwrap();

    let developed = crate::raw_processing::develop_raw_image(&bytes, false, 2.5, false, None)
        .unwrap()
        .image
        .to_rgb32f();
    assert_eq!(
        (developed.width(), developed.height()),
        (width as u32, height as u32)
    );
    for (index, expected) in patches.iter().enumerate() {
        let x = (index * width / patches.len() + width / patches.len() / 2) as u32;
        let got = developed.get_pixel(x, (height / 2) as u32).0;
        for c in 0..3 {
            let tolerance = 2e-3 * expected[c].max(1.0);
            assert!(
                (got[c] - expected[c]).abs() < tolerance,
                "patch {index}: {got:?} != {expected:?}"
            );
        }
    }
}
