//! The fork's checks of the focus stack (`PHOTO_MERGE_PLAN.md`, "Tests"), kept apart from
//! upstream's files so later ports can be checked against them.

use super::*;
use crate::merge::fork_tests::{linear, mean_error, save_frames, with_context};
use crate::merge::raster::gaussian_blur;
use image::imageops::{FilterType, crop_imm, resize};

const SIZE: (u32, u32) = (640, 448);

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

/// An estimated position counts only while the aligned frames follow a steady path: on a rail,
/// not handheld, and not with too few frames to tell.
#[test]
fn estimated_positions_need_a_steady_path() {
    let size = (2000usize, 1333usize);
    let stack = |count: usize, shift: &dyn Fn(usize) -> [f64; 2]| -> Vec<FramePose> {
        let mut poses: Vec<FramePose> = (0..count)
            .map(|i| {
                let mut warp = LensWarp::identity(size.0, size.1);
                warp.t = shift(i);
                FramePose { warp, quality: 0.9 }
            })
            .collect();
        poses[count - 1].quality = 0.1;
        poses
    };
    let rail = |i: usize| [1.5 * i as f64, 0.1 * (i * i) as f64];
    let handheld = |i: usize| [[0.0, 14.0, -9.0, 21.0, 3.0][i % 5], 8.0 * (i % 3) as f64];
    assert!(estimates_are_reliable(&stack(10, &rail), size));
    assert!(!estimates_are_reliable(&stack(10, &handheld), size));
    assert!(!estimates_are_reliable(&stack(5, &rail), size));
}

/// A frame of something else is left out, the reference stays the reference, and a stack with
/// nothing left to merge says so.
#[test]
fn unrelated_frames_are_left_out() {
    let scene = crate::merge::fork_tests::textured_scene(SIZE.0, SIZE.1);
    let stranger = RgbImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        image::Rgb([if (x / 23 + y / 17) % 2 == 0 { 40 } else { 200 }; 3])
    });
    let folder = tempfile::tempdir().unwrap();
    let sharp = |band: u32| focused_on(&scene, band, 3, 1.0);
    let paths = save_frames(
        folder.path(),
        &[stranger.clone(), sharp(0), sharp(1), sharp(2)],
    );
    with_context(|context| {
        let mut session = build_session(&paths, context, 1024).unwrap();
        assert_eq!((session.excluded, session.unaligned), (1, 0));
        assert_eq!(session.frames[session.reference].path, paths[2]);
        let output = session
            .render(&serde_json::json!({ "autoCrop": false }), context)
            .unwrap();
        assert_eq!(output.sources, paths[1..]);
        assert!(mean_error(&output.image, &scene) < 0.02);
        let preview = session.preview(&serde_json::json!({}), 1024).unwrap();
        assert_eq!((preview.image_count, preview.excluded_count), (3, 1));
        assert!(build_session(&paths[..2], context, 1024).is_err());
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
            let (_, full) = session.common_area.crop_rects(true, (1, 1));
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

/// Frames are taken in the order of their numbers, not of their digits.
#[test]
fn frames_sort_by_number() {
    let mut names = ["/a/img_10.raf", "/a/IMG_9.raf", "/a/img_100.raf"];
    names.sort_by_cached_key(|n| natural_key(n));
    assert_eq!(names, ["/a/IMG_9.raf", "/a/img_10.raf", "/a/img_100.raf"]);
}
