//! The fork's checks of Burst Denoise and Long Exposure (`PHOTO_MERGE_PLAN.md`, "Tests"), kept
//! apart from upstream's files so later ports can be checked against them.

use super::*;
use crate::merge::fork_tests::{
    linear, mean_error, save_frames, textured_scene, with_context, with_gpu_context,
};
use image::RgbImage;
use image::imageops::crop_imm;

const SIZE: (u32, u32) = (640, 448);
const MARGIN: u32 = 20;

/// `scene` with noise of its own for each `seed` (even, ±`amplitude` display levels).
fn noisy(scene: &RgbImage, seed: u32, amplitude: f32) -> RgbImage {
    let mut state = seed.wrapping_mul(0x9e37_79b9) | 1;
    let mut frame = scene.clone();
    for value in frame.iter_mut() {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let noise = ((state >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0) * amplitude;
        // Away from black and white, which would clip the noise to one side.
        *value = (30.0 + f32::from(*value) * 0.75 + noise).round() as u8;
    }
    frame
}

/// The view of `scene`, larger by `MARGIN` on each side, moved by `shift`.
fn view(scene: &RgbImage, shift: (i32, i32)) -> RgbImage {
    let at = |offset: i32| (MARGIN as i32 + offset) as u32;
    crop_imm(scene, at(shift.0), at(shift.1), SIZE.0, SIZE.1).to_image()
}

fn large_scene() -> RgbImage {
    textured_scene(SIZE.0 + 2 * MARGIN, SIZE.1 + 2 * MARGIN)
}

fn square(frame: &mut RgbImage, x0: u32, y0: u32, side: u32, value: u8) {
    for y in y0..y0 + side {
        for x in x0..x0 + side {
            frame.put_pixel(x, y, image::Rgb([value; 3]));
        }
    }
}

/// A handheld burst of eight noisy frames merges into an image much closer to the scene than any
/// of its frames, as large as they are, and says what it was made from.
#[test]
fn burst_is_cleaner_than_its_reference() {
    let scene = large_scene();
    let shifts: Vec<(i32, i32)> = (0..8).map(|i| (i * 2 - 7, (i * 5) % 9 - 4)).collect();
    let frames: Vec<RgbImage> = shifts
        .iter()
        .enumerate()
        .map(|(i, &shift)| noisy(&view(&scene, shift), i as u32 + 1, 14.0))
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);

    with_context(|context| {
        let mut session = build_session(Mode::Denoise, &paths, context, 1024).unwrap();
        assert_eq!(session.unaligned, 0);
        let clean = noisy(&view(&scene, shifts[session.reference]), 0, 0.0);
        let single = mean_error(&linear(&frames[session.reference]), &clean);
        let output = session.render(&serde_json::json!({}), context).unwrap();
        let merged = mean_error(&output.image, &clean);
        println!("merged {merged:.4}, reference frame {single:.4}");
        assert!(merged < single * 0.55, "{merged} vs {single}");
        assert_eq!(
            (output.image.width, output.image.height),
            (SIZE.0 as usize, SIZE.1 as usize)
        );
        assert_eq!((output.suffix, output.sources), ("Burst", paths.clone()));
        let preview = session.preview(&serde_json::json!({}), 1024).unwrap();
        assert_eq!((preview.width, preview.image_count), (640, 8));
    });
}

/// Something that moves through a burst shows once, where the reference frame has it.
#[test]
fn burst_leaves_no_ghosts() {
    let still = noisy(
        &RgbImage::from_pixel(SIZE.0, SIZE.1, image::Rgb([90; 3])),
        0,
        0.0,
    );
    let place = |i: usize| 80 + 90 * i as u32;
    let frames: Vec<RgbImage> = (0..5)
        .map(|i| {
            let mut frame = still.clone();
            square(&mut frame, place(i), 200, 48, 230);
            noisy(&frame, i as u32 + 1, 6.0)
        })
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);

    with_context(|context| {
        let mut session = build_session(Mode::Denoise, &paths, context, 1024).unwrap();
        // Only the square has corners to align by: hold the camera still.
        for frame in &mut session.frames {
            frame.transform = Matrix3::identity();
        }
        let merged = session
            .render(&serde_json::json!({}), context)
            .unwrap()
            .image;
        let background = merged.pixel(20, 20)[1];
        for i in 0..5 {
            let there = merged.pixel(place(i) as usize + 24, 224)[1];
            if i == session.reference {
                assert!(there > background * 2.0, "{there} vs {background}");
            } else {
                let off = (there / background - 1.0).abs();
                assert!(off < 0.1, "ghost of frame {i}: {there} vs {background}");
            }
        }
    });
}

/// Without a GPU a long exposure is the mean of its aligned frames: what stands still stays
/// sharp, what moves is spread over its way in proportion to its time there; Auto Crop keeps
/// what every frame covers.
#[test]
fn long_exposure_averages_the_aligned_frames() {
    let scene = large_scene();
    let shifts = [(0, 0), (6, -3), (-5, 4), (3, 7)];
    let frames: Vec<RgbImage> = shifts.iter().map(|&s| view(&scene, s)).collect();
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);

    with_context(|context| {
        let mut session = build_session(Mode::LongExposure, &paths, context, 1024).unwrap();
        assert_eq!(session.unaligned, 0);
        let whole = session
            .render(&serde_json::json!({ "autoCrop": false }), context)
            .unwrap();
        assert_eq!(whole.suffix, "LongExposure");
        assert_eq!(whole.image.width, SIZE.0 as usize);
        let error = mean_error(&whole.image, &frames[session.reference]);
        println!("static scene off by {error:.4}");
        assert!(error < 0.01, "{error}");
        let cropped = session
            .render(&serde_json::json!({ "autoCrop": true }), context)
            .unwrap();
        assert!(cropped.image.width < 640 && cropped.image.width > 600);
        let preview = session
            .preview(&serde_json::json!({ "autoCrop": true }), 1024)
            .unwrap();
        assert_eq!(preview.width, cropped.image.width);
    });

    let mut moving = vec![frames[0].clone(); 4];
    for (i, frame) in moving.iter_mut().enumerate() {
        for x in [40, 140, 240, 340] {
            square(frame, x, 170, 100, 20);
        }
        square(frame, 60 + 100 * i as u32, 200, 40, 250);
    }
    let paths = save_frames(folder.path(), &moving);
    with_context(|context| {
        let mut session = build_session(Mode::LongExposure, &paths, context, 1024).unwrap();
        let merged = session
            .render(&serde_json::json!({}), context)
            .unwrap()
            .image;
        let transfer = crate::merge::fork_compat::srgb_transfer();
        let expected = (transfer.decode(250.0 / 255.0) + 3.0 * transfer.decode(20.0 / 255.0)) / 4.0;
        for i in 0..4 {
            let got = merged.pixel(80 + 100 * i, 220)[1];
            assert!((got / expected - 1.0).abs() < 0.03, "{got} vs {expected}");
        }
    });
}

/// Long Exposure leaves out a frame it cannot align; Burst Denoise keeps it and takes nothing
/// from it that does not match.
#[test]
fn unaligned_frames_blur_nothing() {
    let scene = textured_scene(SIZE.0, SIZE.1);
    let blank = RgbImage::from_pixel(SIZE.0, SIZE.1, image::Rgb([200; 3]));
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &[blank, scene.clone(), scene.clone()]);
    with_context(|context| {
        let settings = serde_json::json!({});
        for (mode, counts, sources) in [
            (Mode::LongExposure, (2, 1, 0), &paths[1..]),
            (Mode::Denoise, (3, 0, 1), &paths[..]),
        ] {
            let mut session = build_session(mode, &paths, context, 1024).unwrap();
            let preview = session.preview(&settings, 1024).unwrap();
            assert_eq!(
                (
                    preview.image_count,
                    preview.excluded_count,
                    preview.unaligned_count
                ),
                counts
            );
            let output = session.render(&settings, context).unwrap();
            assert_eq!(output.sources, sources);
            let error = mean_error(&output.image, &scene);
            assert!(error < 0.02, "{error}");
        }
        assert!(build_session(Mode::LongExposure, &paths[..2], context, 1024).is_err());
    });
}

/// Neither the crop nor the trails' exposure of the saved file depends on the preview's size.
#[test]
fn preview_size_does_not_change_the_saved_file() {
    let scene = textured_scene(2400, 1600);
    let frames = [0, 9].map(|x| crop_imm(&scene, x, 8, 2360, 1580).to_image());
    let folder = tempfile::tempdir().unwrap();
    let paths = save_frames(folder.path(), &frames);
    with_context(|context| {
        let saved = |dimension: usize| {
            let session = build_session(Mode::LongExposure, &paths, context, dimension).unwrap();
            let (_, full) = session.common_area.crop_rects(true, (1, 1));
            (session.merged_preview.width, session.trail_gain, full)
        };
        let (small_width, small_gain, small_crop) = saved(1024);
        let (large_width, large_gain, large_crop) = saved(2048);
        assert_eq!((small_width, large_width), (1024, 2048));
        assert_eq!(small_gain, large_gain);
        assert_eq!(small_crop, large_crop);
        assert!(small_crop.width < 2360);
    });
}

/// The mean of `frames`: what a shutter open all the time records when they follow each other
/// pixel by pixel.
fn mean_of(frames: impl ExactSizeIterator<Item = RgbImage>) -> Raster {
    let share = 1.0 / frames.len() as f32;
    let mut mean = Raster::new(SIZE.0 as usize, SIZE.1 as usize, 3);
    for frame in frames {
        let frame = linear(&frame);
        let sums = mean.data.iter_mut().zip(&frame.data);
        sums.for_each(|(sum, v)| *sum += v * share);
    }
    mean
}

/// Smooth Motion (needs a GPU) brings a blend close to what a shutter open all the time would
/// have recorded, for a scene that moves as a whole and for a patch that crosses a busy
/// background, and changes nothing that stands still.
#[test]
fn smooth_motion_comes_close_to_an_open_shutter() {
    let Some(gpu) = crate::gpu_processing::headless_gpu_context() else {
        eprintln!("No GPU adapter; skipping the smooth motion check.");
        return;
    };
    let scene = textured_scene(SIZE.0, SIZE.1);
    let patch = crop_imm(&textured_scene(400, 400), 150, 150, 72, 72).to_image();
    let step = 24u32;
    let patch_at = |x: u32| {
        let mut frame = scene.clone();
        image::imageops::replace(&mut frame, &patch, i64::from(x), 180);
        frame
    };
    let wide = textured_scene(SIZE.0 + 200, SIZE.1);
    let pan_at = |x: u32| crop_imm(&wide, x, 0, SIZE.0, SIZE.1).to_image();

    // The mean difference to the open shutter in the patch's way.
    let off = |image: &Raster, truth: &Raster| -> f32 {
        let area = (184..248).flat_map(|y| (222..270).map(move |x| (x, y)));
        let differences = area.map(|(x, y)| (image.pixel(x, y)[1] - truth.pixel(x, y)[1]).abs());
        differences.sum::<f32>() / (64 * 48) as f32
    };
    // How strongly neighbouring pixels differ along the movement.
    let steps = |image: &Raster| -> f32 {
        (190..240)
            .flat_map(|y| (200..300).map(move |x| (x, y)))
            .map(|(x, y)| (image.pixel(x, y)[1] - image.pixel(x + 1, y)[1]).abs())
            .sum()
    };
    let folder = tempfile::tempdir().unwrap();
    // The burst blended without and with Smooth Motion, the camera held still.
    let blends = |frames: &[RgbImage]| -> [Raster; 2] {
        let paths = save_frames(folder.path(), frames);
        let mut images = Vec::new();
        with_gpu_context(Some(&gpu), |context| {
            let mut session = build_session(Mode::LongExposure, &paths, context, 1024).unwrap();
            assert_eq!(session.frames.len(), frames.len());
            for frame in &mut session.frames {
                frame.transform = Matrix3::identity();
            }
            images = [false, true]
                .map(|smooth| {
                    let settings = serde_json::json!({ "autoCrop": false, "smoothMotion": smooth });
                    session.render(&settings, context).unwrap().image
                })
                .into();
        });
        images.try_into().ok().unwrap()
    };
    let each_step = |start: u32| (0..6).map(move |i| start + step * i);

    let pan: Vec<RgbImage> = each_step(20).map(pan_at).collect();
    let truth = mean_of((8..152).map(pan_at));
    let [plain, smooth] = blends(&pan);
    let [ideal, rough, even] = [&truth, &plain, &smooth].map(&steps);
    println!("pan steps: open shutter {ideal:.1}, plain {rough:.1}, smooth {even:.1}");
    // Measured 7.0, 68.5 and 7.8.
    assert!(even < ideal * 1.3, "{even} vs {ideal}");

    let patches: Vec<RgbImage> = each_step(150).map(patch_at).collect();
    let truth = mean_of((138..282).map(patch_at));
    let [plain, smooth] = blends(&patches);
    let [rough, even] = [&plain, &smooth].map(|image| off(image, &truth));
    println!("patch off by: plain {rough:.4}, smooth {even:.4}");
    // Measured 0.0442 and 0.0192: what the patch hides and reveals stays a little rough.
    assert!(even < rough * 0.55, "{even} vs {rough}");
    let still = (330..430)
        .flat_map(|y| (40..600).map(move |x| (x, y)))
        .map(|(x, y)| (smooth.pixel(x, y)[1] - plain.pixel(x, y)[1]).abs())
        .fold(0.0f32, f32::max);
    println!("standing still, off by {still:.4}");
    assert!(still < 0.02, "standing still, off by {still}");
}
