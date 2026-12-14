//! Reference matching (M5; docs/PLAN.md, "Reference matching"): measures
//! colour in reference frames, takes the frames' consensus and fits a
//! Grade layer that moves the source images there.
//!
//! The source is the user's own preview photos as they look through the
//! current layers (owner's choice, 2026-12-10). Without any, a neutral
//! stand-in ([`neutral_source`]) and only the zone tints are fitted: the
//! rest of the measurements depend on what's in the picture, which a
//! stand-in can't share. The result is ordinary Grade params, so the
//! suggestion stays editable, plus a report per measurement.

pub mod consensus;
pub mod fit;
pub mod measure;

use consensus::{Target, consensus};
use engine::color::Rgb;
use measure::{Kind, layout, measure, usable};

use serde_json::Value;

/// Source pixels used by the fitter, at most, shared between the source
/// images. Each fitter step grades and measures them all.
pub const MAX_SOURCE: usize = 8000;
/// A reference needs this many unclipped pixels.
pub const MIN_PIXELS: usize = 500;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MatchError {
    #[error("add at least one reference image")]
    NoReferences,
    #[error("reference {0} is almost all pure black or white, so there's nothing to measure")]
    Clipped(usize),
    #[error("the match was stopped")]
    Stopped,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Leave tone (black, white, curve) out of the fit.
    pub lock_tone: bool,
}

/// One line of the report.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: String,
    pub kind: Kind,
    /// The references' consensus; `None` when they don't have it.
    pub target: Option<f64>,
    /// The source as it is, and after the suggested grade.
    pub before: Option<f64>,
    pub after: Option<f64>,
    pub low_confidence: bool,
    /// False for tone when it's locked.
    pub fitted: bool,
}

#[derive(Debug, Clone)]
pub struct Suggestion {
    /// Grade layer params (`.lutproj` JSON), rounded to 0.1.
    pub params: Value,
    pub report: Vec<Row>,
    /// Weighted RMS error over the fitted measurements, before and after.
    pub score_before: f64,
    pub score_after: f64,
    /// No usable photo of the user's: the neutral stand-in was used and
    /// only zone tints were fitted.
    pub neutral_source: bool,
}

/// The neutral stand-in: near-greys at every lightness (chroma up to 0.03,
/// all hues), with no tint on average.
pub fn neutral_source() -> Vec<Rgb> {
    use engine::color::{lch_to_lab, oklab_to_srgb};
    let mut out = Vec::new();
    for i in 0..41 {
        let l = 0.08 + 0.86 * i as f64 / 40.0;
        out.push(oklab_to_srgb([l, 0.0, 0.0]));
        for c in [0.012, 0.025] {
            for h in 0..12 {
                out.push(oklab_to_srgb(lch_to_lab([l, c, h as f64 * 30.0])));
            }
        }
    }
    out.retain(|&c| usable(c));
    out
}

/// Each source image's usable pixels, at an even stride, at most
/// [`MAX_SOURCE`] in all. Images with fewer than [`MIN_PIXELS`] are left
/// out; `None` when none is left.
fn sample_sources(sources: &[Vec<Rgb>]) -> Option<Vec<Vec<Rgb>>> {
    let frames: Vec<Vec<Rgb>> = sources
        .iter()
        .map(|s| s.iter().copied().filter(|&c| usable(c)).collect::<Vec<_>>())
        .filter(|f| f.len() >= MIN_PIXELS)
        .collect();
    if frames.is_empty() {
        return None;
    }
    let per = MAX_SOURCE / frames.len();
    Some(
        frames
            .into_iter()
            .map(|f| {
                let stride = f.len().div_ceil(per).max(1);
                f.into_iter().step_by(stride).collect()
            })
            .collect(),
    )
}

/// Fits a Grade layer that takes `sources` (the user's photos through the
/// current look) to the `references`' consensus.
pub fn suggest(
    references: &[Vec<Rgb>],
    sources: &[Vec<Rgb>],
    options: &Options,
) -> Result<Suggestion, MatchError> {
    suggest_until(references, sources, options, &|| false)
}

/// [`suggest`] that gives up with [`MatchError::Stopped`] once `stop`
/// returns true (checked before every fitter step), so a running match can
/// be cancelled.
pub fn suggest_until(
    references: &[Vec<Rgb>],
    sources: &[Vec<Rgb>],
    options: &Options,
    stop: &dyn Fn() -> bool,
) -> Result<Suggestion, MatchError> {
    if references.is_empty() {
        return Err(MatchError::NoReferences);
    }
    let mut frames = Vec::with_capacity(references.len());
    for (i, r) in references.iter().enumerate() {
        if r.iter().filter(|&&c| usable(c)).count() < MIN_PIXELS {
            return Err(MatchError::Clipped(i));
        }
        // Clipped pixels weigh nothing (measure::clip_weight).
        frames.push(measure(r));
    }
    let targets: Vec<Target> = consensus(&frames);
    let sampled = sample_sources(sources);
    let neutral = sampled.is_none();
    let source = sampled.unwrap_or_else(|| vec![neutral_source()]);
    let kinds: Vec<Kind> = fit::GROUPS
        .iter()
        .map(|g| g.0)
        .filter(|&k| !(options.lock_tone && k == Kind::Tone))
        .filter(|&k| !neutral || k == Kind::Zone)
        .collect();

    let p = fit::fit_until(&targets, &source, &kinds, stop).ok_or(MatchError::Stopped)?;
    let params = fit::to_json(&p);
    // The report measures the params as written (rounded), like the app
    // will apply them.
    let before = fit::measure_graded(&fit::grade_from_json(&serde_json::json!({})), &source);
    let after = fit::measure_graded(&fit::grade_from_json(&params), &source);
    let report = layout()
        .into_iter()
        .enumerate()
        .map(|(i, e)| Row {
            fitted: kinds.contains(&e.kind),
            kind: e.kind,
            key: e.key,
            target: targets[i].value,
            before: before[i],
            after: after[i],
            low_confidence: targets[i].low_confidence,
        })
        .collect();
    Ok(Suggestion {
        score_before: fit::score(&targets, &before, &kinds),
        score_after: fit::score(&targets, &after, &kinds),
        params,
        report,
        neutral_source: neutral,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A warm reference: the neutral stand-in pushed towards orange.
    fn warm() -> Vec<Rgb> {
        neutral_source()
            .into_iter()
            .map(|[r, g, b]| [(r + 0.05).min(0.98), g, (b - 0.05).max(0.02)])
            .collect()
    }

    #[test]
    fn a_stopped_match_gives_up() {
        let refs = vec![warm()];
        let stopped = suggest_until(&refs, &[], &Options::default(), &|| true);
        assert_eq!(stopped.unwrap_err(), MatchError::Stopped);
        // Stopped part-way, after a few solver steps.
        let steps = Cell::new(0);
        let stop = || {
            steps.set(steps.get() + 1);
            steps.get() > 3
        };
        let stopped = suggest_until(&refs, &[], &Options::default(), &stop);
        assert_eq!(stopped.unwrap_err(), MatchError::Stopped);
        // Never stopped: the same as `suggest`.
        let never = suggest_until(&refs, &[], &Options::default(), &|| false).unwrap();
        let plain = suggest(&refs, &[], &Options::default()).unwrap();
        assert_eq!(never.params, plain.params);
    }
}
