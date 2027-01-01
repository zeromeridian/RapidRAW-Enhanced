//! What a brush stroke encloses, for strokes that fill their loops (`BrushLine::fill_loops`, Plan
//! item 22): a circle painted around an object covers the object too.

use std::collections::HashMap;

use super::brush_strokes::Tile;

/// How far apart two places of the path are along it, in radii, before they can close a loop; the
/// brush covers anything a shorter piece goes around.
const MIN_LOOP_LENGTH: f32 = 4.0;
/// Distance between the places that are compared, in radii.
const PLACE_SPACING: f32 = 0.25;
/// Side of a grid cell in radii, and the most cells along a side of the grid.
const CELL_SIZE: f32 = 1.0 / 16.0;
const MAX_CELLS: f32 = 4096.0;

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Free,
    Wall,
    Outside,
    /// Enclosed: neither outside nor next to it. The path itself, which the brush covers fully,
    /// is the edge.
    Inside,
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Whether a path through `points` comes back to where it began, within the brush's width.
pub(super) fn ends_meet(points: &[(f32, f32)], radius: f32) -> bool {
    let length: f32 = points.windows(2).map(|p| distance(p[0], p[1])).sum();
    length > MIN_LOOP_LENGTH * radius
        && distance(points[0], points[points.len() - 1]) <= 2.0 * radius
}

/// The area a path encloses, as cells of a grid over it.
pub(super) struct Enclosed {
    origin: (f32, f32),
    cell: f32,
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

impl Enclosed {
    /// What the path through `points` (render pixels) encloses with a brush of `radius`, if
    /// anything. A loop is closed where the path crosses itself or comes within the brush's width
    /// of itself, so wherever the paint leaves no gap.
    pub fn new(points: &[(f32, f32)], radius: f32) -> Option<Self> {
        let places = places_along(points, radius * PLACE_SPACING);
        let joins = joins(&places, radius);
        if joins.is_empty() {
            return None;
        }

        let first = points[0];
        let (low, high) = points.iter().fold((first, first), |(low, high), p| {
            (
                (low.0.min(p.0), low.1.min(p.1)),
                (high.0.max(p.0), high.1.max(p.1)),
            )
        });
        let extent = (high.0 - low.0).max(high.1 - low.1);
        let cell = (radius * CELL_SIZE).max(extent / MAX_CELLS).max(1.0);
        // One free cell on every side, so the outside is connected.
        let cells_along = |length: f32| (length / cell) as usize + 3;
        let (width, height) = (cells_along(high.0 - low.0), cells_along(high.1 - low.1));
        let mut enclosed = Self {
            origin: (low.0 - cell, low.1 - cell),
            cell,
            width,
            height,
            cells: vec![Cell::Free; width * height],
        };
        for pair in points.windows(2) {
            enclosed.wall(pair[0], pair[1]);
        }
        for (from, to) in joins {
            enclosed.wall(from, to);
        }
        enclosed.flood_outside();
        enclosed.mark_inside().then_some(enclosed)
    }

    fn wall(&mut self, from: (f32, f32), to: (f32, f32)) {
        let steps = (distance(from, to) / self.cell * 2.0).ceil().max(1.0) as usize;
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let x = from.0 + (to.0 - from.0) * t;
            let y = from.1 + (to.1 - from.1) * t;
            if let Some(index) = self.index(x, y) {
                self.cells[index] = Cell::Wall;
            }
        }
    }

    fn index(&self, x: f32, y: f32) -> Option<usize> {
        let column = ((x - self.origin.0) / self.cell).floor();
        let row = ((y - self.origin.1) / self.cell).floor();
        let inside =
            column >= 0.0 && row >= 0.0 && column < self.width as f32 && row < self.height as f32;
        inside.then(|| row as usize * self.width + column as usize)
    }

    /// Steps only across the sides of cells, so a wall's diagonal steps hold.
    fn flood_outside(&mut self) {
        let mut open = vec![0];
        self.cells[0] = Cell::Outside;
        while let Some(index) = open.pop() {
            let (column, row) = (index % self.width, index / self.width);
            let neighbours = [
                (column > 0).then(|| index - 1),
                (column + 1 < self.width).then(|| index + 1),
                (row > 0).then(|| index - self.width),
                (row + 1 < self.height).then(|| index + self.width),
            ];
            for next in neighbours.into_iter().flatten() {
                if self.cells[next] == Cell::Free {
                    self.cells[next] = Cell::Outside;
                    open.push(next);
                }
            }
        }
    }

    /// Returns whether anything is inside. The grid's own edge is always outside.
    fn mark_inside(&mut self) -> bool {
        let mut any = false;
        for row in 1..self.height - 1 {
            for column in 1..self.width - 1 {
                let index = row * self.width + column;
                let near_outside = [index - self.width, index, index + self.width]
                    .iter()
                    .any(|&middle| self.cells[middle - 1..=middle + 1].contains(&Cell::Outside));
                if !near_outside {
                    self.cells[index] = Cell::Inside;
                    any = true;
                }
            }
        }
        any
    }

    /// Which pixels of `tile` are enclosed, row by row, if any are.
    pub fn in_tile(&self, tile: Tile) -> Option<Vec<bool>> {
        let pixels: Vec<bool> = (0..tile.height)
            .flat_map(|y| (0..tile.width).map(move |x| (x, y)))
            .map(|(x, y)| {
                self.index((tile.x + x) as f32, (tile.y + y) as f32)
                    .is_some_and(|index| self.cells[index] == Cell::Inside)
            })
            .collect();
        pixels.contains(&true).then_some(pixels)
    }
}

/// A place on the path and how far along it that is.
struct Place {
    at: (f32, f32),
    travelled: f32,
}

/// Places `spacing` apart along the path, and its two ends.
fn places_along(points: &[(f32, f32)], spacing: f32) -> Vec<Place> {
    let mut places = vec![Place {
        at: points[0],
        travelled: 0.0,
    }];
    let mut travelled = 0.0;
    let mut next = spacing;
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        while next < travelled + length {
            let t = (next - travelled) / length;
            places.push(Place {
                at: (
                    pair[0].0 + (pair[1].0 - pair[0].0) * t,
                    pair[0].1 + (pair[1].1 - pair[0].1) * t,
                ),
                travelled: next,
            });
            next += spacing;
        }
        travelled += length;
    }
    places.push(Place {
        at: points[points.len() - 1],
        travelled,
    });
    places
}

/// The pairs of places where the path comes back within the brush's width of itself: for each
/// place the nearest one of every earlier pass.
fn joins(places: &[Place], radius: f32) -> Vec<((f32, f32), (f32, f32))> {
    let reach = 2.0 * radius;
    let bucket = |(x, y): (f32, f32)| ((x / reach).floor() as i32, (y / reach).floor() as i32);
    let mut buckets: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    let mut joins = Vec::new();
    for (index, place) in places.iter().enumerate() {
        let (column, row) = bucket(place.at);
        let mut near: Vec<(usize, f32)> = (-1..=1)
            .flat_map(|y| (-1..=1).map(move |x| (column + x, row + y)))
            .filter_map(|key| buckets.get(&key))
            .flatten()
            .filter(|&&other| place.travelled - places[other].travelled > MIN_LOOP_LENGTH * radius)
            .map(|&other| (other, distance(place.at, places[other].at)))
            .filter(|&(_, apart)| apart <= reach)
            .collect();
        near.sort_unstable_by_key(|&(other, _)| other);
        // Consecutive places belong to one pass.
        for pass in near.chunk_by(|a, b| b.0 == a.0 + 1) {
            if let Some(&(nearest, _)) = pass.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
                joins.push((place.at, places[nearest].at));
            }
        }
        buckets.entry((column, row)).or_default().push(index);
    }
    joins
}
