//! Finds where Clone and Heal copy from, after upstream's `clone_heal.rs` (`19427777`): the
//! place near the painted area whose surroundings look most like the area's own, so an edge
//! that runs through the area goes on in its source.

use super::cleanup::{Canvas, RepairKind};
use crate::merge::fork_compat::srgb_encode;
use image::GrayImage;
use rayon::prelude::*;

type Point = (i64, i64);

/// The most cells the painted area's longer side, and the way to the farthest source, take in
/// the first, coarse search.
const COARSE_AREA: f64 = 32.0;
const COARSE_REACH: f64 = 96.0;
/// The most cells per side on which the area is looked at again for the exact place.
const FINE_AREA: i64 = 400;
/// The exact place is searched for on a grid this many steps wide to each side, then on finer
/// ones around the best.
const FINE_STEPS: i64 = 16;
/// How much of an overall difference in colour Heal makes up for by itself.
const HEAL_CORRECTION: f32 = 0.75;
/// How much more the surroundings may differ at the nearest place than at the farthest.
const DISTANCE_PENALTY: f32 = 0.3;
const TEXTURE_WEIGHT: f32 = 0.1;

/// A rectangle of pixels; `right` and `bottom` lie outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i64,
    pub top: i64,
    pub right: i64,
    pub bottom: i64,
}

impl Area {
    pub fn of_size((width, height): (u32, u32)) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width as i64,
            bottom: height as i64,
        }
    }

    /// The smallest one around `points`; an empty one without any.
    fn around(points: impl IntoIterator<Item = Point>) -> Self {
        let empty = Self {
            left: i64::MAX,
            top: i64::MAX,
            right: i64::MIN,
            bottom: i64::MIN,
        };
        points.into_iter().fold(empty, |area, (x, y)| Self {
            left: area.left.min(x),
            top: area.top.min(y),
            right: area.right.max(x + 1),
            bottom: area.bottom.max(y + 1),
        })
    }

    fn grown(self, by: i64) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    fn moved(self, (dx, dy): Point) -> Self {
        Self {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }

    pub fn intersection(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn contains(self, other: Self) -> bool {
        self.intersection(other) == other
    }

    fn size(self) -> (i64, i64) {
        (self.right - self.left, self.bottom - self.top)
    }

    fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
}

/// A painted area and the photo its source is searched in.
pub struct SourceSearch<'a> {
    pub canvas: Canvas<'a>,
    /// Whether the photo is in linear light (RAW).
    pub is_linear: bool,
    /// The painted area, cropped to what is painted, which lies at `offset` in the photo.
    pub mask: &'a GrayImage,
    pub offset: (u32, u32),
    pub kind: RepairKind,
}

impl SourceSearch<'_> {
    /// From a painted pixel to the one to copy, with the source and its surroundings within
    /// `limits`. `variant` 0 is the best source, 1 the next best elsewhere, and so on, starting
    /// over after the last. `None` when the area leaves no room for a source.
    pub fn find(&self, limits: Area, variant: usize) -> Option<(i32, i32)> {
        let painted = Area::of_size(self.mask.dimensions())
            .moved((self.offset.0 as i64, self.offset.1 as i64));
        let side = painted.size().0.max(painted.size().1) as f64;
        let shorter = limits.size().0.min(limits.size().1) as f64;
        let radius = (side * 3.0).max(shorter * 0.06);
        let cell = (side / COARSE_AREA)
            .max(radius / COARSE_REACH)
            .ceil()
            .max(1.0) as i64;
        let grid = Grid {
            side,
            radius,
            cell,
            band: ((side / cell as f64) * 0.25).clamp(2.0, 16.0) as f32,
        };

        let (x, y) = self.coarse(limits, painted, &grid, variant)?;
        let coarse = (x * cell, y * cell);
        let (dx, dy) = if cell == 1 {
            coarse
        } else {
            self.refined(limits, painted, coarse, &grid)
        };
        Some((dx as i32, dy as i32))
    }

    /// The source in the grid's cells, each the mean of its pixels.
    fn coarse(&self, limits: Area, painted: Area, grid: &Grid, variant: usize) -> Option<Point> {
        let &Grid {
            side,
            radius,
            cell,
            band,
        } = grid;
        let margin = radius.ceil() as i64 + (band as i64 + 2) * cell;
        let window = painted.grown(margin).intersection(limits);
        if window.is_empty() {
            return None;
        }
        let (width, height) = window.size();
        let size = (
            (width as usize).div_ceil(cell as usize),
            (height as usize).div_ceil(cell as usize),
        );
        let (colors, is_painted): (Vec<[f32; 3]>, Vec<bool>) = (0..size.0 * size.1)
            .into_par_iter()
            .map(|i| {
                let left = window.left + (i % size.0) as i64 * cell;
                let top = window.top + (i / size.0) as i64 * cell;
                self.cell(Area {
                    left,
                    top,
                    right: (left + cell).min(window.right),
                    bottom: (top + cell).min(window.bottom),
                })
            })
            .unzip();

        let region = Region::new(&is_painted, size, band);
        if region.interior.is_empty() {
            return None;
        }
        let color = |(x, y): Point| colors[y as usize * size.0 + x as usize];
        let surroundings = Surroundings::new(
            &subsample(&region.band, 900),
            subsample(&region.interior, 700),
            band,
            self.kind,
            &color,
        );
        let interior = subsample(&region.interior, 1500);
        let interior_area = Area::around(interior.iter().copied());
        let blocked =
            |(x, y): Point| region.distance[y as usize * size.0 + x as usize] <= SOURCE_GAP;
        let blocked_area = Area::around(region.interior.iter().copied()).grown(1);

        let reach = (radius / cell as f64).ceil() as i64;
        let cells = Area {
            left: 0,
            top: 0,
            right: size.0 as i64,
            bottom: size.1 as i64,
        };
        let mut candidates: Vec<(f32, Point)> = (-reach..=reach)
            .into_par_iter()
            .flat_map_iter(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
            .filter_map(|by @ (dx, dy)| {
                let distance = dx * dx + dy * dy;
                if distance > reach * reach || !cells.contains(surroundings.area.moved(by)) {
                    return None;
                }
                let may_overlap = !interior_area
                    .moved(by)
                    .intersection(blocked_area)
                    .is_empty();
                if may_overlap && interior.iter().any(|&(x, y)| blocked((x + dx, y + dy))) {
                    return None;
                }
                let far = (distance as f32).sqrt() / reach as f32;
                let cost = surroundings.cost(by, &color) * (1.0 + DISTANCE_PENALTY * far);
                Some((cost, by))
            })
            .collect();
        candidates.par_sort_by(|a, b| a.0.total_cmp(&b.0));

        // Places close to a better one count as the same source.
        let spacing = ((side / cell as f64) * 0.5).max(2.0) as i64;
        let mut picks: Vec<Point> = Vec::new();
        for (_, (x, y)) in candidates {
            let is_new = picks
                .iter()
                .all(|pick| (pick.0 - x).pow(2) + (pick.1 - y).pow(2) >= spacing * spacing);
            if is_new {
                picks.push((x, y));
                if picks.len() > variant {
                    break;
                }
            }
        }
        picks.get(variant % picks.len().max(1)).copied()
    }

    /// The best place to the pixel within a cell of `coarse`, judged by single pixels.
    fn refined(&self, limits: Area, painted: Area, coarse: Point, grid: &Grid) -> Point {
        let cell = grid.cell;
        let band = grid.band * cell as f32;
        let window = painted.grown(band.ceil() as i64).intersection(limits);
        let (width, height) = window.size();
        let step = (width.max(height) as u64).div_ceil(FINE_AREA as u64) as i64;
        let size = (
            (width as usize).div_ceil(step as usize),
            (height as usize).div_ceil(step as usize),
        );
        let in_photo = |(x, y): Point| (window.left + x * step, window.top + y * step);
        let is_painted: Vec<bool> = (0..size.0 * size.1)
            .map(|i| self.is_painted(in_photo(((i % size.0) as i64, (i / size.0) as i64))))
            .collect();
        let region = Region::new(&is_painted, size, band / step as f32);
        let band_points: Vec<(Point, f32)> = subsample(&region.band, 3000)
            .into_iter()
            .map(|(point, distance)| (in_photo(point), distance * step as f32))
            .collect();
        let interior: Vec<Point> = subsample(&region.interior, 2000)
            .into_iter()
            .map(in_photo)
            .collect();
        let color = |(x, y): Point| self.encoded(self.canvas.rgb(x, y));
        let surroundings =
            Surroundings::new(&band_points, interior.clone(), band, self.kind, &color);

        let best_around = |center: Point, reach: i64, step: i64| {
            let steps = reach / step;
            (-steps..=steps)
                .into_par_iter()
                .flat_map_iter(|dy| (-steps..=steps).map(move |dx| (dx, dy)))
                .map(|(dx, dy)| (center.0 + dx * step, center.1 + dy * step))
                .filter(|&by| {
                    limits.contains(surroundings.area.moved(by))
                        && !interior
                            .iter()
                            .any(|(x, y)| self.is_painted((x + by.0, y + by.1)))
                })
                .map(|by| (surroundings.cost(by, &color), by))
                // Equal costs go to the first place, so the result never depends on the threads.
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|(_, by)| by)
        };
        let (mut best, mut reach) = (coarse, cell);
        loop {
            let step = (reach as u64).div_ceil(FINE_STEPS as u64) as i64;
            best = best_around(best, reach, step).unwrap_or(best);
            if step == 1 {
                return best;
            }
            reach = step;
        }
    }

    /// The mean colour of an area, and whether any of it is painted.
    fn cell(&self, area: Area) -> ([f32; 3], bool) {
        let mut sum = [0.0f32; 3];
        let mut is_painted = false;
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let rgb = self.canvas.rgb(x, y);
                sum = std::array::from_fn(|c| sum[c] + rgb[c]);
                is_painted |= self.is_painted((x, y));
            }
        }
        let (width, height) = area.size();
        let count = (width * height).max(1) as f32;
        (self.encoded(sum.map(|value| value / count)), is_painted)
    }

    fn encoded(&self, rgb: [f32; 3]) -> [f32; 3] {
        match self.is_linear {
            true => rgb.map(srgb_encode),
            false => rgb,
        }
    }

    fn is_painted(&self, (x, y): Point) -> bool {
        let (x, y) = (x - self.offset.0 as i64, y - self.offset.1 as i64);
        x >= 0
            && y >= 0
            && self
                .mask
                .get_pixel_checked(x as u32, y as u32)
                .is_some_and(|value| value[0] > 0)
    }

    /// Whether the source `by` away lies in the photo and holds nothing painted.
    pub fn is_usable(&self, by: (i32, i32)) -> bool {
        let by = (by.0 as i64, by.1 as i64);
        let (width, height) = self.mask.dimensions();
        let source =
            Area::of_size((width, height)).moved((self.offset.0 as i64, self.offset.1 as i64));
        let step = (width.max(height) as usize)
            .div_ceil(FINE_AREA as usize)
            .max(1);
        Area::of_size(self.canvas.size).contains(source.moved(by))
            && (source.top..source.bottom).step_by(step).all(|y| {
                (source.left..source.right)
                    .step_by(step)
                    .all(|x| !(self.is_painted((x, y)) && self.is_painted((x + by.0, y + by.1))))
            })
    }
}

/// How the coarse search looks at the photo.
struct Grid {
    /// The painted area's longer side, in pixels.
    side: f64,
    /// How far away a source may lie, in pixels.
    radius: f64,
    /// Pixels per side of a cell.
    cell: i64,
    /// How wide the compared surroundings are, in cells.
    band: f32,
}

/// How far, in cells, a source stays away from the painted area.
const SOURCE_GAP: f32 = 1.5;

/// At most about `most` of `items`, evenly picked.
fn subsample<T: Copy>(items: &[T], most: usize) -> Vec<T> {
    let step = items.len().div_ceil(most).max(1);
    items.iter().step_by(step).copied().collect()
}

/// A grid's painted cells and the band around them.
struct Region {
    /// The cells up to the band's width away, with their distance.
    band: Vec<(Point, f32)>,
    interior: Vec<Point>,
    /// From every cell to the nearest painted one.
    distance: Vec<f32>,
}

impl Region {
    fn new(is_painted: &[bool], size: (usize, usize), band_width: f32) -> Self {
        let distance = distances(is_painted, size.0);
        let mut band = Vec::new();
        let mut interior = Vec::new();
        for (i, &is_painted) in is_painted.iter().enumerate() {
            let point = ((i % size.0) as i64, (i / size.0) as i64);
            if is_painted {
                interior.push(point);
            } else if distance[i] <= band_width {
                band.push((point, distance[i]));
            }
        }
        Self {
            band,
            interior,
            distance,
        }
    }
}

/// From every cell to the nearest painted one, along straight and diagonal steps.
fn distances(is_painted: &[bool], width: usize) -> Vec<f32> {
    let diagonal = std::f32::consts::SQRT_2;
    let mut distance: Vec<f32> = is_painted
        .iter()
        .map(|&painted| if painted { 0.0 } else { f32::INFINITY })
        .collect();
    // Forwards from the left and above, then the same backwards from the right and below.
    for backwards in [false, true] {
        if backwards {
            distance.reverse();
        }
        for i in 0..distance.len() {
            let (x, y) = (i % width, i / width);
            let mut nearest = distance[i];
            if x > 0 {
                nearest = nearest.min(distance[i - 1] + 1.0);
            }
            if y > 0 {
                nearest = nearest.min(distance[i - width] + 1.0);
                if x > 0 {
                    nearest = nearest.min(distance[i - width - 1] + diagonal);
                }
                if x + 1 < width {
                    nearest = nearest.min(distance[i - width + 1] + diagonal);
                }
            }
            distance[i] = nearest;
        }
    }
    distance.reverse();
    distance
}

struct BandPoint {
    at: Point,
    weight: f32,
    color: [f32; 3],
}

/// What a source is compared with: the colours around the painted area, near ones counting
/// most.
struct Surroundings {
    band: Vec<BandPoint>,
    interior: Vec<Point>,
    mean: [f32; 3],
    variance: f32,
    /// How much of an overall difference in colour does not matter.
    correction: f32,
    /// Around the band and the interior.
    area: Area,
}

impl Surroundings {
    fn new(
        band: &[(Point, f32)],
        interior: Vec<Point>,
        band_width: f32,
        kind: RepairKind,
        color: &impl Fn(Point) -> [f32; 3],
    ) -> Self {
        let falloff = band_width * 0.25;
        let mut band: Vec<BandPoint> = band
            .iter()
            .map(|&(at, distance)| BandPoint {
                at,
                weight: 1.0 / (1.0 + (distance - 1.0).max(0.0) / falloff),
                color: color(at),
            })
            .collect();
        let total = band.iter().map(|point| point.weight).sum::<f32>();
        for point in &mut band {
            point.weight /= total;
        }

        let mean = std::array::from_fn(|c| {
            band.iter()
                .map(|point| point.weight * point.color[c])
                .sum::<f32>()
        });
        let variance = band
            .iter()
            .map(|point| point.weight * squared_difference(point.color, mean))
            .sum();
        let points = band.iter().map(|point| point.at);
        let area = Area::around(points.chain(interior.iter().copied()));
        Self {
            band,
            interior,
            mean,
            variance,
            correction: match kind {
                RepairKind::Clone => 0.0,
                RepairKind::Heal => HEAL_CORRECTION,
            },
            area,
        }
    }

    /// How badly the source `by` away fits: how far its surroundings differ from the painted
    /// area's, and how much more or less texture it holds than they do.
    fn cost(&self, by: Point, color: &impl Fn(Point) -> [f32; 3]) -> f32 {
        let source = |(x, y): Point| color((x + by.0, y + by.1));
        let band: Vec<[f32; 3]> = self.band.iter().map(|point| source(point.at)).collect();
        let weighted = || self.band.iter().zip(&band);

        let mut source_mean = [0.0f32; 3];
        for (point, color) in weighted() {
            source_mean = std::array::from_fn(|c| source_mean[c] + point.weight * color[c]);
        }
        let shift: [f32; 3] =
            std::array::from_fn(|c| self.correction * (self.mean[c] - source_mean[c]));
        let mut deviation = 0.0;
        let mut variance = 0.0;
        for (point, color) in weighted() {
            let difference: f32 = (0..3)
                .map(|c| (point.color[c] - color[c] - shift[c]).abs())
                .sum();
            deviation += point.weight * difference;
            variance += point.weight * squared_difference(*color, source_mean);
        }
        let interior_variance = self
            .interior
            .iter()
            .map(|&at| squared_difference(source(at), source_mean))
            .sum::<f32>()
            / self.interior.len().max(1) as f32;

        deviation * deviation
            + TEXTURE_WEIGHT
                * ((variance - self.variance).abs() + (interior_variance - self.variance).abs())
    }
}

fn squared_difference(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::fork_compat::srgb_decode;
    use image::Luma;

    const SIZE: (u32, u32) = (600, 400);

    fn photo(value: impl Fn(i64, i64) -> f32) -> Vec<f32> {
        (0..SIZE.0 as i64 * SIZE.1 as i64)
            .flat_map(|i| [value(i % SIZE.0 as i64, i / SIZE.0 as i64); 3])
            .collect()
    }

    fn round_spot(side: u32) -> GrayImage {
        let middle = (side as f32 - 1.0) / 2.0;
        GrayImage::from_fn(side, side, |x, y| {
            let distance = (x as f32 - middle).hypot(y as f32 - middle);
            Luma([if distance <= middle + 0.5 { 255 } else { 0 }])
        })
    }

    fn search<'a>(
        pixels: &'a [f32],
        mask: &'a GrayImage,
        offset: (u32, u32),
        kind: RepairKind,
    ) -> SourceSearch<'a> {
        SourceSearch {
            canvas: Canvas {
                pixels,
                channels: 3,
                size: SIZE,
            },
            is_linear: false,
            mask,
            offset,
            kind,
        }
    }

    /// Grain that differs from pixel to pixel but is the same in every run.
    fn grain(x: i64, y: i64) -> f32 {
        let hash = (x.wrapping_mul(374_761_393) + y.wrapping_mul(668_265_263)) as u32;
        let hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
        ((hash >> 16) as f32 / 65535.0 - 0.5) * 0.02
    }

    /// A spot on a slanted edge: the source must have the edge in the same place.
    #[test]
    fn the_source_continues_an_edge_through_the_area() {
        let edge = |x: i64, y: i64| (y - 200) as f32 - (x - 300) as f32 * 0.5;
        for (side, is_linear) in [(40u32, false), (150, false), (40, true)] {
            let pixels = photo(|x, y| {
                let value = if edge(x, y) > 0.0 { 0.25 } else { 0.7 } + grain(x, y);
                if is_linear { srgb_decode(value) } else { value }
            });
            let mask = round_spot(side);
            let offset = (300 - side / 2, 200 - side / 2);
            for kind in [RepairKind::Clone, RepairKind::Heal] {
                let search = SourceSearch {
                    is_linear,
                    ..search(&pixels, &mask, offset, kind)
                };
                let (dx, dy) = search.find(Area::of_size(SIZE), 0).unwrap();
                let off_edge = dy as f32 - dx as f32 * 0.5;
                assert!(off_edge.abs() <= 1.5, "{side} {kind:?}: {dx}, {dy}");
                assert!(search.is_usable((dx, dy)), "{side} {kind:?}: {dx}, {dy}");
            }
        }
    }

    #[test]
    fn the_source_and_its_surroundings_stay_within_the_limits() {
        let pixels = photo(grain);
        let mask = round_spot(60);
        let limits = Area {
            left: 180,
            top: 100,
            right: 420,
            bottom: 300,
        };
        for variant in 0..4 {
            let (dx, dy) = search(&pixels, &mask, (200, 120), RepairKind::Heal)
                .find(limits, variant)
                .unwrap();
            let source = Area::of_size((60, 60)).moved((200 + dx as i64, 120 + dy as i64));
            assert!(limits.contains(source), "{dx}, {dy}");
        }
    }

    #[test]
    fn every_variant_is_another_source_and_they_start_over() {
        let pixels = photo(grain);
        let mask = round_spot(40);
        let search = search(&pixels, &mask, (280, 180), RepairKind::Heal);
        let limits = Area::of_size(SIZE);
        let sources: Vec<_> = (0..5)
            .map(|variant| search.find(limits, variant).unwrap())
            .collect();
        for (i, a) in sources.iter().enumerate() {
            assert_eq!(search.find(limits, i), Some(*a), "the same every time");
            for b in &sources[i + 1..] {
                assert!((a.0 - b.0).pow(2) + (a.1 - b.1).pow(2) >= 15 * 15);
            }
        }
        assert!(search.find(limits, 100_000).is_some());
    }

    #[test]
    fn an_area_as_large_as_the_photo_has_no_source() {
        let pixels = photo(grain);
        let mask = GrayImage::from_pixel(SIZE.0, SIZE.1, Luma([255]));
        let search = search(&pixels, &mask, (0, 0), RepairKind::Clone);
        assert_eq!(search.find(Area::of_size(SIZE), 0), None);
        assert!(!search.is_usable((10, 0)));
    }

    /// `cargo test --release source_search_timing -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn source_search_timing() {
        for size in [(914u32, 610u32), (6000, 4000)] {
            let pixels: Vec<f32> = (0..size.0 as i64 * size.1 as i64)
                .flat_map(|i| [0.4 + grain(i % size.0 as i64, i / size.0 as i64); 3])
                .collect();
            for part in [60, 20, 8, 3] {
                let side = size.1 / part;
                let mask = round_spot(side);
                let search = SourceSearch {
                    canvas: Canvas {
                        pixels: &pixels,
                        channels: 3,
                        size,
                    },
                    is_linear: true,
                    mask: &mask,
                    offset: ((size.0 - side) / 2, (size.1 - side) / 2),
                    kind: RepairKind::Heal,
                };
                let started = std::time::Instant::now();
                let source = search.find(Area::of_size(size), 0);
                println!(
                    "{} px photo, {side} px area: {:?}, {source:?}",
                    size.0,
                    started.elapsed()
                );
            }
        }
    }
}
