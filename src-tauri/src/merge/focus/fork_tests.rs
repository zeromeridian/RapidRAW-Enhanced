//! The fork's checks of the focus stack (`PHOTO_MERGE_PLAN.md`, "Tests"), kept apart from
//! upstream's files so later ports can be checked against them.

use super::*;
use crate::merge::raster::gaussian_blur;
use image::imageops::{FilterType, crop_imm, resize};
use std::path::Path;

const SIZE: (u32, u32) = (640, 448);
const GIB: u64 = 1024 * 1024 * 1024;

/// Runs `check` with a context for `settings`-default merges without a GPU.
fn with_context(check: impl FnOnce(&MergeContext)) {
    let settings = crate::app_settings::AppSettings::default();
    let budget = crate::memory_budget::MemoryBudget::new(u64::MAX);
    check(&MergeContext {
        settings: &settings,
        memory_budget: &budget,
        progress: &|_| {},
        cancelled: &|| false,
        gpu: None,
    });
}

/// `scene` sharp only in the `band`th of `bands` vertical strips, blurred elsewhere, at `gain`
/// times its linear brightness.
fn focused_on(scene: &RgbImage, band: u32, bands: u32, gain: f32) -> RgbImage {
    let (width, height) = scene.dimensions();
    let data = scene.as_raw().iter().map(|&v| f32::from(v)).collect();
    let blurred = gaussian_blur(
        &Raster::from_data(width as usize, height as usize, 3, data),
        4.0,
    );
    let transfer = crate::merge::fork_compat::srgb_transfer();
    RgbImage::from_fn(width, height, |x, y| {
        let sharp = scene.get_pixel(x, y).0.map(f32::from);
        let soft = blurred.pixel(x as usize, y as usize);
        let in_focus = x * bands / width == band;
        image::Rgb(std::array::from_fn(|c| {
            let v = if in_focus { sharp[c] } else { soft[c] };
            let linear = transfer.decode(v / 255.0) * gain;
            (transfer.encode(linear.min(1.0)) * 255.0).round() as u8
        }))
    })
}

fn save_frames(folder: &Path, frames: &[RgbImage]) -> Vec<String> {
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
fn mean_error(image: &Raster, scene: &RgbImage) -> f64 {
    let transfer = crate::merge::fork_compat::srgb_transfer();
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

fn linear(image: &RgbImage) -> Raster {
    let (width, height) = image.dimensions();
    let data = image.as_raw().iter().map(|&v| f32::from(v) / 255.0);
    srgb_decoded(Raster::from_data(
        width as usize,
        height as usize,
        3,
        data.collect(),
    ))
}

/// Three frames, each sharp in another third, stack into an image that is sharp everywhere,
/// with either method, and the preview comes with its depth map.
#[test]
fn stack_is_sharp_where_any_frame_is() {
    let scene = crate::merge::fork_tests::textured_scene(SIZE.0, SIZE.1);
    let frames: Vec<RgbImage> = (0..3)
        .map(|band| focused_on(&scene, band, 3, 1.0))
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);
    let best_frame = frames
        .iter()
        .map(|f| mean_error(&linear(f), &scene))
        .fold(f64::INFINITY, f64::min);

    with_context(|context| {
        let mut session = build_session(&paths, context, 1024).unwrap();
        assert_eq!(session.unaligned, 0);
        for method in ["detail", "smooth"] {
            let settings = serde_json::json!({ "method": method, "autoCrop": false });
            let output = session.render(&settings, context).unwrap();
            assert_eq!(
                (output.image.width, output.image.height),
                (SIZE.0 as usize, SIZE.1 as usize)
            );
            assert_eq!(
                (output.suffix, output.sources),
                ("FocusStack", paths.clone())
            );
            let error = mean_error(&output.image, &scene);
            println!("{method}: error {error:.4}, best single frame {best_frame:.4}");
            assert!(
                error < best_frame * 0.25,
                "{method}: {error} vs {best_frame}"
            );
            let preview = session.preview(&settings, 1024).unwrap();
            assert!(preview.overlay_base64.is_some());
        }
    });
}

/// Frames that moved, changed scale (focus breathing) and brightness line up with the middle
/// frame and match its brightness; Auto Crop keeps only what every frame covers.
#[test]
fn moved_and_brighter_frames_match_the_reference() {
    let margin = 40u32;
    let large = crate::merge::fork_tests::textured_scene(SIZE.0 + 2 * margin, SIZE.1 + 2 * margin);
    let view = |inset_x: u32, inset_y: u32, zoom: u32| {
        let cut = crop_imm(
            &large,
            inset_x + zoom,
            inset_y + zoom * SIZE.1 / SIZE.0,
            SIZE.0 - 2 * zoom,
            SIZE.1 - 2 * zoom * SIZE.1 / SIZE.0,
        )
        .to_image();
        resize(&cut, SIZE.0, SIZE.1, FilterType::CatmullRom)
    };
    let reference = view(margin, margin, 0);
    let frames = [
        focused_on(&view(margin + 7, margin - 5, 0), 0, 3, 0.8),
        focused_on(&reference, 1, 3, 1.0),
        focused_on(&view(margin, margin, 6), 2, 3, 1.2),
    ];
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);

    with_context(|context| {
        let mut session = build_session(&paths, context, 1024).unwrap();
        assert_eq!(session.unaligned, 0);
        for (frame, gain) in session.frames.iter().zip([1.0 / 0.8, 1.0, 1.0 / 1.2]) {
            assert!(
                (frame.gain / gain - 1.0).abs() < 0.03,
                "gain {} for {gain}",
                frame.gain
            );
        }
        let uncropped = session
            .render(&serde_json::json!({ "autoCrop": false }), context)
            .unwrap();
        let error = mean_error(&uncropped.image, &reference);
        let middle = mean_error(&linear(&frames[1]), &reference);
        println!("error {error:.4}, middle frame {middle:.4}");
        assert!(error < middle * 0.5, "{error} vs {middle}");

        let cropped = session
            .render(&serde_json::json!({ "autoCrop": true }), context)
            .unwrap();
        assert!(cropped.image.width < SIZE.0 as usize && cropped.image.width > 600);
    });
}

/// Neither the gain nor the crop of the saved file depends on the preview's size.
#[test]
fn preview_size_does_not_change_the_saved_file() {
    let scene = crate::merge::fork_tests::textured_scene(2400, 1600);
    let shot = |x: u32, band: u32, gain: f32| {
        focused_on(
            &crop_imm(&scene, x, 8, 2360, 1580).to_image(),
            band,
            2,
            gain,
        )
    };
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &[shot(0, 0, 0.9), shot(9, 1, 1.0)]);
    with_context(|context| {
        let saved = |dimension: usize| {
            let session = build_session(&paths, context, dimension).unwrap();
            let settings = FocusSettings::default();
            let (_, full) = session.crop_rects(&settings, session.measure_size);
            let gains: Vec<f32> = session.frames.iter().map(|f| f.gain).collect();
            (session.frames[0].preview.width, gains, full)
        };
        let (small_width, small_gains, small_crop) = saved(1024);
        let (large_width, large_gains, large_crop) = saved(2048);
        assert_eq!((small_width, large_width), (1024, 2048));
        assert_eq!(small_gains, large_gains);
        assert_eq!(small_crop, large_crop);
    });
}

/// Light above display white (RAW highlights) survives the fusion's display encoding.
#[test]
fn highlights_above_white_survive() {
    let (width, height) = (128usize, 96usize);
    let image = Raster::from_data(width, height, 3, vec![6.0; width * height * 3]);
    let valid = vec![1.0; width * height];
    let encoded = srgb_encoded(&image);
    let noise = noise_floor(&encoded);
    let mut fusion = Fusion::new(width, height, false);
    for index in 0..2 {
        fusion.accumulate(
            index,
            prepare(&encoded, &valid, Method::Detail, noise, false),
        );
    }
    let fused = srgb_decoded(fusion.finish().0);
    assert!(fused.data.iter().all(|v| (v - 6.0).abs() < 0.02));
}

/// Small stacks get the dialog's full preview; large ones shrink with the installed memory,
/// but not below 1600 px, and never above what the dialog asked for.
#[test]
fn preview_shrinks_with_the_stack_and_the_memory() {
    let size = (6000, 4000);
    assert_eq!(preview_dimension(4096, size, 20, 16 * GIB), 4096);
    let reduced = preview_dimension(4096, size, 40, 16 * GIB);
    assert!((1601..4096).contains(&reduced), "{reduced}");
    assert!(preview_dimension(4096, size, 40, 32 * GIB) > reduced);
    assert_eq!(preview_dimension(4096, size, 100, 8 * GIB), 1600);
    assert_eq!(preview_dimension(1200, size, 100, 8 * GIB), 1200);
}

/// Frames are taken in the order of their numbers, not of their digits.
#[test]
fn frames_sort_by_number() {
    let mut names = ["/a/img_10.raf", "/a/IMG_9.raf", "/a/img_100.raf"];
    names.sort_by_cached_key(|n| natural_key(n));
    assert_eq!(names, ["/a/IMG_9.raf", "/a/img_10.raf", "/a/img_100.raf"]);
}
