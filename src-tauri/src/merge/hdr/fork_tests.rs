//! The fork's checks of the HDR merge (`PHOTO_MERGE_PLAN.md`, "Tests"), kept apart from
//! upstream's files so later ports can be checked against them.

use super::*;

/// A sensor's view of `scene` (linear radiance) at `exposure`: every channel clips at 1.0.
fn frame(scene: &Raster, exposure: f64) -> (Frame, Source) {
    let gain = exposure as f32;
    let preview = map_pixels(scene, 3, |p, o| {
        for c in 0..3 {
            o[c] = (p[c] * gain).min(1.0);
        }
    });
    let detection = map_pixels(&preview, 1, |p, o| o[0] = luminance(p));
    let valid = vec![1.0; scene.width * scene.height];
    let frame = Frame {
        path: format!("frame-{exposure}.raw"),
        exposure,
        transform: Matrix3::identity(),
        flow: None,
        preview: preview.clone(),
        valid,
    };
    (frame, Source { preview, detection })
}

/// The frames of `scene` at `exposures` (darkest first), merged as RAW scene data without a
/// GPU (ghost masks only); returns the merged radiance in the reference frame's units.
fn merge_bracket(scene: &Raster, exposures: &[f64]) -> Raster {
    let (mut frames, sources): (Vec<Frame>, Vec<Source>) =
        exposures.iter().map(|&e| frame(scene, e)).unzip();
    let reference = (frames.len() - 1) / 2;
    merge_radiance(&mut frames, &sources, reference, scene.width, None).1
}

fn assert_close(got: &[f32], expected: &[f32], tolerance: f32, at: &str) {
    for c in 0..3 {
        let error = (got[c] - expected[c]).abs() / expected[c];
        assert!(
            error < tolerance,
            "{at}: {got:?} != {expected:?} ({:.1}% off)",
            error * 100.0
        );
    }
}

/// A radiance ramp bracketed at −2/0/+2 EV merges back to the ramp within 2%, including where
/// the reference and the bright frame clip (the old merge was about 2 EV low there).
#[test]
fn bracket_with_clipping_merges_back_to_the_ramp() {
    let (width, height) = (512usize, 16usize);
    // From deep shadow to 3.8× the reference's clipping point, slightly coloured, so the
    // darkest frame stays below its own clip.
    let radiance = |x: usize| 0.005 * (3.8f32 / 0.005).powf(x as f32 / (width - 1) as f32);
    let tint = [1.0f32, 0.8, 0.6];
    let data = (0..width * height)
        .flat_map(|i| tint.map(|t| t * radiance(i % width)))
        .collect();
    let scene = Raster::from_data(width, height, 3, data);

    let merged = merge_bracket(&scene, &[0.25, 1.0, 4.0]);
    for x in (0..width).step_by(13) {
        let expected = scene.pixel(x, height / 2);
        assert_close(
            merged.pixel(x, height / 2),
            expected,
            0.02,
            &format!("x {x}, radiance {:.3}", expected[0]),
        );
    }
}

/// A textured scene, the same on every run, with linear values from 0.02 to 0.25.
fn texture(width: usize, height: usize) -> Raster {
    let mut seed = 0x9e37_79b9_u32;
    let data = (0..width * height)
        .flat_map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let v = 0.02 + 0.23 * (seed % 1000) as f32 / 999.0;
            [v, v * 0.9, v * 0.8]
        })
        .collect();
    Raster::from_data(width, height, 3, data)
}

/// The exposure step the merge settles on for two frames whose EXIF says 1 EV apart while
/// their data is `actual_ev` apart.
fn refined_step(actual_ev: f64) -> f64 {
    let scene = texture(96, 64);
    let (dark, _) = frame(&scene, 1.0);
    let (bright, _) = frame(&scene, 2f64.powf(actual_ev));
    let mut frames = [
        Frame {
            exposure: 1.0,
            ..dark
        },
        Frame {
            exposure: 2.0,
            ..bright
        },
    ];
    refine_exposures(1.0, &mut frames, 0);
    (frames[1].exposure / frames[0].exposure).log2()
}

/// Exposure mismatch: EXIF says 1 EV, the data says 1.3 EV, so the measured step is used; a
/// measurement more than 2× off the EXIF step (here 2.5 EV) is not trusted and EXIF stays.
#[test]
fn measured_exposure_step_replaces_exif_within_2x() {
    let measured = refined_step(1.3);
    assert!((measured - 1.3).abs() < 0.01, "measured step {measured} EV");
    let distrusted = refined_step(2.5);
    assert!((distrusted - 1.0).abs() < 1e-9, "kept step {distrusted} EV");
}

/// Ghost: a dark object sits in a different place in each frame of a −2/0/+2 EV bracket; the
/// merge shows it only where the reference frame has it, and plain background elsewhere.
#[test]
fn moved_object_comes_from_the_reference_frame() {
    let (width, height) = (160usize, 96usize);
    let (background, object) = (0.15f32, 0.05f32);
    let block = 24usize;
    let places = [(16usize, 36usize), (68, 36), (120, 36)];
    let bracket = [0.25, 1.0, 4.0];
    let scene_with_object_at = |(ox, oy): (usize, usize)| {
        let data = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                let inside = (ox..ox + block).contains(&x) && (oy..oy + block).contains(&y);
                [if inside { object } else { background }; 3]
            })
            .collect();
        Raster::from_data(width, height, 3, data)
    };
    let (mut frames, sources): (Vec<Frame>, Vec<Source>) = places
        .iter()
        .zip(bracket)
        .map(|(&place, exposure)| frame(&scene_with_object_at(place), exposure))
        .unzip();
    let merged = merge_radiance(&mut frames, &sources, 1, width, None).1;

    let centre = |(x, y): (usize, usize)| merged.pixel(x + block / 2, y + block / 2);
    assert_close(centre(places[1]), &[object; 3], 0.05, "reference's object");
    for (index, &place) in places.iter().enumerate().filter(|&(i, _)| i != 1) {
        assert_close(
            centre(place),
            &[background; 3],
            0.05,
            &format!("frame {index}'s object"),
        );
    }
}

/// A JPEG-style bracket (8-bit PNGs, no EXIF) fuses to one image at the frames' size, with a
/// brightness between the darkest and the brightest frame.
#[test]
fn jpeg_bracket_fuses() {
    let base = crate::merge::fork_tests::textured_scene(480, 320);
    let transfer = crate::merge::fork_compat::srgb_transfer();
    let folder = tempfile::tempdir().unwrap();
    let gains = [0.25f32, 1.0, 4.0];
    let paths: Vec<String> = gains
        .iter()
        .enumerate()
        .map(|(i, &gain)| {
            let mut shot = base.clone();
            shot.pixels_mut().for_each(|p| {
                p.0 = p.0.map(|v| {
                    let linear = transfer.decode(f32::from(v) / 255.0) * gain;
                    (transfer.encode(linear.min(1.0)) * 255.0).round() as u8
                })
            });
            let path = folder.path().join(format!("bracket{i}.png"));
            shot.save(&path).unwrap();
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
    let mut session = build_session(&paths, &context, 1024).unwrap();
    assert!(matches!(session.merge, Merge::Fusion));
    let output = session
        .render(&serde_json::json!({ "autoCrop": false }), &context)
        .unwrap();
    let image = output.image;
    assert_eq!((image.width, image.height), (480, 320));
    assert!(image.data.iter().all(|v| v.is_finite()));

    let mean = |data: &[f32]| data.iter().map(|&v| f64::from(v)).sum::<f64>() / data.len() as f64;
    let frame_means: Vec<f64> = session
        .frames
        .iter()
        .map(|f| mean(&f.preview.data))
        .collect();
    let fused = mean(&image.data);
    println!("frame means {frame_means:?}, fused {fused:.4}");
    assert!(
        frame_means[0] < fused && fused < frame_means[2],
        "fused {fused} outside {frame_means:?}"
    );
}
