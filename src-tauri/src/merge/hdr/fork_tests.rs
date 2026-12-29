//! The fork's checks of the HDR merge (`PHOTO_MERGE_PLAN.md`, "Tests"), kept apart from
//! upstream's files so later ports can be checked against them.

use super::*;
use crate::merge::dng::{DngDescription, encode_linear_dng};
use crate::merge::fork_tests::with_context;

const LEVELS: [Deghost; 3] = [Deghost::Low, Deghost::Medium, Deghost::High];

/// A sensor's view of `scene` (linear radiance) at `exposure`: every channel clips at 1.0.
fn frame(scene: &Raster, exposure: f64) -> (Frame, Source) {
    let gain = exposure as f32;
    let image = map_pixels(scene, 3, |p, o| {
        for c in 0..3 {
            o[c] = (p[c] * gain).min(1.0);
        }
    });
    let detection = map_pixels(&image, 1, |p, o| o[0] = luminance(p));
    let frame = Frame {
        path: format!("frame-{exposure}.raw"),
        exposure,
        transform: Matrix3::identity(),
        measured: image.clone(),
        valid: vec![1.0; scene.width * scene.height],
        preview: image.clone(),
    };
    let measured = image;
    (
        frame,
        Source {
            measured,
            detection,
        },
    )
}

/// A session on `scenes` shot at `exposures` (darkest first) as RAW scene data, without a GPU
/// (ghost masks only). Its merged preview is in the reference frame's units.
fn bracket_session(scenes: &[Raster], exposures: &[f64]) -> HdrSession {
    let (mut frames, sources): (Vec<Frame>, Vec<Source>) = scenes
        .iter()
        .zip(exposures)
        .map(|(scene, &exposure)| frame(scene, exposure))
        .unzip();
    let reference = (frames.len() - 1) / 2;
    let size = (scenes[0].width, scenes[0].height);
    let radiance = Radiance::measure(&mut frames, sources, reference, None);
    let coverage: Vec<&[f32]> = frames.iter().map(|f| f.valid.as_slice()).collect();
    let common_area = CommonArea::new(&coverage, size, size);
    HdrSession {
        frames,
        reference,
        merge: Merge::Radiance(Box::new(radiance)),
        rendition: Rendition::Display,
        width: size.0,
        height: size.1,
        common_area,
        unaligned: 0,
        name_source: String::new(),
        merged_preview: None,
    }
}

fn radiance(session: &HdrSession) -> &Radiance {
    match &session.merge {
        Merge::Radiance(radiance) => radiance,
        Merge::Fusion => panic!("expected a RAW merge"),
    }
}

/// The part of the frames' pixels that `deghost` leaves out.
fn left_out(session: &mut HdrSession, deghost: Deghost) -> f32 {
    session.set_deghost(deghost);
    let masks = &radiance(session).ghosts.masks;
    let shares = masks
        .iter()
        .flatten()
        .map(|m| m.data.iter().sum::<f32>() / m.data.len() as f32);
    shares.sum::<f32>() / masks.len() as f32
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

    let scenes = [scene.clone(), scene.clone(), scene.clone()];
    let mut session = bracket_session(&scenes, &[0.25, 1.0, 4.0]);
    for deghost in [Deghost::None].into_iter().chain(LEVELS) {
        session.set_deghost(deghost);
        let merged = session.merge_preview();
        for x in (0..width).step_by(13) {
            let expected = scene.pixel(x, height / 2);
            assert_close(
                merged.pixel(x, height / 2),
                expected,
                0.02,
                &format!("{deghost:?}, x {x}, radiance {:.3}", expected[0]),
            );
        }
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

const BRACKET: [f64; 3] = [0.25, 1.0, 4.0];
const BACKGROUND: f32 = 0.15;
const BLOCK: usize = 24;
/// Where the moving object sits in each frame of the bracket.
const PLACES: [(usize, usize); 3] = [(16, 36), (68, 36), (120, 36)];

/// A plain 160 × 96 scene per frame, the `object` in a different place in each.
fn scenes_with_moving_object(object: f32) -> [Raster; 3] {
    let (width, height) = (160usize, 96usize);
    PLACES.map(|(ox, oy)| {
        let data = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                let inside = (ox..ox + BLOCK).contains(&x) && (oy..oy + BLOCK).contains(&y);
                [if inside { object } else { BACKGROUND }; 3]
            })
            .collect();
        Raster::from_data(width, height, 3, data)
    })
}

/// Ghost: a dark object sits in a different place in each frame of a −2/0/+2 EV bracket. With
/// Deghost on, the merge shows it only where the reference frame has it, and plain background
/// elsewhere; with None the brightest frame's object stays visible, as nothing is left out.
#[test]
fn moved_object_comes_from_the_reference_frame() {
    let object = 0.05f32;
    let mut session = bracket_session(&scenes_with_moving_object(object), &BRACKET);
    let centre = |merged: &Raster, (x, y): (usize, usize)| {
        <[f32; 3]>::try_from(merged.pixel(x + BLOCK / 2, y + BLOCK / 2)).unwrap()
    };

    let ghosted = session.merge_preview();
    assert!(centre(&ghosted, PLACES[2])[1] < 0.7 * BACKGROUND);

    for deghost in LEVELS {
        session.set_deghost(deghost);
        let merged = session.merge_preview();
        let at = |what: &str| format!("{deghost:?}: {what}");
        assert_close(
            &centre(&merged, PLACES[1]),
            &[object; 3],
            0.05,
            &at("reference's object"),
        );
        for index in [0, 2] {
            assert_close(
                &centre(&merged, PLACES[index]),
                &[BACKGROUND; 3],
                0.05,
                &at(&format!("frame {index}'s object")),
            );
        }
    }

    session.set_deghost(Deghost::None);
    assert_eq!(session.merge_preview().data, ghosted.data);
}

/// Each Deghost Amount reacts to fainter differences than the one before.
#[test]
fn stronger_deghosting_catches_fainter_movement() {
    let caught = |ratio: f32| {
        let mut session = bracket_session(&scenes_with_moving_object(BACKGROUND * ratio), &BRACKET);
        LEVELS.map(|deghost| left_out(&mut session, deghost) > 0.0)
    };
    assert_eq!(caught(1.1), [false, false, false]);
    assert_eq!(caught(1.23), [false, false, true]);
    assert_eq!(caught(1.4), [false, true, true]);
    assert_eq!(caught(2.0), [true, true, true]);
}

/// Noise is not movement: a still scene with a high-ISO frame's noise keeps nearly every pixel of
/// every frame, even at High.
#[test]
fn noise_is_not_taken_for_movement() {
    let (width, height) = (320usize, 200usize);
    let mut seed = 0x1234_5678_u32;
    let mut noise = || {
        // Close to a normal distribution with standard deviation 1.
        let uniform = (0..12).map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % 10_000) as f32 / 10_000.0
        });
        uniform.sum::<f32>() - 6.0
    };
    let scenes: Vec<Raster> = BRACKET
        .iter()
        .map(|&exposure| {
            let gain = exposure as f32;
            let data = (0..width * height * 3)
                .map(|i| {
                    let light = 0.01 * 40f32.powf((i / 3 % width) as f32 / width as f32) * gain;
                    let recorded = light + noise() * (0.0001 * light + 0.001f32.powi(2)).sqrt();
                    recorded.max(0.0) / gain
                })
                .collect();
            Raster::from_data(width, height, 3, data)
        })
        .collect();
    let mut session = bracket_session(&scenes, &BRACKET);
    let shares = LEVELS.map(|deghost| left_out(&mut session, deghost));
    println!("left out (Low, Medium, High): {shares:?}");
    assert!(shares.iter().all(|&share| share < 0.01), "{shares:?}");
}

/// The overlay is red where a frame was left out and leaves the rest of the picture alone, also
/// in a cropped preview; without deghosting there is none.
#[test]
fn overlay_marks_the_deghosted_areas() {
    let mut session = bracket_session(&scenes_with_moving_object(0.05), &BRACKET);
    let none = session.preview(&serde_json::json!({}), 1024).unwrap();
    assert!(none.can_deghost && none.overlay_base64.is_none());
    let medium = session
        .preview(&serde_json::json!({ "deghost": "medium" }), 1024)
        .unwrap();
    assert!(medium.overlay_base64.is_some());

    let rect = Rect {
        x: 10,
        y: 6,
        width: 140,
        height: 80,
    };
    let gray = image::Rgb([100u8; 3]);
    let picture = RgbImage::from_pixel(rect.width as u32, rect.height as u32, gray);
    let overlay = radiance(&session).overlay(&picture, &rect, (160, 96));
    let at = |x: usize, y: usize| overlay.get_pixel((x - rect.x) as u32, (y - rect.y) as u32);
    for (x, y) in [PLACES[0], PLACES[2]] {
        let [r, g, b] = at(x + BLOCK / 2, y + BLOCK / 2).0;
        assert!(r > 180 && g < 60 && b < 60, "({x}, {y}): {r} {g} {b}");
    }
    assert_eq!(at(50, 80), &gray);
}

/// What is saved is measured at a fixed size: the same bracket saves the same pixels whatever
/// size the dialog's preview has.
#[test]
fn saved_hdr_does_not_depend_on_the_preview_size() {
    let scene =
        crate::merge::fork_tests::linear(&crate::merge::fork_tests::textured_scene(1800, 700));
    let folder = tempfile::tempdir().unwrap();
    let paths: Vec<String> = (0..3)
        .map(|i| {
            let gain = 0.25 * 4f32.powi(i);
            let mut shot = map_pixels(&scene, 3, |p, o| {
                for c in 0..3 {
                    o[c] = (p[c] * gain).min(1.0);
                }
            });
            // A block that moves from frame to frame.
            let left = 300 + 400 * i as usize;
            for y in 200..360 {
                let row = shot.index(left, y);
                shot.data[row..row + 160 * 3].fill(0.02 * gain);
            }
            let description = DngDescription {
                make: "",
                model: "",
                baseline_exposure: 0.0,
                coverage: None,
            };
            let path = folder.path().join(format!("bracket{i}.dng"));
            std::fs::write(&path, encode_linear_dng(&shot, &description).unwrap()).unwrap();
            path.to_string_lossy().into_owned()
        })
        .collect();

    let settings = serde_json::json!({ "deghost": "medium" });
    let saved = |preview_dimension: usize| {
        let mut output = None;
        with_context(|context| {
            let mut session = build_session(&paths, context, preview_dimension).unwrap();
            let preview = session.preview(&settings, preview_dimension).unwrap();
            assert!(preview.overlay_base64.is_some());
            output = Some(session.render(&settings, context).unwrap().image);
        });
        output.unwrap()
    };
    let (small, large) = (saved(1024), saved(4096));
    assert_eq!((small.width, small.height), (large.width, large.height));
    for image in [&small, &large] {
        let broken = image.data.iter().filter(|v| !v.is_finite()).count();
        assert_eq!(broken, 0, "values that are not numbers");
    }
    // The frames add up in the order they finish loading, so the last bits may differ.
    let difference = small
        .data
        .iter()
        .zip(&large.data)
        .map(|(a, b)| (a - b).abs() / a.abs().max(1e-3))
        .fold(0.0f32, f32::max);
    println!("largest relative difference: {difference:e}");
    assert!(difference < 1e-5, "{difference:e}");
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
    // Exposure fusion has no deghosting, so the dialog offers none and the option changes nothing.
    let preview = session
        .preview(&serde_json::json!({ "deghost": "high" }), 1024)
        .unwrap();
    assert!(!preview.can_deghost && preview.overlay_base64.is_none());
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
