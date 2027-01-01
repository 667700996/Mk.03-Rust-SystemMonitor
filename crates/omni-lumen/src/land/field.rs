//! The land itself: heights at grid points, a smooth surface between them, and the first place where a ray meets it.
//!
//! Between four neighbouring samples lies a bicubic patch in Hermite form. Its slope at a sample is the mean of the two
//! differences beside it, but never more than one and a half times the smaller, and none at all where they disagree in
//! sign: the generalised minmod limiter[^l]. It has no twist. In Bernstein form such a patch has sixteen control
//! points, and each is a weighted mean of samples at its corners. So the surface never leaves the range of the four
//! corners, a peak is exactly where it was measured and exactly as high, and along every row and every column the
//! surface rises and falls only where the samples do. (Inside a patch only the range is promised: there the two
//! directions may disagree.) So the highest corner bounds a patch, and a pyramid of such maxima[^m] lets a ray pass
//! over all it cannot touch. Along a ray a patch is a polynomial of degree six. Its Bernstein coefficients are the
//! diagonal of the patch cut to size, and by Descartes' rule their signs tell where there is no root, one root, or a
//! need to look closer. That is why no ridge is too thin to be hit, however flat the ray. The land is solid all the way
//! down: at its borders and around holes it has walls.
//! [^l]: B. van Leer, *Towards the ultimate conservative difference scheme V*, J. Comput. Phys. 32, 1979.
//! [^m]: A. Tevs, I. Ihrke, H.-P. Seidel, *Maximum mipmaps for fast, accurate, and scalable dynamic height field
//! rendering*, I3D 2008.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use omni_core::math::{floor, inverse_sqrt, sqrt};
use omni_maths::space::{Ray, Vec3, vec3};

/// How far from the true place a ray may be told to hit, in the unit of the land.
pub const TOLERANCE: f64 = 1e-7;
/// No height and no spacing may be greater: beyond this the tolerance could not be kept.
pub const LIMIT: f64 = 1e6;
const STEEPEST: f64 = 1.5; // times the flatter side of a sample: up to here a patch stays in the range of its corners

/// Why heights cannot be land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadField {
    /// So many samples do not fill rows of so many.
    Ragged(usize, usize),
    /// The distance between samples is not a positive number up to [`LIMIT`].
    Spacing,
    /// The height in this row and this column is beyond [`LIMIT`].
    Height(usize, usize),
}

impl fmt::Display for BadField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ragged(samples, columns) => write!(f, "{samples} heights do not fill rows of {columns}"),
            Self::Spacing => write!(f, "the distance between samples must be positive and at most {LIMIT}"),
            Self::Height(row, column) => write!(f, "the height in row {row}, column {column} is beyond {LIMIT}"),
        }
    }
}

impl core::error::Error for BadField {}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Node {
    height: f64,
    rise: [f64; 2], // of the surface, per column and per row
}

#[derive(Clone, Debug, PartialEq)]
struct Level {
    columns: usize,
    highest: Vec<f64>, // corner in every square of cells
}

/// Land over a grid. Columns run along x, rows along z, the first row farthest back; the middle of the grid is at zero.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    columns: usize,
    rows: usize,
    spacing: [f64; 2],
    nodes: Vec<Node>,
    levels: Vec<Level>, // from single cells to one square around all of them; none if there is no cell
}

/// The surface at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lie {
    /// How high it is.
    pub height: f64,
    /// Upright on it, of length one.
    pub normal: Vec3,
}

/// Where a ray meets the land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// How far along the ray.
    pub distance: f64,
    /// The place in the world.
    pub at: Vec3,
    /// The place in the grid: column and row, with the way between two of them as a fraction.
    pub grid: [f64; 2],
    /// Upright on the surface or the wall, of length one.
    pub normal: Vec3,
    /// Whether it is a side of the land and not its surface.
    pub wall: bool,
}

struct Path {
    from: Vec3,
    along: Vec3,
    inverse: Vec3, // one divided by the direction
}

type Stretch = [f64; 2]; // of a path, from one distance to another

impl Path {
    fn height(&self, distance: f64) -> f64 {
        self.from.y + self.along.y * distance
    }

    fn between(from: f64, inverse: f64, [low, high]: [f64; 2], [start, end]: Stretch) -> Option<Stretch> {
        let (a, b) = if inverse.is_infinite() {
            if from < low || from > high {
                return None;
            }
            (start, end)
        } else {
            ((low - from) * inverse, (high - from) * inverse)
        };
        let part = [start.max(a.min(b)), end.min(a.max(b))];
        (part[0] <= part[1]).then_some(part)
    }

    /// When a coordinate passes a value, and whether it comes from below. One that stands still has passed long ago or
    /// never will.
    fn passes(from: f64, inverse: f64, value: f64) -> (f64, bool) {
        if inverse.is_infinite() {
            (if from < value { f64::INFINITY } else { f64::NEG_INFINITY }, true)
        } else {
            ((value - from) * inverse, inverse > 0.0)
        }
    }
}

fn limited(before: f64, after: f64) -> f64 {
    match (before.is_nan(), after.is_nan()) {
        (true, true) => 0.0,
        (true, false) => after,
        (false, true) => before,
        _ if (before > 0.0) != (after > 0.0) => 0.0,
        _ => {
            let most = STEEPEST * before.abs().min(after.abs());
            f64::midpoint(before, after).clamp(-most, most)
        }
    }
}

/// How much each control point of a cubic counts in its blossom at three arguments: with all the same in its value
/// there, with the two ends of an interval, mixed, in the control points of the piece between them.
fn blossom(arguments: [f64; 3]) -> [f64; 4] {
    let mut weights = [1.0, 0.0, 0.0, 0.0];
    for t in arguments {
        for k in (1..4).rev() {
            weights[k] = weights[k] * (1.0 - t) + weights[k - 1] * t;
        }
        weights[0] *= 1.0 - t;
    }
    weights
}

fn dot(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

type Patch = [[f64; 4]; 4]; // control points, row by row

/// The diagonal of the part of a patch between two columns and two rows: a polynomial of degree six in Bernstein form.
fn diagonal(patch: &Patch, [u0, u1]: [f64; 2], [v0, v1]: [f64; 2]) -> [f64; 7] {
    // Two cubics multiplied: what the products of their coefficients count in the coefficients of the product.
    const SHARE: [[f64; 4]; 4] =
        [[1.0, 0.5, 0.2, 0.05], [0.5, 0.6, 0.45, 0.2], [0.2, 0.45, 0.6, 0.5], [0.05, 0.2, 0.5, 1.0]];
    let across = [[u0, u0, u0], [u0, u0, u1], [u0, u1, u1], [u1, u1, u1]].map(blossom);
    let down = [[v0, v0, v0], [v0, v0, v1], [v0, v1, v1], [v1, v1, v1]].map(blossom);
    let mut sum = [0.0; 7];
    for (i, across) in across.iter().enumerate() {
        let column = [0, 1, 2, 3].map(|row: usize| dot(&patch[row], across));
        for (j, down) in down.iter().enumerate() {
            sum[i + j] += SHARE[j][i] * dot(&column, down);
        }
    }
    sum
}

/// The first place from 0 to 1 where a polynomial in Bernstein form that begins above zero is not above it any more; to
/// within `fine`, and a place where it comes that close without touching counts too.
fn first_zero(c: &[f64; 7], fine: f64) -> Option<f64> {
    if c[0] <= 0.0 {
        return Some(0.0);
    }
    // Descartes: no more roots than changes of sign.
    match c.windows(2).filter(|w| (w[0] > 0.0) != (w[1] > 0.0)).count() {
        0 => None,
        _ if fine >= 1.0 => Some(0.0),
        1 => Some(only_zero(c, fine)),
        _ => {
            let (mut left, mut right) = (*c, *c);
            for (k, left) in left.iter_mut().enumerate().skip(1) {
                for i in 0..7 - k {
                    right[i] = right[i].midpoint(right[i + 1]);
                }
                *left = right[0];
            }
            let nearer = first_zero(&left, fine * 2.0).map(|s| s * 0.5);
            nearer.or_else(|| first_zero(&right, fine * 2.0).map(|s| 0.5 + s * 0.5))
        }
    }
}

/// The root of one that has just one: false position, with the Illinois rule against an end that never moves.
fn only_zero(c: &[f64; 7], fine: f64) -> f64 {
    let c = [c[0], 6.0 * c[1], 15.0 * c[2], 20.0 * c[3], 15.0 * c[4], 6.0 * c[5], c[6]];
    let value = |s: f64| {
        let (mut sum, mut power) = (c[0], 1.0);
        for c in &c[1..] {
            power *= s;
            sum = sum * (1.0 - s) + c * power;
        }
        sum
    };
    let ([mut low, mut above], [mut high, mut below]) = ([0.0, c[0]], [1.0, c[6]]);
    let mut last = 0.0;
    while high - low > fine {
        // A step of its own size away from either end, or the last digits would never settle.
        let s = (low + (high - low) * above / (above - below)).max(low + fine * 0.5).min(high - fine * 0.5);
        let height = value(s);
        if height > 0.0 {
            (low, above) = (s, height);
            below *= if last > 0.0 { 0.5 } else { 1.0 };
        } else {
            (high, below) = (s, height);
            above *= if last < 0.0 { 0.5 } else { 1.0 };
        }
        last = if height > 0.0 { 1.0 } else { -1.0 };
    }
    high
}

impl Field {
    /// Land from heights, row by row, with `columns` in a row and a distance between columns and between rows. A height
    /// that is not a finite number is a hole: nobody measured there, so there is no land. It is an error if the heights
    /// do not fill the rows or a number is too large to compute with.
    pub fn new(heights: &[f64], columns: usize, spacing: [f64; 2]) -> Result<Self, BadField> {
        let rows = heights.len() / columns.max(1);
        if rows * columns != heights.len() {
            return Err(BadField::Ragged(heights.len(), columns));
        }
        if !spacing.iter().all(|s| *s > 0.0 && *s <= LIMIT) {
            return Err(BadField::Spacing);
        }
        if let Some(i) = heights.iter().position(|h| h.is_finite() && h.abs() > LIMIT) {
            return Err(BadField::Height(i / columns, i % columns));
        }
        let height = |row: usize, column: usize| {
            // One row or column before the first wraps around to a number that is out of range as well.
            if row < rows && column < columns { heights[row * columns + column] } else { f64::NAN }
        };
        // What is infinite is a hole as well, and what a hole takes part in is not a number.
        let rise = |from: f64, to: f64| if (to - from).is_finite() { to - from } else { f64::NAN };
        let nodes = (0..heights.len()).map(|i| {
            let (row, column) = (i / columns, i % columns);
            let here = height(row, column);
            let across = [height(row, column.wrapping_sub(1)), height(row, column + 1)];
            let down = [height(row.wrapping_sub(1), column), height(row + 1, column)];
            Node { height: here, rise: [across, down].map(|[a, b]| limited(rise(a, here), rise(here, b))) }
        });
        let mut field = Self { columns, rows, spacing, nodes: nodes.collect(), levels: Vec::new() };
        if rows > 1 && columns > 1 {
            field.raise_pyramid();
        }
        Ok(field)
    }

    fn raise_pyramid(&mut self) {
        let cells = (0..self.rows - 1).flat_map(|row| (0..self.columns - 1).map(move |column| (row, column)));
        let highest =
            cells.map(|(row, column)| self.corners(row, column).map_or(f64::NEG_INFINITY, |c| c[1])).collect();
        let mut level = Level { columns: self.columns - 1, highest };
        while level.highest.len() > 1 {
            let (columns, rows) = (level.columns, level.highest.len() / level.columns);
            let half = columns.div_ceil(2);
            let mut next = vec![f64::NEG_INFINITY; half * rows.div_ceil(2)];
            for (i, highest) in level.highest.iter().enumerate() {
                let above = &mut next[i / columns / 2 * half + i % columns / 2];
                *above = above.max(*highest);
            }
            self.levels.push(core::mem::replace(&mut level, Level { columns: half, highest: next }));
        }
        self.levels.push(level);
    }

    fn corners(&self, row: usize, column: usize) -> Option<[f64; 2]> {
        let at = row * self.columns + column;
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        for node in [at, at + 1, at + self.columns, at + self.columns + 1] {
            let height = self.nodes[node].height;
            if !height.is_finite() {
                return None;
            }
            range = [range[0].min(height), range[1].max(height)];
        }
        Some(range)
    }

    /// Samples in a row.
    pub const fn columns(&self) -> usize {
        self.columns
    }

    /// Rows of samples.
    pub const fn rows(&self) -> usize {
        self.rows
    }

    /// The distance between columns and between rows.
    pub const fn spacing(&self) -> [f64; 2] {
        self.spacing
    }

    /// The height of a sample; nothing if it is a hole or not in the grid.
    pub fn sample(&self, row: usize, column: usize) -> Option<f64> {
        let inside = row < self.rows && column < self.columns;
        inside.then(|| self.nodes[row * self.columns + column].height).filter(|height| height.is_finite())
    }

    /// Where a place in the grid, column and row, is in the world, at a height.
    pub fn world(&self, [column, row]: [f64; 2], height: f64) -> Vec3 {
        let middle = [self.columns, self.rows].map(|n| n.saturating_sub(1) as f64 * 0.5);
        vec3((column - middle[0]) * self.spacing[0], height, (row - middle[1]) * self.spacing[1])
    }

    /// The place in the grid, column and row, above or below which a place in the world is.
    pub fn grid(&self, at: Vec3) -> [f64; 2] {
        let middle = [self.columns, self.rows].map(|n| n.saturating_sub(1) as f64 * 0.5);
        [at.x / self.spacing[0] + middle[0], at.z / self.spacing[1] + middle[1]]
    }

    fn patch(&self, row: usize, column: usize) -> Patch {
        let node = |down: usize, right: usize| self.nodes[(row + down) * self.columns + column + right];
        core::array::from_fn(|j| {
            core::array::from_fn(|i| {
                let Node { height, rise } = node(j / 2, i / 2);
                // The two outer ones are the corners, the two inner ones a third of the way along the slope.
                let part = [0.0, 1.0 / 3.0, -1.0 / 3.0, 0.0];
                height + rise[0] * part[i] + rise[1] * part[j]
            })
        })
    }

    /// The surface at a place in the grid, column and row; nothing where there is no land.
    pub fn lie(&self, [column, row]: [f64; 2]) -> Option<Lie> {
        let inside = |at: f64, count: usize| at >= 0.0 && at <= count.saturating_sub(1) as f64 && count > 1;
        if !inside(column, self.columns) || !inside(row, self.rows) {
            return None;
        }
        // On a line of the grid two cells meet, and one of them may be a hole.
        let cells = |at: f64, count: usize| {
            let after = floor(at) as usize;
            [after.min(count - 2), if after as f64 == at { after.saturating_sub(1) } else { after }]
        };
        let (across, down) = (cells(column, self.columns), cells(row, self.rows));
        let cells = down.into_iter().flat_map(|back| across.map(|left| (back, left)));
        let (back, left) = cells.into_iter().find(|(back, left)| self.corners(*back, *left).is_some())?;
        Some(self.lie_in(&self.patch(back, left), [column - left as f64, row - back as f64]))
    }

    fn lie_in(&self, patch: &Patch, [u, v]: [f64; 2]) -> Lie {
        // The blossom with one argument at an end: the difference between the two ends is a third of the derivative.
        let [(across, rise), (down, fall)] = [u, v].map(|t| {
            let (ahead, behind) = (blossom([t, t, 1.0]), blossom([t, t, 0.0]));
            (blossom([t; 3]), core::array::from_fn(|k| 3.0 * (ahead[k] - behind[k])))
        });
        let along = |weights: &[f64; 4]| [0, 1, 2, 3].map(|row: usize| dot(&patch[row], weights));
        let column = along(&across);
        let slope = [dot(&along(&rise), &down) / self.spacing[0], dot(&column, &fall) / self.spacing[1]];
        let size = inverse_sqrt(1.0 + slope[0] * slope[0] + slope[1] * slope[1]);
        Lie { height: dot(&column, &down), normal: vec3(-slope[0], 1.0, -slope[1]) * size }
    }

    /// The sample, row and column, nearest to where a ray hits the land; nothing if that is under water, or nowhere.
    pub fn sample_on(&self, ray: &Ray) -> Option<(usize, usize)> {
        let hit = self.cast(ray).filter(|hit| hit.at.y >= 0.0)?;
        Some(((hit.grid[1] + 0.5) as usize, (hit.grid[0] + 0.5) as usize))
    }

    /// The first place where a ray is not above the surface any more, to within [`TOLERANCE`]. A ray that begins in the
    /// land hits it at once, and one that comes from outside, below the surface, hits a wall. Time grows with the
    /// logarithm of the size of the land, and with how many ridges the ray nearly touches.
    pub fn cast(&self, ray: &Ray) -> Option<Hit> {
        let top = self.levels.last()?;
        let [column, row] = self.grid(ray.from);
        let along = vec3(ray.along.x / self.spacing[0], ray.along.y, ray.along.z / self.spacing[1]);
        // A hair lower, or it would be up to the last digit whether a ray hits that just touches a summit.
        let path =
            Path { from: vec3(column, ray.from.y - 0.01 * TOLERANCE, row), along, inverse: along.map(f64::recip) };
        if !(along.dot(along) > 0.0 && path.from.dot(path.from).is_finite()) {
            return None;
        }
        let whole = [0.0, f64::INFINITY];
        let part = Path::between(path.from.x, path.inverse.x, [0.0, (self.columns - 1) as f64], whole)?;
        let part = Path::between(path.from.z, path.inverse.z, [0.0, (self.rows - 1) as f64], part)?;
        let part = Path::between(path.from.y, path.inverse.y, [f64::NEG_INFINITY, top.highest[0]], part)?;
        self.descend(&path, self.levels.len() - 1, [0, 0], part)
    }

    fn descend(&self, path: &Path, level: usize, [column, row]: [usize; 2], [start, end]: Stretch) -> Option<Hit> {
        let Level { columns, highest } = &self.levels[level];
        if column >= *columns || row * columns >= highest.len() {
            return None;
        }
        let lowest = path.height(if path.along.y < 0.0 { end } else { start });
        if highest[row * columns + column] < lowest {
            return None;
        }
        let Some(below) = level.checked_sub(1) else {
            return self.strike(path, [column, row], [start, end]);
        };
        let middle = |square: usize| ((2 * square + 1) << below) as f64;
        let (across, right) = Path::passes(path.from.x, path.inverse.x, middle(column));
        let (down, front) = Path::passes(path.from.z, path.inverse.z, middle(row));
        let mut from = start;
        for to in [across.min(down), across.max(down), end] {
            let to = to.min(end);
            if to > from {
                let square = [
                    2 * column + usize::from((from >= across) == right),
                    2 * row + usize::from((from >= down) == front),
                ];
                if let Some(hit) = self.descend(path, below, square, [from, to]) {
                    return Some(hit);
                }
                from = to;
            }
            if to == end {
                break;
            }
        }
        None
    }

    fn strike(&self, path: &Path, [column, row]: [usize; 2], [start, end]: Stretch) -> Option<Hit> {
        let [lowest, highest] = self.corners(row, column)?;
        // Above the highest corner there is nothing, and below the lowest there is only land.
        let [from, to] = Path::between(path.from.y, path.inverse.y, [f64::NEG_INFINITY, highest], [start, end])?;
        let to = if path.along.y < 0.0 { to.min((lowest - path.from.y) * path.inverse.y).max(from) } else { to };
        let patch = self.patch(row, column);
        let place = |t: f64| {
            let across = path.from.x + path.along.x * t - column as f64;
            let down = path.from.z + path.along.z * t - row as f64;
            [across.clamp(0.0, 1.0), down.clamp(0.0, 1.0)]
        };
        let ([u0, v0], [u1, v1]) = (place(from), place(to));
        let (high, low) = (path.height(from), path.height(to));
        let mut clearance = diagonal(&patch, [u0, u1], [v0, v1]);
        for (k, c) in clearance.iter_mut().enumerate() {
            *c = high + (low - high) * (k as f64 / 6.0) - *c;
        }
        if path.along.y < 0.0 && path.height(end) <= lowest {
            // At this end it is in the land, whatever rounding says.
            clearance[6] = clearance[6].min(0.0);
        }
        let part = first_zero(&clearance, TOLERANCE / (to - from).max(TOLERANCE))?;
        let distance = from + (to - from) * part;
        let [u, v] = place(distance);
        let [x, y, z] = [column as f64 + u, path.height(distance), row as f64 + v];
        let wall = part == 0.0 && clearance[0] < -TOLERANCE;
        let normal = if wall { self.wall(path, [u, v]) } else { self.lie_in(&patch, [u, v]).normal };
        Some(Hit { distance, at: self.world([x, z], y), grid: [x, z], normal, wall })
    }

    fn wall(&self, path: &Path, [u, v]: [f64; 2]) -> Vec3 {
        let [across, down] = [(u, self.spacing[0]), (v, self.spacing[1])].map(|(t, size)| t.min(1.0 - t) * size);
        if across <= down { vec3(-path.along.x.signum(), 0.0, 0.0) } else { vec3(0.0, 0.0, -path.along.z.signum()) }
    }

    /// How high one has to be at a place in the world to be at least `clearance` above the land and the water, there
    /// and, less and less, around it: a tent stands over every sample, so that the height never jumps, not even at a
    /// wall.
    pub fn above(&self, x: f64, z: f64, clearance: f64) -> f64 {
        const FALL: f64 = 1.2; // how steeply the tents do
        // The highest corner of the cell below may be this far away.
        let cell = sqrt(self.spacing[0] * self.spacing[0] + self.spacing[1] * self.spacing[1]);
        let mut floor: f64 = 0.0;
        for (i, node) in self.nodes.iter().enumerate() {
            if node.height > floor {
                let pole = self.world([(i % self.columns) as f64, (i / self.columns) as f64], 0.0);
                let away = sqrt((pole.x - x) * (pole.x - x) + (pole.z - z) * (pole.z - z));
                floor = floor.max(node.height - FALL * (away - cell).max(0.0));
            }
        }
        floor + clearance
    }
}

#[cfg(test)]
pub(super) mod tests {
    extern crate std;
    use super::*;
    use proptest::prelude::*;

    /// Heights, some of them below the water and some of them missing, and how many there are in a row.
    pub(crate) fn heights() -> impl Strategy<Value = (Vec<f64>, usize)> {
        let height = prop_oneof![6 => -2.0..6.0, 2 => Just(0.0), 1 => Just(f64::NAN)];
        (2_usize..12, 2_usize..9).prop_flat_map(move |(columns, rows)| {
            (prop::collection::vec(height.clone(), columns * rows), Just(columns))
        })
    }

    const SPACING: [f64; 2] = [1.0, 1.7];

    /// The surface written down a second time, from the definition: cubic pieces along the rows and the columns, added,
    /// less the bilinear piece that is in both.
    fn independent(heights: &[f64], columns: usize, [x, z]: [f64; 2]) -> Option<f64> {
        let rows = heights.len() / columns;
        let get = |c: isize, r: isize| {
            let inside = (0..columns as isize).contains(&c) && (0..rows as isize).contains(&r);
            if inside { heights[r as usize * columns + c as usize] } else { f64::NAN }
        };
        if !(0.0..=(columns - 1) as f64).contains(&x) || !(0.0..=(rows - 1) as f64).contains(&z) {
            return None;
        }
        let (c, r) = ((x as isize).min(columns as isize - 2), (z as isize).min(rows as isize - 2));
        let (u, v) = (x - c as f64, z - r as f64);
        let slope = |at: &dyn Fn(isize) -> f64| {
            let (before, after) = (at(0) - at(-1), at(1) - at(0));
            let [before, after] = [before, after].map(|d| if d.is_nan() { None } else { Some(d) });
            match (before, after) {
                (Some(a), Some(b)) if a * b <= 0.0 => 0.0,
                (Some(a), Some(b)) => a.signum() * f64::midpoint(a, b).abs().min(1.5 * a.abs()).min(1.5 * b.abs()),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => 0.0,
            }
        };
        let hermite = |at: &dyn Fn(isize) -> f64, t: f64| {
            let (s0, s1) = (slope(at), slope(&|k| at(k + 1)));
            let (t2, t3) = (t * t, t * t * t);
            at(0) * (2.0 * t3 - 3.0 * t2 + 1.0)
                + s0 * (t3 - 2.0 * t2 + t)
                + at(1) * (3.0 * t2 - 2.0 * t3)
                + s1 * (t3 - t2)
        };
        let ease = |a: f64, b: f64, t: f64| a + (b - a) * t * t * (3.0 - 2.0 * t);
        let along = |down: isize| hermite(&|k| get(c + k, r + down), u);
        let across = |right: isize| hermite(&|k| get(c + right, r + k), v);
        let both = ease(ease(get(c, r), get(c + 1, r), u), ease(get(c, r + 1), get(c + 1, r + 1), u), v);
        Some(ease(along(0), along(1), v) + ease(across(0), across(1), u) - both).filter(|h| h.is_finite())
    }

    proptest! {
        #[test]
        fn the_surface_keeps_to_its_samples((heights, columns) in heights(), at in (0.0..1.0, 0.0..1.0)) {
            let field = Field::new(&heights, columns, SPACING).unwrap();
            for (row, column) in (0..field.rows - 1).flat_map(|row| (0..columns - 1).map(move |column| (row, column))) {
                let lie = |u: f64, v: f64| field.lie([column as f64 + u, row as f64 + v]).map(|lie| lie.height);
                let Some([lowest, highest]) = field.corners(row, column) else {
                    prop_assert_eq!(lie(at.0, at.1), None);
                    continue;
                };
                let height = lie(at.0, at.1).unwrap();
                prop_assert!(height >= lowest - 1e-12 && height <= highest + 1e-12, "{} outside {}..{}", height, lowest, highest);
                let expected = independent(&heights, columns, [column as f64 + at.0, row as f64 + at.1]).unwrap();
                prop_assert!((height - expected).abs() < 1e-12);
                prop_assert!((lie(0.0, 0.0).unwrap() - heights[row * columns + column]).abs() < 1e-12);
                let up = (heights[row * columns + column + 1] - heights[row * columns + column]).signum();
                let steps: Vec<f64> = (0..=20).map(|k| lie(f64::from(k) / 20.0, 0.0).unwrap() * up).collect();
                prop_assert!(steps.windows(2).all(|w| w[1] >= w[0] - 1e-12));
            }
        }

        #[test]
        fn the_surface_has_no_kinks_and_its_normal_is_exact((heights, columns) in heights(), at in (0.01..0.99, 0.01..0.99)) {
            let field = Field::new(&heights, columns, SPACING).unwrap();
            for (row, column) in (0..field.rows - 1).flat_map(|row| (1..columns - 1).map(move |column| (row, column))) {
                if field.corners(row, column).is_none() {
                    continue;
                }
                let patch = field.patch(row, column);
                if field.corners(row, column - 1).is_some() {
                    let left = field.lie_in(&field.patch(row, column - 1), [1.0, at.1]).normal;
                    prop_assert!((left - field.lie_in(&patch, [0.0, at.1]).normal).length() < 1e-9);
                }
                let height = |u: f64, v: f64| field.lie_in(&patch, [u, v]).height;
                let along = (height(at.0 + 1e-6, at.1) - height(at.0 - 1e-6, at.1)) / (2e-6 * SPACING[0]);
                let down = (height(at.0, at.1 + 1e-6) - height(at.0, at.1 - 1e-6)) / (2e-6 * SPACING[1]);
                let normal = field.lie_in(&patch, [at.0, at.1]).normal;
                prop_assert!((normal - vec3(-along, 1.0, -down).unit()).length() < 1e-6);
            }
        }

        /// The oracle walks along the ray in thousands of small steps and asks the surface that is written down above.
        /// Rays begin anywhere, in the land and below it too, and a third of them are almost level.
        #[test]
        fn a_ray_hits_where_a_dense_march_does(
            (heights, columns) in heights(),
            from in (-1.0..12.0, -4.0..8.0, -1.0..9.0),
            to in (-1.0..12.0, -4.0..8.0, -1.0..9.0),
            level in 0..3,
        ) {
            let field = Field::new(&heights, columns, SPACING).unwrap();
            let start = field.world([from.0, from.2], from.1);
            let aim = if level == 0 { from.1 + 0.01 * to.1 } else { to.1 };
            let ray = Ray { from: start, along: (field.world([to.0, to.2], aim) - start).unit() };
            let depth = |t: f64| {
                let at = ray.at(t);
                independent(&heights, columns, field.grid(at)).map_or(f64::NEG_INFINITY, |height| height - at.y)
            };
            let hit = field.cast(&ray);
            let end = hit.map_or(40.0, |hit| hit.distance - 2.0 * TOLERANCE);
            for k in 0..3000 {
                let t = 40.0 * f64::from(k) / 3000.0;
                prop_assert!(t > end || depth(t) < 1e-6, "in the land at {} but {:?}", t, hit);
            }
            if let Some(hit) = hit {
                prop_assert!((hit.at - ray.at(hit.distance)).length() < TOLERANCE);
                if hit.wall {
                    prop_assert!(depth(hit.distance + 1e-6) > 0.0);
                    prop_assert!(hit.distance == 0.0 || depth(hit.distance - 1e-6) < 0.0);
                } else {
                    prop_assert!(depth(hit.distance).abs() < 1e-5, "{} above", -depth(hit.distance));
                }
            }
        }
    }

    fn peak() -> Field {
        let mut heights = [1.0; 25];
        heights[12] = 4.0;
        Field::new(&heights, 5, [1.0, 1.0]).unwrap()
    }

    proptest! {
        /// Random polynomials change their sign often, and the oracle looks at each in ten thousand places.
        #[test]
        fn the_first_zero_is_the_first(c in prop::array::uniform7(-1.0..1.0)) {
            const TIMES: [f64; 7] = [1.0, 6.0, 15.0, 20.0, 15.0, 6.0, 1.0];
            let value = |s: f64| (0..7).map(|k| TIMES[k] * c[k] * s.powi(k as i32) * (1.0 - s).powi(6 - k as i32)).sum::<f64>();
            let found = first_zero(&c, 1e-9);
            let before = found.unwrap_or(1.0);
            for k in 0..10_000 {
                let s = f64::from(k) / 10_000.0;
                prop_assert!(s >= before || value(s) > 0.0, "{} at {}, before {:?}", value(s), s, found);
            }
            prop_assert!(found.is_none_or(|s| s == 0.0 || value(s).abs() < 1e-7));
        }
    }

    #[test]
    fn rays_along_the_grid_and_straight_down_are_no_exception() {
        let ray = |from: Vec3, along: Vec3| peak().cast(&Ray { from, along });
        let down = ray(vec3(0.0, 9.0, 0.0), -Vec3::UP).unwrap();
        assert!((down.distance - 5.0).abs() < 1e-6 && (down.normal - Vec3::UP).length() < 1e-9 && !down.wall);
        assert_eq!(ray(vec3(0.0, 9.0, 0.0), Vec3::UP), None);
        let side = ray(vec3(-7.0, 0.5, 0.0), vec3(1.0, 0.0, 0.0)).unwrap();
        assert!(side.wall && side.normal == vec3(-1.0, 0.0, 0.0) && (side.distance - 5.0).abs() < 1e-9);
        // Level with the top it touches in one point, and a hair above it passes.
        assert!((ray(vec3(-7.0, 4.0, 0.0), vec3(1.0, 0.0, 0.0)).unwrap().distance - 7.0).abs() < 1e-3);
        assert_eq!(ray(vec3(-7.0, 4.0 + 1e-6, 0.0), vec3(1.0, 0.0, 0.0)), None);
        let inside = ray(vec3(0.0, 2.0, 0.0), Vec3::UP).unwrap();
        assert_eq!((inside.distance, inside.wall), (0.0, true));
    }

    #[test]
    fn what_is_no_land_is_refused_or_empty() {
        assert_eq!(Field::new(&[1.0; 5], 2, SPACING), Err(BadField::Ragged(5, 2)));
        assert_eq!(Field::new(&[1.0], 0, SPACING), Err(BadField::Ragged(1, 0)));
        assert_eq!(Field::new(&[1.0; 4], 2, [1.0, f64::NAN]), Err(BadField::Spacing));
        assert_eq!(Field::new(&[1.0, 1.0, 1e9, 1.0], 2, SPACING), Err(BadField::Height(1, 0)));
        let ray = Ray { from: vec3(0.0, 9.0, 0.0), along: -Vec3::UP };
        for (heights, columns) in [(&[][..], 0), (&[], 3), (&[2.0; 3], 3), (&[f64::INFINITY; 9], 3)] {
            let field = Field::new(heights, columns, SPACING).unwrap();
            assert_eq!((field.cast(&ray), field.lie([0.0, 0.0])), (None, None));
        }
        for bad in [Vec3::ZERO, vec3(f64::NAN, 1.0, 0.0), vec3(f64::INFINITY, 0.0, 0.0)] {
            assert_eq!(peak().cast(&Ray { from: ray.from, along: bad }), None);
            assert_eq!(peak().cast(&Ray { from: bad * f64::NAN, along: ray.along }), None);
        }
    }
}
