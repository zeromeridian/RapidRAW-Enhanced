//! Reference matching: measures a group of reference stills, takes the user's preview photos as
//! they look through the current layers, and fits a Grade layer that takes them towards the
//! stills (`matcher::suggest_until`). Adapted from Huebend's `src-tauri/src/matching.rs`
//! (`SOURCE.md`): the stills and photos arrive rendered by ThisIsRAW (`render.rs`) instead of
//! decoded here, a match can be stopped, and the report carries numbers and codes
//! (`words::tint`, `words::band`) that the UI words. All colour maths stays in the core.

use super::render::rgba16_bytes;
use super::words::{self, BandColour, Tint};
use cube_io::Cube;
use engine::Look;
use engine::color::Rgb;
use image::imageops::{self, FilterType};
use matcher::measure::layout;
use matcher::{MatchError, Options, Row as ReportRow};
use project::Project;
use project::layer::HSL_BAND_COLOURS;
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;

/// Longest edge of the before/after strip's thumbnails.
pub const STRIP_EDGE: u32 = 200;
/// Pixels taken from each preview photo before it goes through the look (the matcher uses at
/// most `matcher::MAX_SOURCE` in all).
const SOURCE_PER_PHOTO: usize = 6000;
/// The group of a reference saved without one (as `model.ts` reads it).
pub const DEFAULT_GROUP: &str = "References";

/// A reference still: `{"path": …, "group": …}` in the project's `references`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub path: String,
    pub group: String,
}

pub fn references(project: &Project) -> Vec<Reference> {
    project
        .references
        .iter()
        .filter_map(|v| {
            Some(Reference {
                path: v.get("path")?.as_str()?.to_string(),
                group: v
                    .get("group")
                    .and_then(Value::as_str)
                    .filter(|g| !g.is_empty())
                    .unwrap_or(DEFAULT_GROUP)
                    .to_string(),
            })
        })
        .collect()
}

/// The paths of one group's references.
pub fn paths_in(project: &Project, group: &str) -> Vec<String> {
    references(project)
        .into_iter()
        .filter(|r| r.group == group)
        .map(|r| r.path)
        .collect()
}

/// A reference still as rendered: its file name, and its colours, or `None` when it could not be
/// rendered (gone, or not an image).
pub struct Still {
    pub name: String,
    pub pixels: Option<Vec<Rgb>>,
}

/// One report line: the references' value, the photos now and with the suggestion.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Row<T> {
    /// The zone (`shadows`…), band (`red`…) or measure (`colourPeak`, `black`, `middle`,
    /// `white`).
    pub label: &'static str,
    pub target: Option<T>,
    pub before: Option<T>,
    pub after: Option<T>,
    /// Whether the suggestion comes close to the references (fitted rows with both values only).
    pub close: Option<bool>,
    /// The references disagree on it, so it counted for half.
    pub low_confidence: bool,
    /// False for tone when it was locked, or for anything but tints without photos of the user's.
    pub fitted: bool,
}

/// The report grouped: tints per zone, hue and colour per band the references have, then colour
/// peak and tone.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub tints: Vec<Row<Tint>>,
    pub bands: Vec<Row<BandColour>>,
    /// Colour peak and tone, as measured (0–1).
    pub overall: Vec<Row<f64>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MatchView {
    pub group: String,
    /// The suggested Grade layer's params (`.lutproj` JSON).
    pub params: Value,
    pub report: Report,
    /// The difference to the references (0 = matches), before and after.
    pub score_before: f64,
    pub score_after: f64,
    /// No preview photo could be used: only tints were matched.
    pub neutral_source: bool,
    pub references: usize,
    pub photos: usize,
    /// File names of references that couldn't be rendered.
    pub skipped: Vec<String>,
    pub millis: u64,
}

/// How a match ended.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MatchOutcome {
    Matched(Box<MatchView>),
    /// The group has no references.
    NoReferences,
    /// None of the group's references could be rendered.
    Unreadable {
        skipped: Vec<String>,
    },
    /// A reference is almost all pure black or white.
    Clipped {
        name: String,
    },
    /// Cancelled, or replaced by a newer match.
    Stopped,
}

/// Tolerances for "close": tint strength 3 (0.003 OKLab), hue 5°, band colour 0.015, tone and
/// colour peak 0.03.
const CLOSE_TINT: f64 = 0.003;
const CLOSE_HUE: f64 = 5.0;
const CLOSE_CHROMA: f64 = 0.015;
const CLOSE_TONE: f64 = 0.03;

fn close_of(fitted: bool, gaps: &[(Option<f64>, Option<f64>, f64)]) -> Option<bool> {
    if !fitted {
        return None;
    }
    let mut worst: f64 = 0.0;
    for &(t, a, close) in gaps {
        worst = worst.max((t? - a?).abs() / close);
    }
    Some(worst <= 1.0)
}

/// The matcher's report, grouped ([`Report`]).
pub fn group_report(report: &[ReportRow]) -> Report {
    let keys = layout();
    let get = |key: &str| {
        report
            .iter()
            .zip(&keys)
            .find(|(_, e)| e.key == key)
            .map(|(r, _)| r)
    };
    let mut tints = Vec::new();
    for zone in ["shadows", "midtones", "highlights"] {
        let (Some(a), Some(b)) = (get(&format!("{zone}.a")), get(&format!("{zone}.b"))) else {
            continue;
        };
        let gap = match (a.target, b.target, a.after, b.after) {
            (Some(ta), Some(tb), Some(aa), Some(ab)) => Some((ta - aa).hypot(tb - ab)),
            _ => None,
        };
        tints.push(Row {
            label: zone,
            target: words::tint(a.target, b.target),
            before: words::tint(a.before, b.before),
            after: words::tint(a.after, b.after),
            close: close_of(a.fitted, &[(gap, Some(0.0), CLOSE_TINT)]),
            low_confidence: a.low_confidence || b.low_confidence,
            fitted: a.fitted,
        });
    }
    let mut bands = Vec::new();
    for (i, (name, _)) in HSL_BAND_COLOURS.iter().enumerate() {
        let (Some(h), Some(c)) = (get(&format!("{name}.hue")), get(&format!("{name}.chroma")))
        else {
            continue;
        };
        if h.target.is_none() {
            continue;
        }
        let hue_gap = match (h.target, h.after) {
            (Some(t), Some(a)) => Some(((t - a + 540.0).rem_euclid(360.0) - 180.0).abs()),
            _ => None,
        };
        bands.push(Row {
            label: name,
            target: words::band(i, h.target, c.target),
            before: words::band(i, h.before, c.before),
            after: words::band(i, h.after, c.after),
            close: close_of(
                h.fitted,
                &[
                    (hue_gap, Some(0.0), CLOSE_HUE),
                    (c.target, c.after, CLOSE_CHROMA),
                ],
            ),
            low_confidence: h.low_confidence || c.low_confidence,
            fitted: h.fitted,
        });
    }
    let mut overall = Vec::new();
    for (key, label) in [
        ("ceiling", "colourPeak"),
        ("L.p1", "black"),
        ("L.p50", "middle"),
        ("L.p99", "white"),
    ] {
        if let Some(r) = get(key) {
            overall.push(Row {
                label,
                target: r.target,
                before: r.before,
                after: r.after,
                close: close_of(r.fitted, &[(r.target, r.after, CLOSE_TONE)]),
                low_confidence: r.low_confidence,
                fitted: r.fitted,
            });
        }
    }
    Report {
        tints,
        bands,
        overall,
    }
}

/// The look as it is, at full intensity: what the suggestion is added after.
fn current_look(project: &Project, base: Option<Arc<Cube>>) -> Result<Look, String> {
    let mut p = project.clone();
    p.intensity = 1.0;
    Look::compile_with_base(&p, base).map_err(|e| e.to_string())
}

/// Matches `group` from its rendered `stills`, with the preview `photos` (as the LUT reads them)
/// through the current layers as the "before". `stop` ends it early.
pub fn match_group(
    project: &Project,
    base: Option<Arc<Cube>>,
    group: &str,
    lock_tone: bool,
    stills: Vec<Still>,
    photos: &[Vec<Rgb>],
    stop: &dyn Fn() -> bool,
) -> Result<MatchOutcome, String> {
    let t0 = Instant::now();
    if stills.is_empty() {
        return Ok(MatchOutcome::NoReferences);
    }
    let mut frames = Vec::new();
    let mut names = Vec::new();
    let mut skipped = Vec::new();
    for still in stills {
        match still.pixels {
            Some(pixels) => {
                frames.push(pixels);
                names.push(still.name);
            }
            None => skipped.push(still.name),
        }
    }
    if frames.is_empty() {
        return Ok(MatchOutcome::Unreadable { skipped });
    }
    let look = current_look(project, base)?;
    let sources: Vec<Vec<Rgb>> = photos
        .iter()
        .map(|px| {
            let stride = px.len().div_ceil(SOURCE_PER_PHOTO).max(1);
            px.iter().step_by(stride).map(|&c| look.eval(c)).collect()
        })
        .collect();
    let s = match matcher::suggest_until(&frames, &sources, &Options { lock_tone }, stop) {
        Ok(s) => s,
        Err(MatchError::Clipped(i)) => {
            return Ok(MatchOutcome::Clipped {
                name: names[i].clone(),
            });
        }
        Err(MatchError::Stopped) => return Ok(MatchOutcome::Stopped),
        Err(other) => return Err(other.to_string()),
    };
    Ok(MatchOutcome::Matched(Box::new(MatchView {
        group: group.to_string(),
        report: group_report(&s.report),
        params: s.params,
        score_before: s.score_before,
        score_after: s.score_after,
        neutral_source: s.neutral_source,
        references: frames.len(),
        photos: if s.neutral_source { 0 } else { sources.len() },
        skipped,
        millis: t0.elapsed().as_millis() as u64,
    })))
}

/// The project with the suggestion added as a Grade layer at the end.
pub fn with_suggestion(project: &Project, params: &Value) -> Project {
    let mut p = project.clone();
    p.layers.push(json!({
        "type": "grade", "id": "suggestion", "name": "Suggested", "enabled": true,
        "opacity": 1.0, "params": params,
    }));
    p
}

/// A photo's colours scaled to fit [`STRIP_EDGE`].
fn thumbnail(width: u32, height: u32, pixels: &[Rgb]) -> image::Rgb32FImage {
    let image = image::Rgb32FImage::from_fn(width, height, |x, y| {
        image::Rgb(pixels[(y * width + x) as usize].map(|v| v as f32))
    });
    if width.max(height) <= STRIP_EDGE {
        return image;
    }
    let scale = f64::from(STRIP_EDGE) / f64::from(width.max(height));
    let size = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    imageops::resize(&image, size(width), size(height), FilterType::Triangle)
}

/// The before/after strip: each preview photo (`(width, height, colours)` as the LUT reads them),
/// small, through the look as it is and with the suggestion. `[count u32 LE]`, then per photo two
/// images (now, with the suggestion), each as [`rgba16_bytes`].
pub fn strip(
    project: &Project,
    base: Option<Arc<Cube>>,
    params: &Value,
    photos: &[(u32, u32, Vec<Rgb>)],
) -> Result<Vec<u8>, String> {
    let now = Look::compile_with_base(project, base.clone()).map_err(|e| e.to_string())?;
    let then = Look::compile_with_base(&with_suggestion(project, params), base)
        .map_err(|e| e.to_string())?;
    let mut out = (photos.len() as u32).to_le_bytes().to_vec();
    for (width, height, pixels) in photos {
        let small = thumbnail(*width, *height, pixels);
        for look in [&now, &then] {
            let graded = image::ImageBuffer::from_fn(small.width(), small.height(), |x, y| {
                let [r, g, b] = look
                    .eval(small.get_pixel(x, y).0.map(f64::from))
                    .map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16);
                image::Rgba([r, g, b, u16::MAX])
            });
            out.extend(rgba16_bytes(&graded, false));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::color::{lch_to_lab, oklab_to_srgb};

    /// A small "photo" with a spread of colours, pushed warm by `warm` (Huebend's test photo).
    fn photo(warm: f64) -> Vec<Rgb> {
        let (w, h) = (96u32, 64u32);
        let mut out = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let l = 0.25 + 0.6 * f64::from(y) / f64::from(h);
                let c = 0.02 + 0.1 * f64::from((x / 8) % 3) / 2.0;
                let hue = (f64::from(x) * 3.75 + 30.0) % 360.0;
                let mut rgb = oklab_to_srgb(lch_to_lab([l, c, hue]));
                rgb[0] += warm;
                rgb[2] -= warm;
                out.push(rgb.map(|v| v.clamp(0.02, 0.98)));
            }
        }
        out
    }

    fn still(name: &str, pixels: Option<Vec<Rgb>>) -> Still {
        Still {
            name: name.into(),
            pixels,
        }
    }

    fn matched(outcome: MatchOutcome) -> MatchView {
        match outcome {
            MatchOutcome::Matched(view) => *view,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn references_read_with_a_default_group() {
        let mut p = Project::new("x");
        p.references = vec![
            json!({"path": "a.jpg", "group": "Dusk"}),
            json!({"path": "b.jpg"}),
            json!({"path": "c.jpg", "group": ""}),
            json!({"nope": 1}),
        ];
        let group = |path: &str, group: &str| Reference {
            path: path.into(),
            group: group.into(),
        };
        assert_eq!(
            references(&p),
            vec![
                group("a.jpg", "Dusk"),
                group("b.jpg", DEFAULT_GROUP),
                group("c.jpg", DEFAULT_GROUP)
            ]
        );
        assert_eq!(paths_in(&p, DEFAULT_GROUP), vec!["b.jpg", "c.jpg"]);
    }

    #[test]
    fn matches_a_warm_group_and_skips_unreadable_stills() {
        let p = Project::new("Match test");
        let stills = vec![
            still("ref1.png", Some(photo(0.06))),
            still("ref2.png", Some(photo(0.07))),
            still("gone.png", None),
        ];
        let m = matched(
            match_group(&p, None, "Warm", false, stills, &[photo(0.0)], &|| false).unwrap(),
        );
        assert_eq!((m.references, m.photos), (2, 1));
        assert_eq!(m.skipped, vec!["gone.png".to_string()]);
        assert!(!m.neutral_source);
        assert!(
            m.score_after < m.score_before,
            "{} -> {}",
            m.score_before,
            m.score_after
        );
        let tints = &m.report.tints;
        assert_eq!(tints.len(), 3);
        assert!(tints.iter().all(|r| r.fitted));
        // A warm cast shows as a warm tint in the references.
        let highlights = tints[2].target.as_ref().unwrap();
        assert!(
            ["red", "orange", "yellow"].contains(&highlights.hue),
            "{highlights:?}"
        );
        assert!(highlights.strength >= 1.0);
        assert!(m.params.get("wheels").is_some(), "{}", m.params);
        // The strip: one photo, now and with the suggestion, each scaled to fit.
        let bytes = strip(&p, None, &m.params, &[(96, 64, photo(0.0))]).unwrap();
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1);
        let w = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        assert_eq!((w, h), (96, 64));
        assert_eq!(bytes.len(), 4 + 2 * (12 + w * h * 8));
    }

    #[test]
    fn no_photos_matches_tints_only() {
        let p = Project::new("x");
        let m = matched(
            match_group(
                &p,
                None,
                "Warm",
                false,
                vec![still("ref.png", Some(photo(0.06)))],
                &[],
                &|| false,
            )
            .unwrap(),
        );
        assert!(m.neutral_source);
        assert_eq!(m.photos, 0);
        let Report {
            tints,
            bands,
            overall,
        } = &m.report;
        assert!(tints.iter().all(|r| r.fitted));
        assert!(bands.iter().all(|r| !r.fitted) && overall.iter().all(|r| !r.fitted));
    }

    #[test]
    fn outcomes_other_than_a_match() {
        let p = Project::new("x");
        let run = |stills, stop: &dyn Fn() -> bool| {
            match_group(&p, None, "G", false, stills, &[], stop).unwrap()
        };
        assert!(matches!(run(vec![], &|| false), MatchOutcome::NoReferences));
        assert!(matches!(
            run(vec![still("gone.png", None)], &|| false),
            MatchOutcome::Unreadable { skipped } if skipped == ["gone.png"]
        ));
        let white = vec![[1.0; 3]; 64 * 64];
        assert!(matches!(
            run(vec![still("ok.png", Some(photo(0.0))), still("white.png", Some(white))], &|| false),
            MatchOutcome::Clipped { name } if name == "white.png"
        ));
        assert!(matches!(
            run(vec![still("ok.png", Some(photo(0.06)))], &|| true),
            MatchOutcome::Stopped
        ));
    }

    #[test]
    fn report_rows_say_whether_they_come_close() {
        let rows: Vec<ReportRow> = layout()
            .iter()
            .map(|e| ReportRow {
                key: e.key.clone(),
                kind: e.kind,
                target: Some(0.5),
                before: Some(0.2),
                after: Some(if e.key == "L.p50" { 0.4 } else { 0.5 }),
                low_confidence: false,
                fitted: e.key != "L.p99",
            })
            .collect();
        let Report {
            tints,
            bands,
            overall,
        } = group_report(&rows);
        assert_eq!((tints.len(), bands.len()), (3, 8));
        assert_eq!(tints[0].close, Some(true));
        let row = |label: &str| overall.iter().find(|r| r.label == label).unwrap();
        assert_eq!(row("middle").close, Some(false));
        assert_eq!(row("white").close, None);
        assert_eq!(row("middle").target, Some(0.5));
    }

    #[test]
    fn outcomes_serialise_with_a_kind() {
        assert_eq!(
            serde_json::to_value(MatchOutcome::Clipped {
                name: "a.jpg".into()
            })
            .unwrap(),
            json!({"kind": "clipped", "name": "a.jpg"})
        );
        assert_eq!(
            serde_json::to_value(MatchOutcome::Stopped).unwrap(),
            json!({"kind": "stopped"})
        );
    }
}
