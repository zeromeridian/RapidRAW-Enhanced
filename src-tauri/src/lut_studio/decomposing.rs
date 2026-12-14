//! Turning the base cube into sliders for the UI: runs `decompose::decompose` on the project's
//! base and returns the project with the base replaced by a Grade and its leftover, plus the
//! report. Nothing changes until the UI applies the returned project (one undo step).
//!
//! Adapted from Huebend's `src-tauri/src/decomposing.rs` (`SOURCE.md`): the report carries
//! numbers and word codes, which the UI words in its own language, instead of English text.

use cube_io::Cube;
use decompose::{DecomposeError, MAX_DELTA_E};
use project::Project;
use serde::Serialize;
use std::sync::Arc;

/// How large a colour difference (ΔE) looks, from Huebend's `words::difference`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Difference {
    None,
    Barely,
    Slight,
    Noticeable,
    Large,
}

impl Difference {
    pub fn of(delta_e: f64) -> Self {
        match delta_e {
            d if d < 0.5 => Self::None,
            d if d < 1.0 => Self::Barely,
            d if d < 2.0 => Self::Slight,
            d if d < 4.0 => Self::Noticeable,
            _ => Self::Large,
        }
    }
}

/// How much of a cube the fitted Grade explains, from its mean ΔE against the cube (Huebend's
/// `words::explained`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Explained {
    All,
    AlmostAll,
    Most,
    BroadShape,
    RoughOutline,
}

impl Explained {
    pub fn of(mean: f64) -> Self {
        match mean {
            m if m < 0.5 => Self::All,
            m if m < 1.0 => Self::AlmostAll,
            m if m < 2.0 => Self::Most,
            m if m < 4.0 => Self::BroadShape,
            _ => Self::RoughOutline,
        }
    }
}

/// The same as a share (0.05–1), for a bar.
pub fn explained_share(mean: f64) -> f64 {
    (1.0 - mean / 6.0).clamp(0.05, 1.0)
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DecomposeView {
    /// The project with the base replaced by a Grade and its leftover.
    Fits {
        project: Box<Project>,
        grade_id: String,
        residual_id: String,
        explained: Explained,
        share: f64,
        /// The Grade alone against the cube (mean and max ΔE).
        grade_mean: f64,
        grade_max: f64,
        alone: Difference,
        /// Grade and leftover against the cube (max ΔE).
        chain_max: f64,
        chain: Difference,
        /// The leftover's lattice size.
        residual_size: usize,
        /// The sliders explain little (a mostly non-linear cube).
        nonlinear: bool,
    },
    /// Even the finest leftover (`size³`) can't reproduce the cube: the result would differ by
    /// up to `max` ΔE, over `limit`. The cube is kept.
    DoesNotFit { size: usize, max: f64, limit: f64 },
}

pub fn run(project: &Project, base: Option<Arc<Cube>>) -> Result<DecomposeView, String> {
    let base = base.ok_or("This project has no base cube to turn into sliders")?;
    match decompose::decompose(&base) {
        Ok(d) => {
            let r = &d.report;
            let (next, grade_id, residual_id) = decompose::replace_base(project, &d);
            Ok(DecomposeView::Fits {
                project: Box::new(next),
                grade_id,
                residual_id,
                explained: Explained::of(r.grade_mean),
                share: explained_share(r.grade_mean),
                grade_mean: r.grade_mean,
                grade_max: r.grade_max,
                alone: Difference::of(r.grade_mean),
                chain_max: r.chain_max,
                chain: Difference::of(r.chain_max),
                residual_size: r.residual_size,
                nonlinear: r.nonlinear,
            })
        }
        Err(DecomposeError::DoesNotFit { size, max }) => Ok(DecomposeView::DoesNotFit {
            size,
            max,
            limit: MAX_DELTA_E,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use project::{Base, BaseKind};

    fn with_base(cube: &Cube) -> Project {
        let mut p = Project::new("x");
        p.base = Base {
            kind: BaseKind::Cube,
            embedded: Some(project::base::encode_embedded(cube)),
            ..Base::default()
        };
        p
    }

    #[test]
    fn a_smooth_cube_becomes_sliders_that_export() {
        let cube = Cube::from_fn(17, |[r, g, b]| [r * 0.9 + 0.05, g, b * 0.95]);
        let p = with_base(&cube);
        let DecomposeView::Fits {
            project: next,
            grade_id,
            residual_id,
            share,
            chain_max,
            ..
        } = run(&p, Some(Arc::new(cube))).unwrap()
        else {
            panic!("a smooth cube fits");
        };
        assert_eq!(next.base.kind, BaseKind::None);
        let ids: Vec<_> = next
            .layers
            .iter()
            .map(|l| l["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, [grade_id.as_str(), residual_id.as_str()]);
        assert!(share > 0.0 && chain_max <= MAX_DELTA_E);
        // The core checks the look is kept; here it only has to export.
        engine::export_cube(&next).unwrap();
    }

    #[test]
    fn a_rough_cube_is_kept() {
        // Ripples between the points of a 33³ lattice (as in the core's test).
        let rough = Cube::from_fn(65, |x| {
            let w = 0.08 * (x[0] * 32.0 * std::f64::consts::PI).sin();
            [x[0] + w, x[1], x[2] - w].map(|v| v.clamp(0.0, 1.0))
        });
        let v = run(&with_base(&rough), Some(Arc::new(rough))).unwrap();
        assert!(matches!(v, DecomposeView::DoesNotFit { max, limit, .. } if max > limit));
        assert!(run(&Project::new("y"), None).is_err());
    }

    #[test]
    fn words_follow_the_delta_e_scale() {
        assert_eq!(Difference::of(0.49), Difference::None);
        assert_eq!(Difference::of(1.0), Difference::Slight);
        assert_eq!(Difference::of(4.0), Difference::Large);
        assert_eq!(Explained::of(0.7), Explained::AlmostAll);
        assert_eq!(Explained::of(3.0), Explained::BroadShape);
        assert_eq!(explained_share(0.0), 1.0);
        assert_eq!(explained_share(10.0), 0.05);
    }
}
