//! The test chart, generated in code so it never drifts: hue sweeps, a
//! 33-step grey ramp, skin and sky patches, saturated primaries and
//! secondaries, and near-black / near-white steps. All values are display
//! sRGB in 0–1.
//!
//! The skin and sky values are generic approximations chosen for this chart,
//! not measurements copied from any commercial target.

/// One chart patch.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    pub name: String,
    pub group: Group,
    pub rgb: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    HueSweep,
    GreyRamp,
    Skin,
    Sky,
    Primary,
    NearBlack,
    NearWhite,
}

pub const HUE_STEPS: usize = 24;
pub const GREY_STEPS: usize = 33;
pub const END_STEPS: usize = 9;

/// HSV (h in degrees) to RGB.
pub fn hsv(h: f64, s: f64, v: f64) -> [f64; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

fn patch(name: impl Into<String>, group: Group, rgb: [f64; 3]) -> Patch {
    Patch {
        name: name.into(),
        group,
        rgb,
    }
}

/// All patches in chart order.
pub fn patches() -> Vec<Patch> {
    let mut out = Vec::new();
    for (sat, val, label) in [(1.0, 1.0, "full"), (0.5, 0.8, "half")] {
        for i in 0..HUE_STEPS {
            let h = i as f64 * 360.0 / HUE_STEPS as f64;
            out.push(patch(
                format!("hue {h:.0} {label}"),
                Group::HueSweep,
                hsv(h, sat, val),
            ));
        }
    }
    for i in 0..GREY_STEPS {
        let v = i as f64 / (GREY_STEPS - 1) as f64;
        out.push(patch(format!("grey {i}"), Group::GreyRamp, [v; 3]));
    }
    for (name, rgb) in [
        ("skin very light", [0.96, 0.82, 0.74]),
        ("skin light", [0.89, 0.71, 0.60]),
        ("skin medium", [0.78, 0.57, 0.45]),
        ("skin tan", [0.66, 0.46, 0.34]),
        ("skin deep", [0.45, 0.30, 0.22]),
        ("skin very deep", [0.29, 0.19, 0.14]),
    ] {
        out.push(patch(name, Group::Skin, rgb));
    }
    for (name, rgb) in [
        ("sky zenith", [0.27, 0.45, 0.75]),
        ("sky mid", [0.42, 0.60, 0.85]),
        ("sky horizon", [0.68, 0.80, 0.92]),
        ("sky overcast", [0.72, 0.75, 0.80]),
    ] {
        out.push(patch(name, Group::Sky, rgb));
    }
    for (name, rgb) in [
        ("red", [1.0, 0.0, 0.0]),
        ("green", [0.0, 1.0, 0.0]),
        ("blue", [0.0, 0.0, 1.0]),
        ("cyan", [0.0, 1.0, 1.0]),
        ("magenta", [1.0, 0.0, 1.0]),
        ("yellow", [1.0, 1.0, 0.0]),
    ] {
        out.push(patch(name, Group::Primary, rgb));
    }
    for i in 0..END_STEPS {
        let v = i as f64 * 0.005;
        out.push(patch(
            format!("near black {v:.3}"),
            Group::NearBlack,
            [v; 3],
        ));
    }
    for i in 0..END_STEPS {
        let v = 0.96 + i as f64 * 0.005;
        out.push(patch(
            format!("near white {v:.3}"),
            Group::NearWhite,
            [v; 3],
        ));
    }
    out
}

/// A rendered chart: row-major RGB pixels.
#[derive(Debug, Clone)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f64; 3]>,
}

/// Lays the patches out `columns` wide, each `cell` × `cell` pixels; unused
/// cells in the last row are mid grey.
pub fn render(cell: usize, columns: usize) -> Image {
    let ps = patches();
    let rows = ps.len().div_ceil(columns);
    let (width, height) = (columns * cell, rows * cell);
    let mut pixels = vec![[0.5; 3]; width * height];
    for (i, p) in ps.iter().enumerate() {
        let (cx, cy) = ((i % columns) * cell, (i / columns) * cell);
        for y in cy..cy + cell {
            pixels[y * width + cx..y * width + cx + cell].fill(p.rgb);
        }
    }
    Image {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_contents() {
        let ps = patches();
        let count = |g| ps.iter().filter(|p| p.group == g).count();
        assert_eq!(count(Group::HueSweep), 2 * HUE_STEPS);
        assert_eq!(count(Group::GreyRamp), GREY_STEPS);
        assert_eq!(count(Group::NearBlack), END_STEPS);
        assert_eq!(count(Group::NearWhite), END_STEPS);
        assert!(
            ps.iter()
                .all(|p| p.rgb.iter().all(|v| (0.0..=1.0).contains(v)))
        );
        let last = ps.iter().rfind(|p| p.group == Group::NearWhite).unwrap();
        assert!((last.rgb[0] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn hsv_corners() {
        assert_eq!(hsv(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(hsv(120.0, 1.0, 1.0), [0.0, 1.0, 0.0]);
        assert_eq!(hsv(240.0, 1.0, 1.0), [0.0, 0.0, 1.0]);
        assert_eq!(hsv(77.0, 0.0, 0.4), [0.4; 3]);
    }

    #[test]
    fn render_places_patches() {
        let img = render(4, 16);
        assert_eq!(img.width, 64);
        assert_eq!(img.pixels.len(), img.width * img.height);
        let ps = patches();
        assert_eq!(img.pixels[0], ps[0].rgb);
        assert_eq!(img.pixels[img.width * 4 + 5 * 4 + 1], ps[16 + 5].rgb);
    }
}
