//! The past as land, drawn: rays through the characters of a terminal.
//!
//! Every character cell gets as many rays as the terminal can show parts of it, and [`omni_lumen::cells`] then finds the
//! character and the two colours that come closest. The land and the light on it are worked out once and kept; to turn
//! the eye costs only the rays. Rows of pixels do not depend on each other, so all cores share them.

use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{busiest, ends, put};
use super::{Rect, style};
use crate::app::history::History;
use crate::app::laws::Watched;
use crate::app::overlook::{Eye, FIRST, Field as Fold, Overlook, Reading};
use crate::app::{Mode, Model};
use omni_core::fmt::{Bytes, Clock, Uptime};
use omni_lumen::cells::{Cells, Family, Palette, fit_row};
use omni_lumen::land::camera::{Camera, View};
use omni_lumen::land::field::Field;
use omni_lumen::land::ground::{Ground, cracks, earth};
use omni_lumen::land::sky::{Air, Sky};
use omni_lumen::land::trace::{Mark, Marker, Matter, Scene, Spot, sample_under};
use omni_lumen::light::{self, Light, Picture, from_srgb, tone};
use omni_maths::space::{Vec3, vec3};
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use std::ops::Range;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How wide and deep the land is, and how high at 100 %, in units of its own.
const EXTENT: (f64, f64) = (144.0, 84.0);
const HIGH: f64 = 23.0;
/// Kilometres of air to a unit.
const AIR: f64 = 0.12;
/// The angle between the upper and the lower edge of the picture.
const OPENING: f64 = 0.54;
/// The part of the picture that the land may fill, across and upwards. The rest is for sky, water and names.
const ROOM: [f64; 2] = [0.94, 0.8];
/// How rough the water is while the sun stands over it: rough enough to draw a path of light.
const RIPPLE: f64 = 0.002;
/// Longer than this no picture may take while something moves.
const SLOW: Duration = Duration::from_millis(40);
/// How freely the 240 colours of a lesser terminal are mixed, and which of them: see [`Palette::calm`].
const CALM: (f64, f64) = (0.5, 0.11);
/// A pixel that differs from its neighbour by more than this lies on an edge.
const EDGE: f64 = 0.03;
/// With ink alone there are at most as many lines as fit into the height of the picture with this distance.
const LINE: usize = 11;
/// The part of a cell that the darkest letter covers.
const INK: f64 = 0.36;
/// How brightly the samples glow that broke a law.
const EMBER: f64 = 0.9;
/// How wide the lines are on land that is only expected, as a part of the way from sample to sample.
const LINES: f64 = 0.1;
/// So many summits bear a name.
const NAMED: usize = 4;

/// When it is on the land.
struct Hour {
    /// The sun: its height and its turn from the front, in radians.
    sun: (f64, f64),
    haze: f64,
    /// The moon, as a part of the full one.
    moon: f64,
    bright: f64,
    /// How much brighter with 256 colours, among which there is no dark blue: it would turn to grey.
    lift: f64,
    /// How much more vivid with them: between grey and a strong dark colour there is nothing, and a pale one turns to grey.
    vivid: f64,
    /// The colour of what is only expected: far from that of the lit land and from that of heat.
    glass: Rgb,
}

/// Every theme has its own hour: the light of the land is that of the panels.
fn hour(theme: &Theme) -> Hour {
    match theme.name {
        "nebula" => Hour {
            sun: (-0.12, -0.14),
            haze: 0.8,
            moon: 1.0,
            bright: 0.8,
            lift: 2.0,
            vivid: 0.0,
            glass: Rgb(94, 231, 255),
        },
        "aurora" => Hour {
            sun: (-0.42, 2.6),
            haze: 0.5,
            moon: 0.01,
            bright: 0.95,
            lift: 3.4,
            vivid: 0.05,
            glass: Rgb(94, 255, 176),
        },
        "ember" => Hour {
            sun: (0.04, 3.35),
            haze: 0.8,
            moon: 1.0,
            bright: 0.45,
            lift: 1.7,
            vivid: 0.08,
            glass: Rgb(140, 200, 255),
        },
        _ => Hour {
            sun: (0.6, -0.6),
            haze: 0.6,
            moon: 1.0,
            bright: 1.15,
            lift: 2.0,
            vivid: 0.04,
            glass: Rgb(150, 190, 255),
        },
    }
}

/// What is kept from one picture to the next.
#[derive(Debug, Default)]
pub(super) struct Easel {
    air: Option<(&'static str, Sky)>,
    /// The land as it is lit in this theme, and what it was made of.
    ground: Option<(&'static str, Fold, Ground)>,
    cells: Option<Cells>,
    /// Where the last picture is, from where it was taken, how many pixels a cell has, and how high the water stood.
    view: Option<(Rect, View, (f64, f64), f64)>,
    /// Whether the rays of the last picture took too long for motion.
    slow: bool,
}

impl Easel {
    /// Gets everything ready that does not depend on the eye.
    fn prepare(&mut self, fold: &Fold, theme: &Theme) {
        if self.air.as_ref().is_none_or(|(name, _)| *name != theme.name) {
            let hour = hour(theme);
            let sun = Vec3::from_angles(hour.sun.1, hour.sun.0);
            self.air = Some((theme.name, Sky::new(Air::new(hour.haze), sun, hour.moon, 7)));
        }
        let Some((_, sky)) = &self.air else { return };
        let ground = match self.ground.take() {
            Some((name, old, ground)) if old.is(fold) => {
                Some(if name == theme.name { ground } else { ground.under(sky) })
            }
            _ => lay(fold).map(|field| Ground::new(field, sky)),
        };
        self.ground = ground.map(|ground| (theme.name, fold.clone(), ground));
    }

    /// The sample whose land is seen in a cell of the screen.
    pub(super) fn pick(&self, column: u16, row: u16) -> Option<u64> {
        let ((area, view, scale, sea), (_, fold, ground)) = (self.view.as_ref()?, self.ground.as_ref()?);
        let middle = |at: u16, from: u16, size: f64| Some((f64::from(at.checked_sub(from)?) + 0.5) * size);
        let ray = view.ray(middle(column, area.x, scale.0)?, middle(row, area.y, scale.1)?);
        let ((row, column), _) = sample_under(ground.field(), *sea, &ray)?;
        fold.seq(row, column)
    }
}

/// The land that belongs to a folded past.
fn lay(fold: &Fold) -> Option<Field> {
    let (wide, deep) = fold.size;
    // What is not known stays unknown: `max` would make ground of it.
    let heights: Vec<f64> = fold.heights.iter().map(|h| if *h < 0.001 { 0.02 } else { h * HIGH }).collect();
    Field::new(&heights, wide, [EXTENT.0 / (wide - 1) as f64, EXTENT.1 / (deep - 1) as f64]).ok()
}

/// Which samples of the land broke a law.
pub(super) fn embers(fold: &Fold, broken: &[Range<u64>]) -> Vec<bool> {
    let (wide, deep) = fold.size;
    let within = |seq: u64| broken.iter().any(|some| some.start < seq + fold.step as u64 && seq < some.end);
    (0..wide * deep).map(|i| fold.seq(i / wide, i % wide).is_some_and(within)).collect()
}

/// Earth and snow for what has been, an ember where a law was broken, and for what is only expected a dark glass on
/// which its samples are drawn as lines: the surer they are, the brighter.
pub(super) fn matter<'a>(fold: &'a Fold, embers: &'a [bool], theme: &Theme) -> impl Fn(&Spot) -> Matter + 'a {
    let solid = earth(HIGH);
    let light = |colour: Rgb| from_srgb([colour.0, colour.1, colour.2]);
    let (ember, line) = (light(theme.crit), light(hour(theme).glass));
    let (wide, deep) = fold.size;
    let any = embers.contains(&true);
    move |spot| {
        let [across, along] = spot.grid;
        let (column, row) = ((across + 0.5) as usize, (along + 0.5) as usize);
        if let Some(sure) = fold.sureness(row.min(deep - 1), column.min(wide - 1)) {
            // A line that is thinner than a pixel is drawn as wide as one, and as much fainter.
            let drawn = |at: f64, thin: f64, pixel: f64| {
                let (away, wide) = ((at - at.round()).abs(), pixel.max(thin));
                (-(away / wide).powi(2)).exp() * thin / wide
            };
            // Ten of them make up the whole height, and a dozen a row.
            let (tenth, some) = (HIGH / 10.0, (wide / 12).max(1) as f64);
            // A wall lies in a line of the samples itself, and level ground in one of the height.
            let lines = [
                (spot.normal.x.abs() < 0.99, across / some, LINES / 2.0, spot.pixel[0] / some),
                (spot.normal.z.abs() < 0.99, along, LINES / 2.0, spot.pixel[1]),
                (spot.wall, spot.height / tenth, LINES, spot.pixel[2] / tenth),
            ]
            .map(|(there, at, thin, pixel)| if there { drawn(at, thin, pixel) } else { 0.0 });
            let bright = 0.02 + lines.into_iter().fold(0.0, f64::max);
            return Matter { part: line * 0.03, glow: line * (bright * (0.2 + 1.8 * sure * sure)) };
        }
        let mut matter = solid(spot);
        if any {
            let (c, r) = (across as usize, along as usize);
            let (right, down) = (across - c as f64, along - r as f64);
            let lit = |r: usize, c: usize| f64::from(u8::from(embers.get(r * wide + c) == Some(&true) && c < wide));
            let upper = lit(r, c) * (1.0 - right) + lit(r, c + 1) * right;
            let lower = lit(r + 1, c) * (1.0 - right) + lit(r + 1, c + 1) * right;
            let heat = upper * (1.0 - down) + lower * down;
            // The crust is dark; the light comes from between it.
            let open = cracks(spot);
            matter.part = matter.part * (1.0 - 0.7 * heat);
            matter.glow = (ember * 0.12 + ember.towards(vec3(1.0, 0.55, 0.12), 0.6) * open) * (EMBER * heat);
        }
        matter
    }
}

/// Lets all cores work off a list.
fn share<T: Send>(list: impl IntoIterator<Item = T>, work: impl Fn(T) + Sync) {
    let list = Mutex::new(list.into_iter().collect::<Vec<T>>());
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let next = || list.lock().ok().and_then(|mut list| list.pop());
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                while let Some(item) = next() {
                    work(item);
                }
            });
        }
    });
}

/// From where the eye looks at a picture of this shape: all of the land is in it, whatever side it is seen from.
fn camera(overlook: &Overlook, (width, height): (usize, usize)) -> Camera {
    let Eye { turn, lift, away } = &overlook.eye;
    let target = vec3(0.0, 0.3 * HIGH, 0.0);
    let camera = Camera { target, turn: turn.at, lift: lift.at, distance: 0.0, opening: OPENING };
    let camera = camera.framed(vec3(EXTENT.0, HIGH, EXTENT.1), width as f64 / height as f64, ROOM);
    Camera { distance: camera.distance * away.at, ..camera }
}

/// Takes a picture with one ray for every square of `coarse` pixels, and with four more where that shows an edge.
pub(super) fn expose(
    (width, height): (usize, usize),
    coarse: usize,
    seen: impl Fn(f64, f64) -> Light + Sync,
) -> Picture {
    let mut first = Picture::dark(width, height);
    share(first.pixels.chunks_mut(width * coarse).enumerate(), |(y, rows)| {
        let (row, rest) = rows.split_at_mut(width);
        let middle = |at: usize| (at as f64 + 0.5) * coarse as f64;
        for (x, pixels) in row.chunks_mut(coarse).enumerate() {
            pixels.fill(seen(middle(x), middle(y)));
        }
        rest.chunks_mut(width).for_each(|below| below.copy_from_slice(row));
    });
    if coarse > 1 {
        return first;
    }
    let mut picture = first.clone();
    share(picture.pixels.chunks_mut(width).enumerate(), |(y, row)| {
        for (x, pixel) in row.iter_mut().enumerate() {
            let around = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
            let mut others = around.into_iter().filter(|(x, y)| *x < width && *y < height);
            if others.any(|(x, y)| (first.pixels[y * width + x] - *pixel).length() > EDGE) {
                let corners = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
                let light = corners.map(|(right, down)| seen(x as f64 + right, y as f64 + down));
                *pixel = light.into_iter().fold(Light::ZERO, |sum, light| sum + light) / 4.0;
            }
        }
    });
    picture
}

/// Draws the land with ink alone, as in an engraving: a line for every few folds, hidden where nearer land stands before
/// it, and one around the whole.
fn engrave(picture: &mut Picture, folds: usize, seen: impl Fn(usize, usize) -> Option<(usize, usize)> + Sync) {
    let (width, height) = (picture.width, picture.pixels.len() / picture.width);
    let together = (folds * LINE).div_ceil(height).max(1);
    // The last fold is the edge of the land, so the lines are counted from there.
    let band = |x, y| Some((folds - 1 - seen(x, y)?.0) / together);
    let mut bands = vec![None; width * height];
    share(bands.chunks_mut(width).enumerate(), |(y, row)| {
        row.iter_mut().enumerate().for_each(|(x, at)| *at = band(x, y));
    });
    let at = |x: usize, y: usize| if x < width { bands.get(y * width + x).copied().flatten() } else { None };
    for (i, pixel) in picture.pixels.iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        let above = if y == 0 { None } else { at(x, y - 1) };
        let around = [at(x.wrapping_sub(1), y), at(x + 1, y), at(x, y + 1)];
        // On a steep slope a line has the land behind it at its side, not above.
        let beside = around[..2].iter().any(|other| *other > bands[i]);
        if bands[i].is_some() && (above != bands[i] || beside || around.contains(&None)) {
            *pixel = vec3(1.0, 1.0, 1.0);
        }
    }
}

/// Finds the characters that come closest to a picture, and writes them. What was there `before` stays where it is as good.
pub(super) fn paint(
    buf: &mut Buffer,
    area: Rect,
    picture: &Picture,
    family: Family,
    depth: ColorDepth,
    before: Option<&Cells>,
) -> Cells {
    let palette = match depth {
        ColorDepth::TrueColor => Palette::full(),
        ColorDepth::Ansi256 => Palette::xterm().calm(CALM.0, CALM.1),
        ColorDepth::Monochrome => Palette::plain([255; 3], [0; 3]),
    };
    let before = before.filter(|cells| cells.cells.len() == usize::from(area.width) * usize::from(area.height));
    let mut rows = vec![Vec::new(); usize::from(area.height)];
    share(rows.iter_mut().enumerate(), |(y, row)| *row = fit_row(picture, y, family, &palette, before));
    let cells = Cells { width: usize::from(area.width), cells: rows.concat() };
    let colour = |c: Option<[u8; 3]>| c.map_or(Color::Reset, |[r, g, b]| Color::Rgb(r, g, b));
    for (i, cell) in cells.cells.iter().enumerate() {
        let (x, y) = ((i % cells.width) as u16, (i / cells.width) as u16);
        buf[(area.x + x, area.y + y)].set_char(cell.glyph).set_fg(colour(cell.front)).set_bg(colour(cell.back));
    }
    cells
}

/// Draws the land over the whole of `area`.
pub(super) fn draw_overlook(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    overlook: &Overlook,
    theme: &Theme,
    depth: ColorDepth,
    (family, easel): (Family, &mut Easel),
) {
    let Some(fold) = overlook.field() else {
        let text = format!("the land rises with sample {FIRST} · {} so far", model.history.len());
        let x = area.x + area.width.saturating_sub(text.chars().count() as u16) / 2;
        put(buf, x, area.y + area.height / 2, &text, area.width, style(theme.text_dim));
        return;
    };
    easel.prepare(fold, theme);
    let Easel { air: Some((_, sky)), ground: Some((_, _, ground)), .. } = &*easel else { return };
    let grid = family.grid();
    let (width, height) = (usize::from(area.width) * grid.0, usize::from(area.height) * grid.1);
    // Cells are not square, and neither are their parts: the picture is taken with as many rays as there are, but in the
    // shape that it will have.
    let shape = (width, (f64::from(area.height) * 2.0 * grid.0 as f64) as usize);
    let sea = overlook.sea.at.max(0.0) * HIGH;
    let view = camera(overlook, shape).view(ground.field(), sea, 1.0, [width, shape.1]);
    let glow = |colour: Rgb| from_srgb([colour.0, colour.1, colour.2]) * 3.0;
    let embers = embers(fold, &model.broken());
    let mut scene = Scene {
        field: ground.field(),
        sky,
        skylight: ground.skylight(),
        view,
        width,
        scale: AIR,
        material: matter(fold, &embers, theme),
        sea,
        marker: None,
        // The higher the sun, the wider its path, or it would be a hole in the picture.
        ripple: if hour(theme).sun.0 > 0.0 { RIPPLE + 0.015 * hour(theme).sun.0 } else { 0.0 },
    };
    let shown = model.shown_seq().map(|seq| seq + model.ahead() as u64);
    let seen = shown.and_then(|seq| sight(&scene, fold, &model.history, seq)).or_else(|| {
        // The present is a whole row, and named where that is seen closest to its end.
        let last = fold.newest();
        let end = (model.cursor.is_none() && model.ahead() == 0).then(|| fold.nearest(u64::MAX))??.1 as usize;
        (0..=end).rev().map(|column| (last, column)).find(|(row, column)| scene.place(*row, *column).is_some())
    });
    let (mark, wide) = match seen.filter(|_| model.cursor.is_some() || model.ahead() > 0) {
        Some((row, column)) => (Mark::Point([column as f64, row as f64]), 1.2),
        None => (Mark::Row(fold.newest() as f64), 0.3),
    };
    scene.marker = Some(Marker { mark, light: glow(theme.warn), width: wide });
    let hour = hour(theme);
    let lift = if depth == ColorDepth::Ansi256 { hour.lift } else { 1.0 };
    let exposure = ground.skylight().exposure * hour.bright * lift;
    let squeeze = shape.1 as f64 / height as f64;
    // On a machine that cannot keep up, a picture that moves gets one ray for every four pixels.
    let coarse = if overlook.moves() && easel.slow { 2 } else { 1 };
    let ahead = |(row, column): (usize, usize)| fold.sureness(row, column).is_some();
    let began = Instant::now();
    let picture = if depth == ColorDepth::Monochrome && family == Family::Letters {
        // Letters are too coarse for lines, but they have shades: the land alone, as it is lit.
        let mut shades = expose((width, height), coarse, |x, y| {
            let land = scene.pick_dry(x, y * squeeze).map(|_| tone(scene.seen(x, y * squeeze) * exposure));
            land.map_or(Light::ZERO, |light| vec3(light::oklab(light).x, 1.0, 0.0))
        });
        ink(&mut shades, theme.is_light());
        // What is only expected is a pattern, and no shade.
        for (i, pixel) in shades.pixels.iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            if pixel.length() > 0.0 && scene.pick_dry(x as f64 + 0.5, (y as f64 + 0.5) * squeeze).is_some_and(ahead) {
                let line = (x / grid.0 + y / grid.1 * 2) % 4 == 0 && y % grid.1 == grid.1 / 2;
                *pixel = vec3(1.0, 1.0, 1.0) * if line { 1.0 } else { 0.0 };
            }
        }
        shades
    } else if depth == ColorDepth::Monochrome {
        let mut picture = Picture::dark(width, height);
        let seen = |x: usize, y: usize| scene.pick_dry(x as f64 + 0.5, (y as f64 + 0.5) * squeeze);
        engrave(&mut picture, fold.size.1, seen);
        // What is only expected is drawn in dots.
        let solid = |i: usize| (i % width + i / width) % 3 == 0 || !seen(i % width, i / width).is_some_and(ahead);
        picture.pixels.iter_mut().enumerate().filter(|(i, _)| !solid(*i)).for_each(|(_, p)| *p = Light::ZERO);
        picture
    } else {
        let vivid = if depth == ColorDepth::Ansi256 { hour.vivid } else { 0.0 };
        expose((width, height), coarse, |x, y| {
            let light = tone(scene.seen(x, y * squeeze) * exposure);
            if vivid > 0.0 { light::vivid(light, vivid) } else { light }
        })
    };
    // Once it is slow it stays so until the eye rests, or fine and coarse pictures would take turns.
    let slow = began.elapsed() > SLOW || (coarse > 1 && overlook.moves());
    let cells = paint(buf, area, &picture, family, depth, easel.cells.as_ref());
    let scale = (grid.0 as f64, grid.1 as f64 * squeeze);
    let labels = Labels { buf, area, theme, scale };
    if let (ColorDepth::Monochrome, Some(Marker { mark: Mark::Point(_), .. })) = (depth, scene.marker) {
        // Light is no mark where there is none.
        if let Some((x, y)) = seen.and_then(|(row, column)| scene.place(row, column)).map(|at| labels.cell(at)) {
            put(labels.buf, x, y, "◆", 1, style(theme.text));
        }
    }
    labels.write(&scene, fold, model, overlook, seen);
    easel.view = Some((area, view, scale, sea));
    easel.cells = Some(cells);
    easel.slow = slow;
}

/// The writing on the picture.
struct Labels<'a> {
    buf: &'a mut Buffer,
    area: Rect,
    theme: &'a Theme,
    /// Pixels to a cell.
    scale: (f64, f64),
}

impl Labels<'_> {
    /// Darkens or lightens the picture behind a text, all of it alike, until the text can be read.
    fn ground(&mut self, x: u16, y: u16, width: u16) {
        let paper = self.theme.bg;
        let bright = |Rgb(r, g, b): Rgb| from_srgb([r, g, b]).dot(vec3(0.2126, 0.7152, 0.0722)) + 0.05;
        let text = bright(self.theme.text_dim);
        let columns = x..(x + width).min(self.area.right());
        let shades = columns.clone().filter_map(|x| match (self.buf[(x, y)].fg, self.buf[(x, y)].bg) {
            (_, Color::Rgb(r, g, b)) => Some(Rgb(r, g, b)),
            _ => None,
        });
        // The mean of all, and with it their shared hue.
        let behind = shades.zip(1u32..).reduce(|(mean, _), (shade, n)| (mean.mix(shade, 1.0 / f64::from(n)), n));
        let legible = |colour: &Rgb| {
            let other = bright(*colour);
            text.max(other) / text.min(other) >= 4.5
        };
        let back = behind.map(|(behind, _)| {
            [0.45, 0.6, 0.75, 0.9].map(|part| behind.mix(paper, part)).into_iter().find(legible).unwrap_or(paper)
        });
        for x in columns {
            let back = back.map_or(Color::Reset, Rgb::color);
            self.buf[(x, y)].set_char(' ').set_fg(self.theme.text.color()).set_bg(back);
        }
    }

    /// Writes a text of several styles at a place of the screen, as far as there is room, and says where it ends.
    fn say(&mut self, x: u16, y: u16, parts: &[(&str, Style)]) -> u16 {
        let wide: usize = parts.iter().map(|(text, _)| ratatui::text::Span::raw(*text).width()).sum();
        self.ground(x.saturating_sub(1).max(self.area.x), y, wide as u16 + 2);
        parts.iter().fold(x, |x, (text, style)| put(self.buf, x, y, text, self.area.right().saturating_sub(x), *style))
    }

    /// The cell in which a point of the picture lies.
    fn cell(&self, (x, y): (f64, f64)) -> (u16, u16) {
        (self.area.x + (x / self.scale.0) as u16, self.area.y + (y / self.scale.1) as u16)
    }

    fn write<M: Fn(&Spot) -> Matter>(
        mut self,
        scene: &Scene<'_, M>,
        fold: &Fold,
        model: &Model,
        overlook: &Overlook,
        seen: Option<(usize, usize)>,
    ) {
        let (theme, area) = (self.theme, self.area);
        let (loud, plain, dim) =
            (style(theme.accent).add_modifier(Modifier::BOLD), style(theme.text), style(theme.text_dim));
        // By the clock of the samples themselves: the interval may have changed.
        let latest = model.history.latest_seq().unwrap_or(0);
        let pace = model.history.pace_ms().unwrap_or(1_000);
        let lasted = |samples: usize| {
            let now = model.history.elapsed_ms(latest).unwrap_or(0);
            let before = latest.checked_sub(samples as u64).and_then(|from| model.history.elapsed_ms(from));
            // Before the first sample there was an interval as well.
            Uptime((before.map_or(now + pace, |before| now - before) + 500) / 1_000)
        };
        let row = format!("each row {}", lasted(fold.fold));
        let kind = match fold.turns {
            0 => String::new(),
            1 => ", its own rhythm".to_owned(),
            turns => format!(", {turns} × its rhythm"),
        };
        self.say(area.x + 2, area.y, &[(overlook.reading.name(), loud), (" · ", dim), (&row, plain), (&kind, dim)]);
        if area.height > 20 {
            let past = fold.newest() + 1;
            let shown = (fold.fold * past).min(latest as usize + 1);
            let alike = fold.likeness().map_or(String::new(), |l| format!(" · neighbours {:.0} % alike", l * 100.0));
            let rows = format!("{past} rows, {}", lasted(shown));
            // What there is no room for is left out, and not cut off.
            let mut text = rows;
            let last = if fold.size.1 > past { "expected" } else { "newest" };
            let last = format!(" · {last} {}", lies(overlook.eye.turn.at));
            for more in [alike.as_str(), &last] {
                if text.chars().count() + more.chars().count() + 4 <= usize::from(area.width) {
                    text += more;
                }
            }
            self.say(area.x + 2, area.y + 1, &[(&text, dim)]);
        }
        let mut taken: Vec<Rect> = vec![Rect::new(area.x, area.y, area.width, 2)];
        self.tide(fold, model, overlook, &mut taken);
        self.moment(scene, fold.size.0, model, overlook.reading, seen, &mut taken);
        let named = taken.len() + NAMED;
        // What is only expected has no summits yet.
        let past = (fold.size.0, fold.newest() + 1);
        for (row, column) in summits(&fold.heights[..past.0 * past.1], past) {
            let Some(seq) = fold.seq(row, column).filter(|_| taken.len() < named) else { continue };
            // The highest of the samples that are one height here. Of long ago only one in a few is kept whole, and then
            // the name is of that one, and stands where it lies.
            let shots = (seq..seq + fold.step as u64).filter_map(|seq| Some((seq, model.history.snapshot(seq)?)));
            let highest = shots.max_by(|a, b| overlook.reading.of(a.1).total_cmp(&overlook.reading.of(b.1)));
            let kept = || {
                let seq = model.history.clamp_seq(seq)?;
                let (row, along) = fold.nearest(seq)?;
                Some((model.history.snapshot(seq)?, row, (along + 0.5) as usize))
            };
            let Some((shot, row, column)) = highest.map(|(_, shot)| (shot, row, column)).or_else(kept) else {
                continue;
            };
            let Some((x, y)) = scene.place(row, column.min(fold.size.0 - 1)).map(|at| self.cell(at)) else { continue };
            // Whoever did the most of what is high there. Nobody knows that of the network.
            let programs = match overlook.reading {
                Reading::Cpu => busiest(shot, |p| f64::from(p.cpu)),
                Reading::Memory => busiest(shot, |p| p.memory as f64),
                Reading::Network => Vec::new(),
            };
            let name = programs.first().map_or(String::new(), |(name, _)| ends(name, 16).into_owned() + " ");
            let time = Clock(shot.timestamp_ms / 1_000).to_string();
            let wide = (ratatui::text::Span::raw(&name).width() + time.len()) as u16;
            let Some(y) = y.checked_sub(2).filter(|y| *y > area.y) else { continue };
            let x = x.saturating_sub(wide / 2).max(area.x + 1);
            let place = Rect::new(x.saturating_sub(2), y.saturating_sub(1), wide + 4, 3);
            if x + wide + 1 >= area.right() || taken.iter().any(|other| other.intersects(place)) {
                continue;
            }
            self.say(x, y, &[(&name, plain), (&time, dim)]);
            taken.push(place);
        }
    }

    /// Says why the water stands as high as it does, how often that law was broken, and what rises out of the water.
    fn tide(&mut self, fold: &Fold, model: &Model, overlook: &Overlook, taken: &mut Vec<Rect>) {
        let Some(tide) = &overlook.tide else { return };
        let (loud, plain) = (style(self.theme.accent), style(self.theme.text));
        let law = model.laws.list().iter().find(|law| Some(law.number()) == tide.law);
        let written = if let Mode::Law(prompt) = &model.mode { prompt.since } else { None };
        let since = law.map_or(written.unwrap_or(0), Watched::since);
        let latest = model.history.latest_seq().unwrap_or(0);
        // A law that came later has said nothing about what was before.
        let last = (since > 0).then(|| {
            let time = |seq| model.history.elapsed_ms(seq).unwrap_or(0);
            format!("the last {}", Uptime((time(latest).saturating_sub(time(since - 1)) + 500) / 1_000))
        });
        let within = last.as_ref().map_or(String::new(), |last| format!(" in {last}"));
        let (whose, score, short) = match law {
            None => {
                let tried = last.map_or(String::new(), |last| format!(", over {last}"));
                (" · the law you write".to_owned(), tried.clone(), tried)
            }
            Some(law) => {
                let ((tested, broken), times) = (law.score(), law.times_broken());
                // Of all samples, and not of those it was tested at: `a -> b` says nothing while a is not so.
                let part = 100.0 * broken as f64 / (latest + 1 - since) as f64;
                let of = last.as_deref().unwrap_or("the time");
                let (score, short) = match (tested, broken) {
                    (0, _) => (format!(", never tested{within}"), format!(", never tested{within}")),
                    (_, 0) => (format!(", not broken{within}"), format!(", not broken{within}")),
                    _ => {
                        let within = if last.is_some() { &within } else { " in all" };
                        (format!(", broken {times}×, {part:.1} % of {of}"), format!(", broken {times}×{within}"))
                    }
                };
                (format!(" · law {}", law.number()), score, short)
            }
        };
        let islands = match fold.islands(tide.limit / fold.top) {
            0 => " · no island".to_owned(),
            1 => " · one island".to_owned(),
            islands => format!(" · {islands} islands"),
        };
        let level = if tide.limit.abs() < 1e6 {
            // What is added takes the sign from a zero.
            format!("sea at {} %", (tide.limit * 100.0).round() / 100.0 + 0.0)
        } else {
            format!("sea at {:.1e} %", tide.limit)
        };
        // What there is no room for is said in fewer words or left out, and not cut off. No number goes without the
        // time that it is about.
        let ways = [[&*score, &*islands], [&*short, &*islands], [&*short, ""], ["", ""]];
        let wide =
            |way: &[&str; 2]| [&level, &whose, way[0], way[1]].iter().map(|text| text.chars().count()).sum::<usize>();
        let way = ways.iter().find(|way| wide(way) + 4 <= usize::from(self.area.width)).unwrap_or(&ways[3]);
        let (x, y) = (self.area.x + 2, self.area.bottom() - 1);
        let end = self.say(x, y, &[(&level, loud), (&whose, plain), (way[0], plain), (way[1], plain)]);
        taken.push(Rect::new(x, y, end - x, 1));
    }

    /// Says what is marked: the present, or the moment that was gone back to.
    fn moment<M: Fn(&Spot) -> Matter>(
        &mut self,
        scene: &Scene<'_, M>,
        across: usize,
        model: &Model,
        reading: Reading,
        seen: Option<(usize, usize)>,
        taken: &mut Vec<Rect>,
    ) {
        let Some(shot) = model.shown() else { return };
        let ahead = model.ahead();
        let band = model.foretold(reading, ahead);
        let percent = |hundredths: u16| f64::from(hundredths) / 100.0;
        let value = match reading {
            _ if ahead > 0 => band.map_or("nobody knows".to_owned(), |band| {
                let (low, high) = band.outer;
                format!("{:.0} % expected, {:.0} to {:.0}", percent(band.median), percent(low), percent(high))
            }),
            Reading::Cpu => format!("{:.0} %", shot.cpu.total),
            Reading::Memory => format!("{:.0} %", shot.memory.used_pct()),
            Reading::Network => format!("{}/s", Bytes(shot.network.rx_rate + shot.network.tx_rate)),
        };
        let pace = model.history.pace_ms().unwrap_or(1_000);
        let when = if ahead > 0 {
            format!("in {}", Uptime((ahead as u64 * pace + 500) / 1_000))
        } else if model.paused() {
            Clock(shot.timestamp_ms / 1_000).to_string()
        } else {
            "now".to_owned()
        };
        let bold = style(self.theme.text).add_modifier(Modifier::BOLD);
        let parts = [(when.as_str(), bold), (" ", bold), (value.as_str(), style(self.theme.text))];
        let wide = (when.len() + value.len() + 1) as u16;
        let at = seen.and_then(|(row, column)| Some((row, self.cell(scene.place(row, column)?))));
        // It may lie behind a hill, or outside.
        let Some((row, (x, y))) = at else {
            let unseen = (" out of sight", style(self.theme.text_dim));
            let x = self.area.right().saturating_sub(wide + 15);
            // The lowest line may be taken.
            let line = Rect::new(x, self.area.bottom() - 1, wide + 15, 1);
            let y = line.y - u16::from(taken.iter().any(|other| other.intersects(line)));
            self.say(x, y, &[parts[0], parts[1], parts[2], unseen]);
            return;
        };
        let x = (x + 2).min(self.area.right().saturating_sub(wide + 1));
        // Next to it, but not on the bright line that the present is.
        let line = if model.paused() || ahead > 0 { 0..0 } else { 0..across };
        let line: Vec<_> = line.filter_map(|column| scene.place(row, column)).map(|at| self.cell(at)).collect();
        let free = |y: u16| !line.iter().any(|at| at.1 == y && (x.saturating_sub(1)..=x + wide).contains(&at.0));
        let (top, bottom) = (self.area.y + 2, self.area.bottom() - 1);
        let beside = [y.saturating_sub(1), y + 1, y.saturating_sub(2), y + 2, y.saturating_sub(3), y + 3];
        let y = beside.into_iter().find(|y| (top..=bottom).contains(y) && free(*y)).unwrap_or(y).clamp(top, bottom);
        self.say(x, y, &parts);
        taken.push(Rect::new(x.saturating_sub(2), y.saturating_sub(1), wide + 4, 3));
    }
}

/// Turns how light the land is (first number; the second is one where there is land) into ink. Every shade gets as much
/// of the land as every other one: letters tell few shades apart, and all of them are needed. On a light ground ink
/// stands for the dark.
fn ink(picture: &mut Picture, dark: bool) {
    const SHADES: usize = 256;
    let shade = |p: &Light| ((p.x / p.y.max(1e-9)).clamp(0.0, 1.0) * (SHADES - 1) as f64) as usize;
    let mut below = [0_u32; SHADES + 1];
    picture.pixels.iter().filter(|p| p.y > 0.5).for_each(|p| below[shade(p) + 1] += 1);
    for i in 0..SHADES {
        below[i + 1] += below[i];
    }
    let all = f64::from(below[SHADES].max(1));
    for p in &mut picture.pixels {
        let i = shade(p);
        let light = f64::from(below[i] + below[i + 1]) / (2.0 * all);
        let much = if dark { 1.0 - light } else { light };
        *p = vec3(1.0, 1.0, 1.0) * (INK * p.y * (0.04 + 0.96 * much));
    }
}

/// The row and column at which a moment is seen: its own place; if that is just behind an edge, one beside it; and of
/// long ago, where one moment stands for a stretch of time, the nearest place of that stretch.
fn sight<M: Fn(&Spot) -> Matter>(
    scene: &Scene<'_, M>,
    fold: &Fold,
    history: &History,
    seq: u64,
) -> Option<(usize, usize)> {
    let within = |(row, along): (usize, f64)| (row, ((along + 0.5) as usize).min(fold.size.0 - 1));
    let own = within(fold.nearest(seq)?);
    let mut others: Vec<u64> = history.stretch(seq).into_iter().flatten().collect();
    others.sort_by_key(|other| other.abs_diff(seq));
    let others = others.into_iter().filter_map(|other| fold.place(other)).map(within);
    // The middle of the nine first.
    let around = |(row, column): (usize, usize)| {
        let beside = (0..9).map(|i| (i + 4) % 9);
        beside.filter_map(move |i| Some(((row + i / 3).checked_sub(1)?, (column + i % 3).checked_sub(1)?)))
    };
    let places = std::iter::once(own).chain(others).flat_map(around);
    let mut places = places.filter(|(row, column)| *row < fold.size.1 && *column < fold.size.0);
    places.find(|(row, column)| scene.place(*row, *column).is_some())
}

/// Where the last row lies when the eye has turned by an angle.
fn lies(turn: f64) -> &'static str {
    match (turn.cos(), turn.sin()) {
        (ahead, _) if ahead > 0.5 => "in front",
        (ahead, _) if ahead < -0.5 => "at the back",
        (_, aside) if aside > 0.0 => "at the left",
        _ => "at the right",
    }
}

/// The places higher than all around them, the highest first.
fn summits(heights: &[f64], (wide, deep): (usize, usize)) -> Vec<(usize, usize)> {
    let reach = (deep / 8 + 1, wide / 12 + 1);
    // Of equals the last one counts, which is the nearest to now.
    let below = |other: usize, i: usize| {
        heights[other].partial_cmp(&heights[i]).is_none_or(|o| o.is_lt() || (o.is_eq() && other <= i))
    };
    let highest = |i: usize| {
        let (row, column) = (i / wide, i % wide);
        let rows = row.saturating_sub(reach.0)..=(row + reach.0).min(deep - 1);
        let columns = column.saturating_sub(reach.1)..=(column + reach.1).min(wide - 1);
        // The end of a row and the beginning of the next are far apart on the land, but not in time.
        let mut then = i.saturating_sub(reach.1)..=(i + reach.1).min(heights.len() - 1);
        then.all(|other| below(other, i))
            && rows.flat_map(|r| columns.clone().map(move |c| r * wide + c)).all(|o| below(o, i))
    };
    let mut found: Vec<usize> = (0..heights.len()).filter(|&i| heights[i] > 0.25 && highest(i)).collect();
    found.sort_by(|a, b| heights[*b].total_cmp(&heights[*a]));
    found.into_iter().map(|i| (i / wide, i % wide)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows of an engraving of three folds, the last of them in front. Digits are folds, dots are no land.
    fn engraving(land: [&str; 6], scale: usize) -> Vec<String> {
        let mut picture = Picture::dark(10, 6 * scale);
        engrave(&mut picture, 3, |x, y| Some((land[y / scale].as_bytes()[x].checked_sub(b'0')?.into(), 0)));
        let row = |row: &[Light]| row.iter().map(|p| if p.x > 0.5 { '#' } else { '.' }).collect();
        picture.pixels.chunks(10).map(row).collect()
    }

    #[test]
    fn an_engraving_has_a_line_where_a_fold_begins_and_one_around_the_land() {
        let land = ["..........", "..00110000", "..01111000", "..11111122", "..22222222", ".........."];
        let drawn = engraving(land, 10);
        let rows = [5, 10, 15, 20, 25, 30, 35, 40, 45, 49, 50].map(|y| drawn[y].as_str());
        assert_eq!(
            rows,
            [
                "..........", // the sky
                "..########", // the far edge
                "..#.##...#", // a peak in the middle fold, steep on both sides
                "..##..#..#",
                "..##..#..#",
                "..#....###", // the fold in front begins at the right…
                "..#.....##",
                "..######.#", // …and further down at the left
                "..#......#",
                "..########", // the near edge
                "..........", // the water
            ]
        );
        // Without room for three lines the outline is left.
        assert_eq!(engraving(land, 1)[1..5], ["..########", "..#......#", "..#......#", "..########"]);
    }

    #[test]
    fn of_a_plateau_the_moment_nearest_to_now_is_the_summit() {
        let mut heights = vec![0.1; 40 * 16];
        (4..12).flat_map(|row| (10..20).map(move |column| row * 40 + column)).for_each(|i| heights[i] = 0.9);
        heights[2 * 40 + 35] = 0.6;
        heights[14 * 40 + 35] = 0.2; // too low to be one
        heights[14 * 40 + 5] = f64::NAN;
        assert_eq!(summits(&heights, (40, 16)), [(11, 19), (2, 35)]);
    }
}
