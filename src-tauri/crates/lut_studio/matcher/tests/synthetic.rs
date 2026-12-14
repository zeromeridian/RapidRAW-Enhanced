//! M5 acceptance (docs/PLAN.md): synthetic tests recover known params, and
//! five frames match in under 5 s.
//!
//! "Photos" here are generated: clusters of skin, sky, foliage, neutrals and
//! other colours with spread in lightness, chroma and hue, mixed in
//! different proportions per frame, so references and sources show
//! different content. References are sources graded with a known Grade;
//! the matcher must find a Grade that does the same.

use engine::color::{Rgb, lch_to_lab, oklab_to_srgb, srgb_to_oklab};
use engine::grade::Grade;
use matcher::measure::usable;
use matcher::{MatchError, Options, suggest};
use project::layer::GradeParams;
use serde_json::{Value, json};
use std::time::Instant;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
}

/// Clusters: OKLCh centre [L, C, h] and spread.
const CLUSTERS: [([f64; 3], [f64; 3]); 8] = [
    ([0.70, 0.07, 55.0], [0.12, 0.025, 10.0]), // skin
    ([0.72, 0.08, 240.0], [0.12, 0.03, 12.0]), // sky
    ([0.50, 0.10, 135.0], [0.15, 0.04, 15.0]), // foliage
    ([0.55, 0.01, 0.0], [0.35, 0.01, 180.0]),  // neutrals
    ([0.25, 0.02, 60.0], [0.1, 0.015, 90.0]),  // shadows
    ([0.55, 0.15, 25.0], [0.12, 0.04, 8.0]),   // reds
    ([0.80, 0.12, 95.0], [0.1, 0.04, 10.0]),   // yellows
    ([0.45, 0.09, 300.0], [0.12, 0.03, 15.0]), // purples
];

fn photo(seed: u64, mix: [f64; 8], pixels: usize) -> Vec<Rgb> {
    let mut rng = Rng(seed);
    let total: f64 = mix.iter().sum();
    let mut out = Vec::with_capacity(pixels);
    while out.len() < pixels {
        let mut pick = rng.next() * total;
        let mut k = 0;
        while pick > mix[k] && k < 7 {
            pick -= mix[k];
            k += 1;
        }
        let ([l, c, h], [sl, sc, sh]) = CLUSTERS[k];
        let lch = [
            l + rng.range(-sl, sl),
            (c + rng.range(-sc, sc)).max(0.0),
            h + rng.range(-sh, sh),
        ];
        let rgb = oklab_to_srgb(lch_to_lab(lch));
        if usable(rgb) {
            out.push(rgb);
        }
    }
    out
}

const MIXES: [[f64; 8]; 7] = [
    [3.0, 2.0, 2.0, 3.0, 2.0, 1.0, 1.0, 0.5],
    [1.0, 3.0, 1.0, 2.0, 1.0, 0.5, 1.0, 1.0],
    [2.0, 1.0, 3.0, 2.0, 3.0, 1.0, 0.5, 0.5],
    [4.0, 1.0, 1.0, 3.0, 1.0, 1.0, 1.0, 1.0],
    [1.0, 2.0, 2.0, 4.0, 2.0, 0.5, 2.0, 0.5],
    [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0],
    [1.5, 1.0, 2.5, 3.0, 1.5, 1.0, 1.0, 1.0],
];

fn grade(params: &Value) -> Grade {
    let gp: GradeParams = serde_json::from_value(params.clone()).unwrap();
    Grade::new(&gp).unwrap()
}

fn apply(g: &Grade, px: &[Rgb]) -> Vec<Rgb> {
    px.iter()
        .map(|&c| g.eval(c).map(|v| v.clamp(0.0, 1.0)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Scene {
    /// Sources are the very pixels the references were graded from.
    Exact,
    /// Other frames with the same content mixes.
    Same,
    /// Frames with other content mixes.
    Different,
}

/// References: frames with mixes 0–2 graded by `known`. Sources per
/// [`Scene`]. Returns the known grade, the suggestion and a held-out frame.
fn run_with(
    known: &Value,
    options: &Options,
    scene: Scene,
) -> (Grade, matcher::Suggestion, Vec<Rgb>) {
    let g = grade(known);
    // Small enough that the fitter uses every source pixel.
    let n = matcher::MAX_SOURCE / 3;
    let originals: Vec<Vec<Rgb>> = (0..3)
        .map(|i| photo(100 + i, MIXES[i as usize], n))
        .collect();
    let refs: Vec<Vec<Rgb>> = originals.iter().map(|f| apply(&g, f)).collect();
    let sources: Vec<Vec<Rgb>> = match scene {
        Scene::Exact => originals,
        Scene::Same => (0..3)
            .map(|i| photo(200 + i, MIXES[i as usize], n))
            .collect(),
        Scene::Different => (3..5)
            .map(|i| photo(200 + i, MIXES[i as usize], n))
            .collect(),
    };
    let s = suggest(&refs, &sources, options).unwrap();
    (g, s, photo(999, MIXES[5], 5000))
}

fn run(known: &Value, options: &Options) -> (Grade, matcher::Suggestion, Vec<Rgb>) {
    run_with(known, options, Scene::Exact)
}

/// Mean OKLab distance between two grades on a frame (×100 ≈ ΔE).
fn look_error(a: &Grade, b: &Grade, px: &[Rgb]) -> f64 {
    let d: f64 = px
        .iter()
        .map(|&c| {
            let (x, y) = (
                srgb_to_oklab(a.eval(c).map(|v| v.clamp(0.0, 1.0))),
                srgb_to_oklab(b.eval(c).map(|v| v.clamp(0.0, 1.0))),
            );
            ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
        })
        .sum();
    d / px.len() as f64
}

fn check(known: Value, limit: f64) -> Value {
    let (g, s, test) = run(&known, &Options::default());
    let err = look_error(&g, &grade(&s.params), &test);
    let none = look_error(&g, &grade(&json!({})), &test);
    eprintln!(
        "known {known}\n  suggested {}\n  score {:.2} -> {:.2}, look error {:.4} (doing nothing: {:.4})",
        s.params, s.score_before, s.score_after, err, none
    );
    assert!(
        s.score_after < s.score_before,
        "the fit must improve the score"
    );
    assert!(err < limit, "look error {err:.4} over {limit}");
    assert!(
        err < none * 0.35,
        "must recover most of the look: {err:.4} vs {none:.4}"
    );
    s.params
}

fn hue_near(v: &Value, target: f64, tol: f64) -> bool {
    let h = v.as_f64().unwrap();
    ((h - target + 540.0).rem_euclid(360.0) - 180.0).abs() < tol
}

#[test]
fn recovers_zone_tints() {
    let p = check(
        json!({"wheels": {"shadows": {"hue": 220, "strength": 30}, "highlights": {"hue": 70, "strength": 25}}}),
        0.008,
    );
    let w = &p["wheels"];
    assert!(hue_near(&w["shadows"]["hue"], 220.0, 20.0), "{w}");
    assert!(hue_near(&w["highlights"]["hue"], 70.0, 20.0), "{w}");
    assert!(
        (w["shadows"]["strength"].as_f64().unwrap() - 30.0).abs() < 10.0,
        "{w}"
    );
}

#[test]
fn recovers_hue_and_saturation() {
    let p = check(
        json!({"saturation": 20, "hsl": {"green": {"hue": 50}, "blue": {"saturation": -30}}}),
        0.01,
    );
    assert!(
        (p["hsl"]["green"]["hue"].as_f64().unwrap() - 50.0).abs() < 20.0,
        "{p}"
    );
}

#[test]
fn recovers_tone() {
    check(
        json!({"curves": {"luma": [[0, 20], [128, 145], [255, 238]]}}),
        0.01,
    );
}

#[test]
fn recovers_a_combined_look() {
    check(
        json!({"saturation": -15, "contrast": 0,
            "wheels": {"shadows": {"hue": 200, "strength": 25}, "highlights": {"hue": 60, "strength": 20}},
            "hsl": {"orange": {"hue": -20}, "green": {"saturation": -35}},
            "curves": {"luma": [[0, 12], [128, 132], [255, 245]]}}),
        0.012,
    );
}

#[test]
fn same_look_suggests_almost_nothing() {
    // Different content passes partly for a grade (a frame with more
    // foliage looks "greener"): about 1 ΔE on average here, the price of
    // matching statistics rather than the same pixels.
    for (scene, limit) in [
        (Scene::Exact, 0.001),
        (Scene::Same, 0.005),
        (Scene::Different, 0.015),
    ] {
        let (_, s, test) = run_with(&json!({}), &Options::default(), scene);
        let err = look_error(&grade(&json!({})), &grade(&s.params), &test);
        eprintln!("identity ({scene:?}): {} error {err:.4}", s.params);
        assert!(err < limit, "{scene:?}: {err:.4} {}", s.params);
    }
}

#[test]
fn same_kind_of_scene_gets_most_of_the_look() {
    let known = json!({"saturation": 15,
        "wheels": {"shadows": {"hue": 220, "strength": 30}, "highlights": {"hue": 70, "strength": 25}},
        "hsl": {"green": {"hue": 50}}});
    let (g, s, test) = run_with(&known, &Options::default(), Scene::Same);
    let err = look_error(&g, &grade(&s.params), &test);
    let none = look_error(&g, &grade(&json!({})), &test);
    eprintln!(
        "same scene: {} error {err:.4} (doing nothing {none:.4})",
        s.params
    );
    assert!(err < none * 0.5, "{err:.4} vs {none:.4}");
}

#[test]
fn different_scenes_still_get_most_of_the_look() {
    let known = json!({"saturation": -10,
        "wheels": {"shadows": {"hue": 200, "strength": 30}, "highlights": {"hue": 60, "strength": 25}},
        "curves": {"luma": [[0, 15], [128, 135], [255, 242]]}});
    let (g, s, test) = run_with(&known, &Options::default(), Scene::Different);
    let err = look_error(&g, &grade(&s.params), &test);
    let none = look_error(&g, &grade(&json!({})), &test);
    eprintln!(
        "different scenes: {} error {err:.4} (doing nothing {none:.4})",
        s.params
    );
    assert!(err < none * 0.6, "{err:.4} vs {none:.4}");
}

#[test]
fn locked_tone_leaves_the_curve_alone() {
    let known = json!({"curves": {"luma": [[0, 30], [128, 150], [255, 230]]},
        "wheels": {"midtones": {"hue": 40, "strength": 20}}});
    let (_, s, _) = run(&known, &Options { lock_tone: true });
    assert!(s.params.get("curves").is_none(), "{}", s.params);
    assert!(
        s.report
            .iter()
            .filter(|r| r.kind == matcher::measure::Kind::Tone)
            .all(|r| !r.fitted)
    );
}

#[test]
fn same_input_same_suggestion() {
    let known = json!({"wheels": {"shadows": {"hue": 220, "strength": 30}}});
    let (_, a, _) = run(&known, &Options::default());
    let (_, b, _) = run(&known, &Options::default());
    assert_eq!(a.params, b.params);
}

#[test]
fn no_photos_uses_the_neutral_source() {
    let g = grade(&json!({"wheels": {"midtones": {"hue": 60, "strength": 30}}}));
    let refs: Vec<Vec<Rgb>> = (0..2)
        .map(|i| apply(&g, &photo(300 + i, MIXES[i as usize], 20_000)))
        .collect();
    let s = suggest(&refs, &[], &Options::default()).unwrap();
    eprintln!("neutral source: {}", s.params);
    assert!(s.score_after < s.score_before);
    // A warm midtone wheel shows up as a warm wheel.
    let mid = &s.params["wheels"]["midtones"];
    assert!(hue_near(&mid["hue"], 60.0, 40.0), "{}", s.params);
}

#[test]
fn errors() {
    assert_eq!(
        suggest(&[], &[], &Options::default()).unwrap_err(),
        MatchError::NoReferences
    );
    let white = vec![[1.0; 3]; 10_000];
    assert_eq!(
        suggest(&[photo(1, MIXES[0], 2000), white], &[], &Options::default()).unwrap_err(),
        MatchError::Clipped(1)
    );
}

#[test]
fn five_frames_in_under_five_seconds() {
    // 512 × 341, the plan's measurement size.
    let g = grade(
        &json!({"saturation": 10, "wheels": {"shadows": {"hue": 210, "strength": 25}},
        "hsl": {"orange": {"hue": -15}}, "curves": {"luma": [[0, 10], [128, 135], [255, 245]]}}),
    );
    let refs: Vec<Vec<Rgb>> = (0..5)
        .map(|i| apply(&g, &photo(400 + i, MIXES[i as usize], 512 * 341)))
        .collect();
    let sources: Vec<Vec<Rgb>> = (5..7)
        .map(|i| photo(500 + i, MIXES[i as usize], 512 * 341))
        .collect();
    let t = Instant::now();
    let s = suggest(&refs, &sources, &Options::default()).unwrap();
    let secs = t.elapsed().as_secs_f64();
    eprintln!(
        "5 frames: {secs:.2} s, score {:.2} -> {:.2}",
        s.score_before, s.score_after
    );
    assert!(secs < 5.0, "{secs:.2} s");
}
