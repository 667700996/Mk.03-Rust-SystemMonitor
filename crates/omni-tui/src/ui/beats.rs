//! The hidden clocks of the machine, as a small solar system: every clock is a planet that goes round once from beat to
//! beat, and is in front when it is due.
//!
//! The rings are in the order of the periods, the quickest inside, and evenly apart: so every name has its place. A
//! bright arc in front is the time within which a beat is expected, and as long as that; what strikes together with a
//! clock goes round it as a moon. The sun is as bright as the machine is busy. Beside it stands the same in words, and
//! for the clock that is asked about how far every beat was from when it was expected.

use super::overlay::wrapped;
use super::overlook::{expose, paint};
use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{ends, put, put_bold, put_right};
use super::{HitMap, ViewState, panel, style, title};
use crate::app::Model;
use crate::app::beats::{Beats, Clock, Clockwork, Sign};
use crate::headless::one_line;
use omni_core::fmt::{Clock as Hour, Uptime};
use omni_lumen::land::camera::{Camera, View};
use omni_lumen::light::{Light, from_srgb, sober, tone, vivid};
use omni_lumen::orrery::{Arc, Ball, Orrery, Ring, on_ring};
use omni_maths::real::asin;
use omni_maths::space::{Vec3, vec3};
use omni_oracle::pulse::Kind;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;
use std::f64::consts::TAU;
use std::fmt::Write as _;

/// So many clocks have a ring; there is no room for the names of more.
const RINGS: usize = 9;
/// Where the first ring is, if the last one is at 1.
const FIRST: f64 = 0.27;
/// The part of the picture that the rings may fill, across and upwards.
const ROOM: [f64; 2] = [0.94, 0.86];
const OPENING: f64 = 0.5;
/// A clock that failed to strike so often is not waited for any more.
pub(super) const GONE: u32 = 3;
/// What is less likely than this is not said of a clock.
const TOLD: f64 = 0.5;
/// So likely a kind has to be for a sentence to rest on it, and so likely for one that says only that it is likely.
const SURE: f64 = 0.9;
const FAIRLY: f64 = 0.7;
/// Rows under the list for one clock in full, and for what is said about it alone.
const FULL: u16 = 9;
const SAID: u16 = 5;
/// How far a name has to be apart from what is behind it.
const LEGIBLE: f64 = 4.5;
/// From this part of the way on a planet grows brighter, for soon it is due, and so bright it is when it is there.
const NEAR: f64 = 0.8;
const DUE: f64 = 0.55;
/// Where a palette has greys only: below the first lightness there is no colour, from the second one on there is all.
const SOBER: [f64; 2] = [0.34, 0.56];
/// So many beats to come are drawn.
const TO_COME: usize = 6;

fn light(colour: Rgb) -> Light {
    from_srgb([colour.0, colour.1, colour.2])
}

/// The model of the clocks at the moment on display, for a picture that is so many pixels wide.
fn orrery(works: &Clockwork, theme: &Theme, depth: ColorDepth, load: f64, pixels: f64) -> Orrery {
    let (beats, now, paper) = (&works.beats, works.drawn(), theme.is_light());
    let shown = &beats.clocks[..beats.clocks.len().min(RINGS)];
    let gap = (1.0 - FIRST) / shown.len().saturating_sub(1).max(1) as f64;
    let plain = depth == ColorDepth::Monochrome;
    let (mut balls, mut rings) = (Vec::new(), Vec::new());
    for (i, clock) in shown.iter().enumerate() {
        let radius = if shown.len() == 1 { 0.65 } else { FIRST + gap * i as f64 };
        let (due, gone) = (clock.next(now).0, missed(clock, works) >= GONE);
        let colour = if gone { light(theme.muted) } else { light(theme.hue(i)) };
        let turn = clock.turn(now);
        let angle = turn * TAU;
        let asked = i == works.picked;
        // What it costs, on a scale on which ten times as much looks one step larger.
        let size = (0.040 + 0.017 * f64::log10(1.0 + 20.0 * clock.work.max(0.0))).min(0.44 * gap);
        let struck = clock.pulse.beats.last().is_some_and(|beat| (0.0..1.5 * beats.step).contains(&(now - beat.at)));
        // In front one sees the night side of it, and there the next beat is nearest. So it brightens on its way.
        let soon = if gone { 0.0 } else { DUE * ((turn - NEAR) / (1.0 - NEAR)).clamp(0.0, 1.0) };
        let glow = if at_work(clock, works) || struck { 1.6 } else { soon } + if asked { 0.12 } else { 0.0 };
        let at = on_ring(radius, angle);
        balls.push(Ball { at, size, colour, glow });
        let moons = clock.with.len().min(3);
        for moon in 0..moons {
            let around = angle * 5.0 + TAU * moon as f64 / moons as f64;
            balls.push(Ball { at: at + on_ring(size * 2.0, around), size: size * 0.32, colour, glow: 0.1 });
        }
        let mut arcs = Vec::new();
        // The way it has come since it struck, brighter towards it.
        let trail = angle.clamp(0.0, 0.62 * TAU);
        if trail > 0.0 && !gone && !plain {
            arcs.push(Arc { from: angle - trail, long: trail, bright: [0.0, if asked { 2.6 } else { 1.5 }] });
        }
        if let Some(due) = due.filter(|_| !gone) {
            let wide = |secs: f64| (secs / clock.pulse.period * TAU).clamp(0.045, 0.45 * TAU);
            let (before, after) = (wide(due.at - due.low), wide(due.high - due.at));
            let bright = if plain { 1.0 } else { 3.2 };
            arcs.push(Arc { from: TAU - before, long: before + after, bright: [bright; 2] });
        }
        let bright = match (plain, asked) {
            (true, _) | (_, true) => 0.75,
            _ if paper => 0.6,
            _ => 0.34,
        };
        // On a small sheet a thin line of ink would be no more than a shade.
        let least = if paper { 1.0 / pixels } else { 0.0 };
        let width = if plain { 0.004 } else { least.max(0.0045) };
        rings.push(Ring { radius, width, colour, bright: if gone { 0.4 * bright } else { bright }, arcs });
    }
    let sun = light(if paper { Rgb(255, 176, 46) } else { theme.warn.mix(Rgb(255, 214, 150), 0.45) });
    let glow = if paper { 1.0 } else { 1.6 + 5.0 * load };
    let space = if paper { light(theme.bg) } else { light(theme.bg) * 0.55 };
    Orrery {
        sun: Ball { at: Vec3::ZERO, size: 0.115, colour: sun, glow },
        balls,
        rings,
        space,
        dust: if plain { 0.0 } else { 1.0 },
        extent: 1.22,
        // A star is as large as a pixel. Where those are large it has to be faint to be one.
        stars: if plain || paper { 0.0 } else { 0.8 * (pixels / 300.0).min(1.0) },
        paper,
    }
}

/// From where the picture is taken: from so high that the rings are as wide and as high as the picture, and from there
/// higher or lower as somebody wants to have it.
fn camera(works: &Clockwork, (width, height): (usize, usize)) -> Camera {
    let (eye, aspect) = (&works.eye, width as f64 / height as f64);
    let lift = (asin((0.95 / aspect).clamp(0.4, 0.8)) + eye.lift.at - Clockwork::LIFT).clamp(0.08, 1.5);
    let camera = Camera { target: Vec3::ZERO, turn: eye.turn.at, lift, distance: 0.0, opening: OPENING };
    // Rings are as wide from every side, so what a turned square would need besides is not left free.
    let framed = Camera { turn: 0.0, ..camera }.framed(vec3(2.1, 0.16, 2.1), aspect, ROOM);
    Camera { distance: framed.distance * eye.away.at, ..camera }
}

/// Draws the clocks over the whole of `area`.
pub(super) fn draw_beats(
    buf: &mut Buffer,
    area: Rect,
    model: &Model,
    works: &Clockwork,
    (theme, depth): (&Theme, ColorDepth),
    state: &mut ViewState,
) {
    let family = state.family;
    // Where it is wide the words stand beside the picture, elsewhere below it, and on the smallest one beside it again.
    let (picture, words) = if area.width >= 100 {
        let wide = (area.width * 2 / 5).clamp(44, 60);
        (Rect { width: area.width - wide, ..area }, Rect { x: area.right() - wide, width: wide, ..area })
    } else if area.height >= 24 {
        let high = (area.height / 2).clamp(12, 18);
        (Rect { height: area.height - high, ..area }, Rect { y: area.bottom() - high, height: high, ..area })
    } else {
        let wide = (area.width / 2).max(34);
        (Rect { width: area.width - wide, ..area }, Rect { x: area.right() - wide, width: wide, ..area })
    };
    let load = model.shown().map_or(0.0, |shown| f64::from(shown.cpu.total) / 100.0);
    let grid = family.grid();
    let (width, height) = (usize::from(picture.width) * grid.0, usize::from(picture.height) * grid.1);
    let scene = orrery(works, theme, depth, load, width as f64);
    // Cells are twice as high as they are wide, and their parts have another shape again.
    let shape = (width, (f64::from(picture.height) * 2.0 * grid.0 as f64) as usize);
    let view = camera(works, shape).look([shape.0, shape.1]);
    let squeeze = shape.1 as f64 / height as f64;
    let ink = if depth == ColorDepth::Monochrome {
        scene.engraved(&view, [width, height], squeeze, works.picked)
    } else {
        Vec::new()
    };
    let exposed = expose((width, height), 1, |x, y| {
        if let Some(on) = ink.get(y as usize * width + x as usize) {
            return if *on { vec3(1.0, 1.0, 1.0) } else { Light::ZERO };
        }
        let seen = scene.seen(&view, x, y * squeeze);
        match depth {
            _ if scene.paper => seen,
            ColorDepth::Ansi256 => vivid(sober(tone(seen * 1.5), SOBER), 0.05),
            _ => tone(seen),
        }
    });
    state.dial = Some(paint(buf, picture, &exposed, family, depth, state.dial.as_ref()));
    let labels = Labels { area: picture, theme, scale: (grid.0 as f64, grid.1 as f64 * squeeze), taken: Vec::new() };
    let lettered = labels.write(buf, works, &scene, &view, &mut state.hit);
    draw_words(buf, words, works, (theme, lettered), &mut state.hit);
}

/// The names on the picture.
struct Labels<'a> {
    area: Rect,
    theme: &'a Theme,
    /// Pixels in a cell.
    scale: (f64, f64),
    taken: Vec<Rect>,
}

impl Labels<'_> {
    fn cell(&self, view: &View, point: Vec3) -> Option<(u16, u16)> {
        let (x, y) = view.place(point)?;
        let (x, y) = (self.area.x + (x / self.scale.0) as u16, self.area.y + (y / self.scale.1) as u16);
        (x < self.area.right() && y < self.area.bottom()).then_some((x, y))
    }

    /// Writes the name of every planet beside it where nothing else is, the one that is asked about first. Where there is
    /// no room for a name there is for the letter that the clock has in the list; says whether that was so.
    fn write(mut self, buf: &mut Buffer, works: &Clockwork, scene: &Orrery, view: &View, hit: &mut HitMap) -> bool {
        let clocks = &works.beats.clocks[..scene.rings.len()];
        let planets: Vec<&Ball> = {
            // Between the planets are their moons.
            let mut at = 0;
            let mut next = |clock: &Clock| {
                let planet = &scene.balls[at];
                at += 1 + clock.with.len().min(3);
                planet
            };
            clocks.iter().map(&mut next).collect()
        };
        for (i, planet) in planets.iter().chain(&[&scene.sun]).enumerate() {
            let Some((x, y)) = self.cell(view, planet.at) else { continue };
            let wide = (planet.size / ((planet.at - view.eye).length() * view.pixel) / self.scale.0) as u16;
            let high = wide.div_ceil(2);
            self.taken.push(Rect::new(x.saturating_sub(wide), y.saturating_sub(high), 2 * wide + 1, 2 * high + 1));
            if i < clocks.len() {
                hit.clocks.push((*self.taken.last().unwrap_or(&Rect::ZERO), i));
            }
        }
        let mut order: Vec<usize> = (0..clocks.len()).collect();
        order.sort_by_key(|i| *i != works.picked);
        let mut lettered = false;
        for i in order {
            let (clock, ball) = (&clocks[i], planets[i]);
            let Some((x, y)) = self.cell(view, ball.at) else { continue };
            let asked = i == works.picked;
            let half = (ball.size / ((ball.at - view.eye).length() * view.pixel) / self.scale.0) as u16;
            let free = |text: &str| {
                let long = Span::raw(text).width() as u16;
                let places = [
                    (x + half + 2, y),
                    (x.saturating_sub(half + 2 + long), y),
                    (x.saturating_sub(long / 2), y + half / 2 + 1),
                    (x.saturating_sub(long / 2), y.saturating_sub(half / 2 + 1)),
                    (x + half + 1, y + half / 2 + 1),
                    (x.saturating_sub(half + 1 + long), y.saturating_sub(half / 2 + 1)),
                ];
                places.into_iter().map(|(x, y)| Rect::new(x, y, long, 1)).find(|at| {
                    at.x > self.area.x
                        && at.right() < self.area.right()
                        && (self.area.y..self.area.bottom()).contains(&at.y)
                        && !self.taken.iter().any(|other| other.intersects(*at))
                })
            };
            // On a small picture there is room for one name.
            let small = !asked && (self.area.width < 44 || self.area.height < 12);
            let name = ends(called(&clock.who), 22).to_string();
            let named = free(&name).filter(|_| !small).map(|at| (at, name));
            let Some((at, text)) = named.or_else(|| free(&letter(i)).map(|at| (at, letter(i)))) else { continue };
            lettered |= text == letter(i);
            self.taken.push(at);
            hit.clocks.push((at, i));
            self.say(buf, at, &text, asked);
        }
        // Where they are due.
        let front = on_ring(1.13, 0.0);
        if let Some((x, y)) = self.cell(view, front).filter(|_| !clocks.is_empty()) {
            let at = Rect::new(x.saturating_sub(1), y, 3, 1);
            if at.right() <= self.area.right() && !self.taken.iter().any(|other| other.intersects(at)) {
                self.say(buf, at, "due", false);
            }
        }
        lettered
    }

    /// Writes on the picture. What is behind the letters is taken back only as far as it takes to read them.
    fn say(&self, buf: &mut Buffer, at: Rect, text: &str, bold: bool) {
        for x in at.x..at.right() {
            let cell = &mut buf[(x, at.y)];
            if let Color::Rgb(r, g, b) = cell.bg {
                let behind = |part: f64| Rgb(r, g, b).mix(self.theme.bg, part);
                let clear = (0..=10).map(|tenths| behind(f64::from(tenths) / 10.0));
                let clear = clear.into_iter().find(|behind| apart(*behind, self.theme.text) >= LEGIBLE);
                cell.set_bg(clear.unwrap_or(self.theme.bg).color());
            }
        }
        if bold {
            put_bold(buf, at.x, at.y, text, at.width, self.theme.text);
        } else {
            put(buf, at.x, at.y, text, at.width, style(self.theme.text));
        }
    }
}

/// The letter of a clock in the list.
pub(super) fn letter(which: usize) -> String {
    char::from(b'a' + which.min(25) as u8).to_string()
}

/// How far apart two colours are for whoever reads, from 1 to 21 (WCAG 2).
fn apart(a: Rgb, b: Rgb) -> f64 {
    let bright = |colour: Rgb| {
        let Light { x, y, z } = light(colour);
        0.2126 * x + 0.7152 * y + 0.0722 * z + 0.05
    };
    let (a, b) = (bright(a), bright(b));
    a.max(b) / a.min(b)
}

/// A length of time as exactly as it is known.
pub(crate) fn exactly(secs: f64) -> String {
    let tenths = (secs * 10.0).round() as u64;
    let (whole, part) = (tenths / 10, tenths % 10);
    match whole {
        0..60 => format!("{whole}.{part}s"),
        60..3_600 => format!("{}m {:02}.{part}s", whole / 60, whole % 60),
        _ => Uptime(whole).to_string(),
    }
}

/// What makes it come back, in a sentence without a beginning.
pub(crate) fn sentence(clock: &Clock) -> String {
    let period = exactly(clock.pulse.period);
    let likely = clock.pulse.likely[clock.pulse.kind as usize];
    match clock.pulse.kind {
        Kind::Clock if likely >= SURE => format!("every {period} by a clock"),
        Kind::Clock if likely >= FAIRLY => format!("every {period}, likely by a clock"),
        Kind::Timer if likely >= SURE => format!("{period} after it last began"),
        Kind::Rest if likely >= SURE => format!("{period} after it is done"),
        Kind::Rest => {
            // If it may as well be a timer, only how far apart its beats are is known.
            format!("every {}", exactly(clock.pace()))
        }
        _ => format!("every {period}"),
    }
}

/// By what it was heard.
pub(crate) fn sign(clock: &Clock) -> String {
    match clock.sign {
        Sign::Works => "begins to work".into(),
        Sign::Starts => "is started".into(),
        Sign::Above(level) if clock.machine && *clock.who != *"cpu" => {
            format!("rises above {}", omni_core::fmt::Rate(level as u64))
        }
        Sign::Above(level) => format!("rises above {level:.0} %"),
    }
}

/// How unlikely it is that there is nothing behind it: at most one in so many.
pub(crate) fn odds(evidence: f64) -> String {
    let tens = (evidence / std::f64::consts::LN_10).floor();
    if tens < 6.0 { format!("1 in {}", 10_u64.pow(tens.max(0.0) as u32)) } else { format!("1 in 10^{tens:.0}") }
}

/// How likely each kind is, in whole percent that make up a hundred: what rounding leaves over goes to those that lost the
/// most by it.
fn percent(likely: [f64; 3]) -> [u32; 3] {
    let mut whole = likely.map(|part| (100.0 * part) as u32);
    let lost = |i: &usize| likely[*i] * 100.0 - (likely[*i] * 100.0).floor();
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| lost(b).total_cmp(&lost(a)));
    for i in order.into_iter().take(100_u32.saturating_sub(whole.iter().sum()) as usize) {
        whole[i] += 1;
    }
    whole
}

/// Whether a rest should have ended by now and nothing has begun.
fn overdue(clock: &Clock, now: f64) -> bool {
    clock.pulse.kind == Kind::Rest && clock.next(now).0.is_some_and(|due| due.high < now)
}

/// The names of those that belong to it, as many as there is room for, and how many more there are.
fn kin(clock: &Clock, room: usize) -> String {
    let by = clock.by.as_ref().map(|by| format!("started by {}", ends(called(by), 20)));
    let say = |named: usize| {
        let names: Vec<_> = clock.with.iter().take(named).map(|who| ends(called(who), 20)).collect();
        let more = clock.with.len() - named;
        let with = match (named, more) {
            (0, 0) => None,
            (0, more) => Some(format!("with {more} more")),
            (_, 0) => Some(format!("with {}", names.join(", "))),
            (_, more) => Some(format!("with {} and {more} more", names.join(", "))),
        };
        by.iter().cloned().chain(with).collect::<Vec<_>>().join(" · ")
    };
    let fits = |text: &String| Span::raw(text).width() <= room;
    (0..=clock.with.len()).rev().map(say).find(fits).unwrap_or_else(|| ends(&say(0), room).into_owned())
}

/// How many beats have failed to come. What is only expected cannot be missed yet.
fn missed(clock: &Clock, works: &Clockwork) -> u32 {
    clock.next(works.beats.now).1
}

/// Whether it is at work at the moment on display. Of what is still to come nobody knows.
fn at_work(clock: &Clock, works: &Clockwork) -> bool {
    clock.works && works.ahead <= 0.0
}

/// A name, for a program may have none.
fn called(who: &str) -> &str {
    if who.trim().is_empty() { "(no name)" } else { who }
}

/// When it strikes next, seen from the moment on display.
fn countdown(clock: &Clock, works: &Clockwork) -> String {
    let now = works.now();
    match clock.next(now) {
        _ if missed(clock, works) >= GONE => "silent".into(),
        (None, _) if at_work(clock, works) => "at work".into(),
        (None, _) => "unknown".into(),
        // When a rest is over there is work again, and nobody knows for how long.
        (Some(due), 1..) if works.ahead > 0.0 && clock.pulse.kind == Kind::Rest && due.high < now => "unknown".into(),
        (Some(due), _) if due.low <= now => "any moment".into(),
        (Some(due), _) => format!("in {}", Uptime((due.at - now).ceil() as u64)),
    }
}

/// The clocks as text, for those who would rather read them.
pub(crate) fn report(beats: &Beats) -> String {
    let mut out = String::new();
    let hour = |at: f64| Hour((beats.since as f64 / 1_000.0 + at).round() as u64);
    for clock in &beats.clocks {
        let pulse = &clock.pulse;
        let _ = writeln!(out, "\n  {}  {} {}", one_line(called(&clock.who)), sign(clock), sentence(clock));
        let (kept, told) = pulse.kept();
        let left_out: u32 = pulse.beats.iter().map(|beat| beat.left_out).sum();
        let _ = write!(out, "    {} beats, {kept} of {told} as foretold", pulse.beats.len());
        for (count, what) in [(left_out, "left out"), (pulse.strays, "in between that are none")] {
            if count > 0 {
                let _ = write!(out, ", {count} {what}");
            }
        }
        let _ = writeln!(out, "; by chance less than {}", odds(pulse.evidence));
        let [first, second, third] = percent(pulse.likely);
        let _ = writeln!(out, "    a clock {first} %, a timer {second} %, a rest {third} %");
        let _ = match clock.next(beats.now) {
            (_, missed @ GONE..) => {
                let last = pulse.beats.last().map_or(0.0, |beat| beat.at);
                writeln!(out, "    silent since {}: {missed} missed", hour(last))
            }
            (None, _) => writeln!(out, "    at work when the recording ends"),
            (Some(due), _) if overdue(clock, beats.now) => {
                writeln!(out, "    was due {}, and has not come", hour(due.at))
            }
            (Some(due), _) => {
                let give = exactly((due.high - due.low) / 2.0);
                writeln!(out, "    next {}, give or take {give}", hour(due.at))
            }
        };
        let by = clock.by.as_ref().map(|by| format!("started by {}", one_line(called(by))));
        let with = clock.with.iter().map(|who| one_line(called(who))).collect::<Vec<_>>().join(", ");
        let with = (!with.is_empty()).then(|| format!("with {with}"));
        let kin: Vec<String> = by.into_iter().chain(with).collect();
        if !kin.is_empty() {
            let _ = writeln!(out, "    {}", kin.join("; "));
        }
    }
    out
}

/// All clocks as a list, and what is known of the one that is asked about.
fn draw_words(buf: &mut Buffer, area: Rect, works: &Clockwork, (theme, lettered): (&Theme, bool), hit: &mut HitMap) {
    let Beats { clocks, heard, .. } = &works.beats;
    let signs = if *heard == 1 { "sign" } else { "signs" };
    let of = format!("{} in {heard} {signs}{}", clocks.len(), if area.width < 44 { "" } else { " of life" });
    let rest = vec![Span::styled(of, style(theme.text_dim))];
    let inner = panel(buf, area, theme, title("HIDDEN CLOCKS", theme.accent, rest), None);
    if clocks.is_empty() {
        let told = "Nothing that comes back at regular times yet. It takes five to ten beats until a clock is told from \
                    chance, so whatever strikes every five minutes is found within the hour.";
        for (line, y) in wrapped(told, usize::from(inner.width.saturating_sub(2))).iter().zip(inner.y..inner.bottom()) {
            put(buf, inner.x + 1, y, line, inner.width.saturating_sub(1), style(theme.text_dim));
        }
        return;
    }
    // Low and wide, the list has all clocks on the left, and one is told of on the right.
    let half = inner.width / 2;
    if area.width >= 64 && area.height < 20 {
        let rows = (inner.height as usize).min(clocks.len());
        draw_list(buf, Rect { width: half - 1, height: rows as u16, ..inner }, works, (theme, lettered), hit);
        let score = clocks.len().min(RINGS) as u16 + 2;
        if inner.height > rows as u16 + score {
            let area = Rect { x: inner.x + 1, y: inner.bottom() - score, width: half - 3, height: score };
            draw_score(buf, area, works, theme, hit);
        }
        (inner.top()..inner.bottom()).for_each(|y| _ = put(buf, inner.x + half - 1, y, "│", 1, style(theme.border)));
        if let Some(clock) = works.asked() {
            draw_one(
                buf,
                Rect { x: inner.x + half + 1, width: inner.width - half - 2, ..inner },
                works,
                clock,
                theme,
                hit,
            );
        }
        return;
    }
    // The list takes what it needs. If that leaves too little to draw the beats of one clock, they have to go, but not what
    // is said about it.
    let all = clocks.len().min(usize::from(u16::MAX)) as u16;
    let full = if all + FULL <= inner.height { FULL } else { SAID };
    let rows = all.min(inner.height.saturating_sub(full)).max(1);
    draw_list(buf, Rect { height: rows, ..inner }, works, (theme, lettered), hit);
    let top = inner.y + rows;
    if let (Some(clock), true) = (works.asked(), top + 1 < inner.bottom()) {
        let rest = Rect { x: inner.x + 1, y: top, width: inner.width.saturating_sub(2), height: inner.bottom() - top };
        put(buf, rest.x, rest.y, &"─".repeat(usize::from(rest.width)), rest.width, style(theme.border));
        draw_one(buf, Rect { y: rest.y + 1, height: rest.height - 1, ..rest }, works, clock, theme, hit);
    }
}

/// The clocks, a row for each, and the one that is asked about always among them.
fn draw_list(buf: &mut Buffer, inner: Rect, works: &Clockwork, (theme, lettered): (&Theme, bool), hit: &mut HitMap) {
    let (clocks, rows) = (&works.beats.clocks, usize::from(inner.height));
    let from = (works.picked + 1).saturating_sub(rows);
    // Names go before periods, which are told again below.
    let longest = clocks.iter().map(|clock| Span::raw(called(&clock.who)).width()).max().unwrap_or(0);
    let narrow =
        inner.width < 38 || (longest + 26 > usize::from(inner.width) && longest + 16 <= usize::from(inner.width));
    for (row, (i, clock)) in clocks.iter().enumerate().skip(from).take(rows).enumerate() {
        let y = inner.y + row as u16;
        let asked = i == works.picked;
        hit.clocks.push((Rect { y, height: 1, ..inner }, i));
        if asked {
            buf.set_style(Rect { y, height: 1, ..inner }, Style::new().bg(theme.selection.color()));
        }
        let colour = if i < RINGS { theme.hue(i) } else { theme.muted };
        match (lettered, at_work(clock, works)) {
            (true, false) => put(buf, inner.x + 1, y, &letter(i), 1, style(colour)),
            (true, true) => put_bold(buf, inner.x + 1, y, &letter(i), 1, colour),
            (false, works) => put(buf, inner.x + 1, y, if works { "◉" } else { "●" }, 1, style(colour)),
        };
        let when = countdown(clock, works);
        let late = missed(clock, works) > 0;
        let end = put_right(buf, inner.right() - 1, y, &when, style(if late { theme.warn } else { theme.text }));
        let period = if narrow { String::new() } else { format!("{}  ", exactly(clock.pulse.period)) };
        let column = if narrow { end } else { inner.right().saturating_sub(12).min(end) };
        let end = put_right(buf, column, y, &period, style(theme.text_dim));
        let room = end.saturating_sub(inner.x + 4);
        let name = ends(called(&clock.who), usize::from(room));
        let look = style(if asked { theme.text } else { theme.text_dim });
        put(buf, inner.x + 3, y, &name, room, look);
    }
}

/// What is known of one clock, the most important first: where there is no room the last lines are missing.
fn draw_one(buf: &mut Buffer, area: Rect, works: &Clockwork, clock: &Clock, theme: &Theme, hit: &mut HitMap) {
    let (now, pulse) = (works.now(), &clock.pulse);
    let mut y = area.y;
    // The first of the ways to say it that fits. If none does, half of a number would be a lie, so nothing of it is said.
    let mut write = |buf: &mut Buffer, ways: &[&[(&str, Rgb)]]| {
        let wide = |way: &&&[(&str, Rgb)]| way.iter().map(|(text, _)| Span::raw(*text).width()).sum::<usize>();
        let Some(fits) = ways.iter().find(|way| wide(way) <= usize::from(area.width)) else { return y };
        let mut x = area.x;
        for (text, colour) in fits.iter().filter(|_| y < area.bottom()) {
            x = put(buf, x, y, text, area.right().saturating_sub(x), style(*colour));
        }
        y += 1;
        y
    };
    let (text, dim) = (theme.text, theme.text_dim);
    let what = sentence(clock);
    write(buf, &[&[(&format!("{} ", sign(clock)), dim), (&what, text)], &[(&what, text)]]);
    let (due, missed) = (clock.next(now).0, missed(clock, works));
    let hour = |at: f64| Hour((works.beats.since as f64 / 1_000.0 + at).round() as u64).to_string();
    let left_out = if (1..GONE).contains(&missed) { format!(" · {missed} missed") } else { String::new() };
    let [long, short] = match due {
        _ if missed >= GONE => {
            [(); 2].map(|()| format!("silent since {}", hour(pulse.beats.last().map_or(0.0, |beat| beat.at))))
        }
        None => ["at work: the rest begins when it is done".into(), "at work".into()],
        Some(due) if overdue(clock, now) => [(); 2].map(|()| format!("was due {}", hour(due.at))),
        Some(due) => {
            let (at, give) = (hour(due.at), exactly((due.high - due.low) / 2.0));
            [format!("next {at}, give or take {give}"), format!("next {at} ±{give}")]
        }
    };
    write(buf, &[&[(&long, text), (&left_out, theme.warn)], &[(&short, text), (&left_out, theme.warn)]]);
    let (kept, told) = pulse.kept();
    let (kept, odds) = (format!("{kept} of {told}"), odds(pulse.evidence));
    write(
        buf,
        &[
            &[(&kept, text), (" as foretold · chance ", dim), (&odds, text)],
            &[(&kept, text), (" · chance ", dim), (&odds, text)],
            &[(&kept, text), (" · ", dim), (&odds, text)],
            &[("chance ", dim), (&odds, text)],
            &[(&odds, text)],
        ],
    );
    let percent = percent(pulse.likely);
    let share = |kind: Kind| format!("{} %", percent[kind as usize]);
    let look = |kind: Kind| if pulse.kind == kind { text } else { dim };
    let kinds = [Kind::Clock, Kind::Timer, Kind::Rest];
    let [by_clock, timer, rest] = pulse.likely;
    if pulse.likely[pulse.kind as usize] < TOLD {
        // Whoever always takes equally long shows no difference between the two, nor does whoever is never late.
        let [long, short] = if timer + rest > 0.9 && timer.to_bits() == rest.to_bits() {
            ["a timer or a rest: its runs are too alike", "timer or rest"]
        } else if by_clock + timer > 0.9 {
            ["a clock or a timer: it is never late", "clock or timer"]
        } else {
            ["clock, timer or rest: not told yet", "kind: not told yet"]
        };
        write(buf, &[&[(long, dim)], &[(short, dim)]]);
    } else {
        let [clock, timer, rest] = kinds.map(share);
        let [one, two, three] = kinds.map(look);
        let (clock, timer, rest) = (format!("clock {clock}"), format!(" · timer {timer}"), format!(" · rest {rest}"));
        let name = ["a clock: ", "a timer: ", "a rest: "][pulse.kind as usize];
        let best = share(pulse.kind);
        write(buf, &[&[(&clock, one), (&timer, two), (&rest, three)], &[(name, dim), (&best, text), (" sure", dim)]]);
    }
    let y = write(buf, &[&[(&kin(clock, usize::from(area.width)), dim)]]);
    // The score of all clocks at the bottom, the record of this one between it and the words.
    let left = area.bottom().saturating_sub(y);
    let score = works.beats.clocks.len().min(RINGS) as u16 + 2;
    let score = if left >= score + 6 { score } else { 0 };
    if left >= score + 5 {
        draw_record(buf, Rect { y, height: left - score - 1, ..area }, clock, works, theme);
    }
    if score > 0 {
        draw_score(buf, Rect { y: area.bottom() - score, height: score, ..area }, works, theme, hit);
    }
}

/// When every clock struck, and when it is expected to: a line for each, time from left to right, and in the middle the
/// moment on display.
fn draw_score(buf: &mut Buffer, area: Rect, works: &Clockwork, theme: &Theme, hit: &mut HitMap) {
    let clocks = &works.beats.clocks[..works.beats.clocks.len().min(RINGS)];
    let now = works.now();
    // The slowest one has room for two beats on either side.
    let half = 2.2 * clocks.last().map_or(1.0, |clock| clock.pulse.period);
    let wide = f64::from(area.width) * 2.0;
    let dot = |at: f64| ((at - now + half) / (2.0 * half) * wide).floor();
    let middle = area.x + area.width / 2;
    let lines = Rect { height: clocks.len() as u16, ..area };
    hit.score = Some((lines, now - half, 2.0 * half / f64::from(area.width)));
    for (i, clock) in clocks.iter().enumerate() {
        let y = area.y + i as u16;
        let colour = theme.hue(i);
        put(buf, area.x, y, &"┈".repeat(usize::from(area.width)), area.width, style(theme.border));
        let missed = missed(clock, works);
        // What was stands tall. What is expected lies low, and is as wide as it is unsure.
        let past = clock.pulse.beats.iter().filter(|beat| beat.at <= now).map(|beat| (beat.at, beat.at, true));
        let ahead = if clock.pulse.kind == Kind::Rest { 1 } else { 64 };
        let ahead = (1..=ahead).map(|n| clock.pulse.next(missed + n)).map(|due| (due.low, due.high, false));
        // What nobody knows is not drawn: when a rest ends that has not begun, or that should have ended.
        let unknown = clock.pulse.kind == Kind::Rest && (clock.works || overdue(clock, now));
        let ahead = ahead.filter(|_| missed < GONE && !unknown);
        for (from, to, was) in past.chain(ahead) {
            let (from, to) = (dot(from).max(0.0), dot(to).min(wide - 1.0));
            for cell in (from / 2.0) as i64..=(to / 2.0) as i64 {
                if from > to || !(0..i64::from(area.width)).contains(&cell) {
                    continue;
                }
                let at = &mut buf[(area.x + cell as u16, y)];
                // A cell has two halves, and each is filled if the time it stands for is in the range.
                let half = |side: i64| (from..=to).contains(&((2 * cell + side) as f64));
                at.set_char(match (half(0), half(1), was) {
                    (true, true, true) => '█',
                    (true, true, false) => '▄',
                    (true, false, true) => '▌',
                    (false, _, true) => '▐',
                    (true, false, false) => '▖',
                    (false, _, false) => '▗',
                });
                at.set_fg(if was { colour.color() } else { colour.mix(theme.text, 0.25).color() });
            }
        }
    }
    for y in area.y..area.y + clocks.len() as u16 {
        let cell = &mut buf[(middle, y)];
        if cell.symbol() == "┈" {
            cell.set_char('│').set_fg(theme.text_dim.color());
        }
    }
    let y = area.bottom() - 1;
    let far = Uptime(half.round() as u64).to_string();
    put(buf, area.x, y, &format!("-{far}"), area.width, style(theme.muted));
    put_right(buf, area.right(), y, &format!("+{far}"), style(theme.muted));
    let here = if works.ahead > 0.0 { format!("now +{}", Uptime(works.ahead.round() as u64)) } else { "now".into() };
    put(buf, middle.saturating_sub(1), y, &here, 12, style(theme.text_dim));
}

/// How far off every beat was from when it was expected: early above, late below. The shade is the range that was
/// given beforehand, and goes on for the beats to come. The first row and the last say how far the picture reaches.
fn draw_record(buf: &mut Buffer, whole: Rect, clock: &Clock, works: &Clockwork, theme: &Theme) {
    let pulse = &clock.pulse;
    let area = Rect { y: whole.y + 1, height: whole.height.saturating_sub(2), ..whole };
    let told: Vec<(f64, f64, f64)> = pulse
        .beats
        .iter()
        .filter_map(|beat| beat.due.map(|due| (beat.at - due.at, due.low - due.at, due.high - due.at)))
        .collect();
    // A rest says only when it ends, not when the next one begins.
    let ahead = if pulse.kind == Kind::Rest { 1 } else { TO_COME };
    let missed = if pulse.kind == Kind::Rest { 0 } else { missed(clock, works) };
    let ahead: Vec<(f64, f64)> =
        (1..=ahead as u32).map(|n| pulse.next(missed + n)).map(|due| (due.low - due.at, due.high - due.at)).collect();
    let wide = usize::from(area.width);
    // Few beats stand further apart than many.
    let apart = (2.0 * wide as f64 / (told.len() + 2 * ahead.len()).max(1) as f64).clamp(1.0, 12.0);
    let step = ((2.0 * apart) as usize).max(2);
    let past = told.len().min(((2 * wide - step * ahead.len()) as f64 / apart) as usize);
    let left = |beat: usize| (beat as f64 * apart) as usize;
    let told = &told[told.len() - past..];
    // The early ranges are wide, for little was known then. They may be cut off.
    let mut sizes: Vec<f64> = told.iter().map(|(off, ..)| off.abs()).collect();
    let last = told.iter().rev().take(told.len().div_ceil(2)).map(|(_, low, high)| high.max(-low));
    sizes.extend(last.chain(ahead.iter().map(|(low, high)| high.max(-low))));
    let most = sizes.into_iter().fold(works.beats.step, f64::max) * 1.05;
    let dots = f64::from(area.height) * 4.0;
    let row = |off: f64| ((f64::midpoint(off / most, 1.0) * dots) as i64).clamp(0, dots as i64 - 1) as usize;
    let mut canvas = vec![(0u8, 0u8); wide * usize::from(area.height)];
    let mut dot = |x: usize, y: usize, front: bool| {
        const BITS: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
        if let Some(cell) = canvas.get_mut(y / 4 * wide + x / 2) {
            let bit = BITS[x % 2][y % 4];
            if front { cell.0 |= bit } else { cell.1 |= bit }
        }
    };
    for (x, (off, low, high)) in told.iter().enumerate() {
        for edge in [row(*low), row(*high)] {
            (left(x)..left(x + 1)).for_each(|x| dot(x, edge, false));
        }
        (left(x)..left(x + 1)).take(2).for_each(|x| dot(x, row(*off), true));
    }
    let start = left(past).div_ceil(2) * 2;
    for (i, (low, high)) in ahead.iter().enumerate() {
        for x in start + step * i..start + step * (i + 1) {
            (row(*low)..=row(*high)).filter(|y| (x + y) % 2 == 0).for_each(|y| dot(x, y, false));
        }
    }
    for (i, (front, back)) in canvas.into_iter().enumerate().filter(|(_, (front, back))| front | back != 0) {
        let (x, y) = (area.x + (i % wide) as u16, area.y + (i / wide) as u16);
        let ahead = i % wide * 2 >= start;
        let colour = match (front, ahead) {
            (1.., _) => theme.text,
            (_, true) => theme.accent,
            _ => theme.muted,
        };
        buf[(x, y)].set_char(omni_core::braille::to_char(front | back)).set_fg(colour.color());
    }
    put_right(buf, whole.right(), whole.y, &format!("{} early", exactly(most)), style(theme.muted));
    put_right(buf, whole.right(), whole.bottom() - 1, &format!("{} late", exactly(most)), style(theme.muted));
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_oracle::pulse::{Run, listen};

    /// A clock that was heard in runs of two seconds at these times.
    fn clock(who: &str, starts: &[f64]) -> Clock {
        let runs: Vec<Run> = starts.iter().map(|start| Run { start: *start, end: start + 2.0 }).collect();
        let pulse = listen(&runs, 1.0).unwrap();
        let (who, with) = (who.into(), Vec::new());
        Clock { who, machine: false, sign: Sign::Works, by: None, with, pulse, work: 0.2, works: false }
    }

    fn works(clocks: Vec<Clock>, now: f64) -> Clockwork {
        Clockwork::of(Beats { heard: clocks.len(), clocks, since: 0, now, step: 1.0 })
    }

    /// Every minute, but each beat so much later than it should be.
    fn minutes(late: impl Fn(usize) -> f64) -> Vec<f64> {
        (0..20).map(|i| i as f64 * 60.0 + late(i)).collect()
    }

    fn theme() -> Theme {
        Theme::all().remove(0)
    }

    fn sky(works: &Clockwork, load: f64) -> Orrery {
        orrery(works, &theme(), ColorDepth::TrueColor, load, 400.0)
    }

    #[test]
    fn late_is_below_and_early_above() {
        for (off, below) in [(2.0, true), (-2.0, false)] {
            // Now and then a little off, and the last one much.
            let starts = minutes(|i| if i == 19 { off } else { f64::from(u8::from(i % 3 == 0)) });
            let works = works(vec![clock("a", &starts)], 1_150.0);
            let area = Rect::new(0, 0, 50, 21);
            let mut buf = Buffer::empty(area);
            draw_record(&mut buf, area, &works.beats.clocks[0], &works, &theme());
            let text = theme().text.color();
            let beats = (0..50u16).rev().flat_map(|x| (0..21u16).map(move |y| (x, y)));
            let (_, y) = beats.into_iter().find(|at| buf[*at].fg == text).unwrap();
            assert!(if below { y > 12 } else { y < 8 }, "{off}: row {y} of 21");
        }
    }

    #[test]
    fn the_arc_lies_around_the_place_where_it_is_due() {
        let works = works(vec![clock("a", &minutes(|i| f64::from(u8::from(i % 3 == 0)) * 3.0))], 1_170.0);
        let sky = sky(&works, 0.0);
        let arc = sky.rings[0].arcs.last().unwrap();
        let due = works.beats.clocks[0].pulse.next(1);
        let turn = |secs: f64| secs / 60.0 * TAU;
        assert!((arc.from - (TAU - turn(due.at - due.low))).abs() < 0.01, "{arc:?} {due:?}");
        assert!((arc.long - turn(due.high - due.low)).abs() < 0.01, "{arc:?} {due:?}");
    }

    #[test]
    fn what_shines_says_something() {
        let mut works = works(vec![clock("a", &minutes(|_| 0.0))], 1_170.0);
        assert!(sky(&works, 0.9).sun.glow > 2.0 * sky(&works, 0.1).sun.glow, "a busy machine");
        works.picked = 1;
        let (quiet, small) = (sky(&works, 0.0).balls[0].glow, sky(&works, 0.0).balls[0].size);
        works.beats.clocks[0].works = true;
        works.beats.clocks[0].work = 40.0;
        let (busy, large) = (sky(&works, 0.0).balls[0].glow, sky(&works, 0.0).balls[0].size);
        assert!(quiet < 0.1 && busy > 1.0, "{quiet} and {busy}: who is at work shines");
        assert!(large > 1.3 * small, "{small} and {large}: who works more is larger");
    }

    #[test]
    fn a_sentence_says_no_more_than_is_known() {
        let mut one = clock("a", &minutes(|_| 0.0));
        let mut say = |kind: Kind, likely: f64| {
            let rest = (1.0 - likely) / 2.0;
            one.pulse.kind = kind;
            one.pulse.likely = [rest; 3];
            one.pulse.likely[kind as usize] = likely;
            sentence(&one)
        };
        assert!(say(Kind::Clock, 0.95).ends_with("by a clock") && !say(Kind::Clock, 0.95).contains("likely"));
        assert!(say(Kind::Clock, 0.8).ends_with("likely by a clock"));
        assert!(!say(Kind::Clock, 0.6).contains("clock"));
        assert!(say(Kind::Timer, 0.95).contains("after it last began") && !say(Kind::Timer, 0.8).contains("began"));
        assert!(say(Kind::Rest, 0.95).contains("after it is done") && say(Kind::Rest, 0.5) == "every 1m 00.0s");
    }

    /// A rest of a minute after work of three to eight seconds.
    fn resting() -> Clock {
        let mut at = 0.0;
        let runs: Vec<Run> = (0..24)
            .map(|i| {
                let run = Run { start: at, end: at + 3.0 + f64::from(i * 7 % 6) };
                at = run.end + 60.0;
                run
            })
            .collect();
        Clock { pulse: listen(&runs, 1.0).unwrap(), ..clock("backup", &minutes(|_| 0.0)) }
    }

    /// The words about the first clock, line by line.
    fn words(works: &Clockwork, width: u16, height: u16) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        draw_one(&mut buf, area, works, &works.beats.clocks[0], &theme(), &mut HitMap::default());
        let line = |y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_owned();
        (0..height).map(line).collect()
    }

    #[test]
    fn a_silence_is_told_as_one_and_looks_like_one() {
        let one = resting();
        let (last, due, pace) = (one.pulse.beats.last().unwrap().at, one.pulse.next(1), one.pace());
        let at = |after: f64| works(vec![one.clone()], due.high + after);
        let (soon, late, gone) = (at(-5.0), at(5.0), at(5.0 + 2.0 * pace));
        let hour = |at: f64| Hour(at.round() as u64).to_string();
        assert_eq!(
            words(&soon, 60, 2)[1],
            format!("next {}, give or take {}", hour(due.at), exactly(due.at - due.low))
        );
        // What should have come is not said to come, and after three times it is not waited for any more.
        assert_eq!(words(&late, 60, 2)[1], format!("was due {} · 1 missed", hour(due.at)));
        assert_eq!(words(&gone, 60, 2)[1], format!("silent since {}", hour(last)));
        let say = |works: &Clockwork| report(&works.beats);
        assert!(say(&soon).contains(&format!("next {}, give or take {}\n", hour(due.at), exactly(due.at - due.low))));
        assert!(say(&late).contains(&format!("was due {}, and has not come", hour(due.at))), "{}", say(&late));
        assert!(say(&gone).contains(&format!("silent since {}: 3 missed", hour(last))), "{}", say(&gone));
        let (before, after) = (sky(&late, 0.0), sky(&gone, 0.0));
        assert!(after.rings[0].bright < 0.5 * before.rings[0].bright && after.rings[0].arcs.is_empty());
        assert_eq!((after.balls[0].colour, after.rings[0].colour), (light(theme().muted), light(theme().muted)));
        assert_eq!(before.balls[0].colour, light(theme().hue(0)));
        assert!(
            before.balls[0].glow > 0.5 && after.balls[0].glow < 0.2,
            "what is due shines, and what is gone does not"
        );
    }

    #[test]
    fn of_a_rest_only_the_next_end_is_drawn_and_none_that_is_over() {
        let one = resting();
        let due = one.pulse.next(1);
        for (now, works_on, count) in
            [(due.low - 20.0, false, 1), (due.low - 20.0, true, 0), (due.high + 9.0, false, 0)]
        {
            let works = works(vec![Clock { works: works_on, ..one.clone() }], now);
            let area = Rect::new(0, 0, 120, 3);
            let mut buf = Buffer::empty(area);
            draw_score(&mut buf, area, &works, &theme(), &mut HitMap::default());
            let low: Vec<bool> = (0..120u16).map(|x| "▖▗▄".contains(buf[(x, 0)].symbol())).collect();
            let marks = low.windows(2).filter(|two| !two[0] && two[1]).count();
            assert_eq!(marks, count, "at {now}, at work: {works_on}");
        }
    }

    #[test]
    fn numbers_mean_what_they_say() {
        let tens = |tens: f64| odds(tens * std::f64::consts::LN_10 + 1e-9);
        assert_eq!(
            [0.0, 2.9, 3.0, 20.9, 186.0].map(tens),
            ["1 in 1", "1 in 100", "1 in 1000", "1 in 10^20", "1 in 10^186"]
        );
        for likely in [[0.986, 0.007, 0.007], [1.0 / 3.0; 3], [1.0, 0.0, 0.0], [0.395, 0.604, 0.001]] {
            let percent = percent(likely);
            assert_eq!(percent.iter().sum::<u32>(), 100, "{likely:?}: {percent:?}");
            assert!(percent.iter().zip(likely).all(|(p, l)| (f64::from(*p) - 100.0 * l).abs() < 1.0), "{percent:?}");
        }
        // Six beats are left out, and two that are none come in between.
        let mut starts: Vec<f64> = (0..40).filter(|i| i % 6 != 3 || *i > 34).map(|i| f64::from(i) * 60.0).collect();
        starts.extend([7.5 * 60.0, 19.5 * 60.0]);
        starts.sort_by(f64::total_cmp);
        let one = clock("a", &starts);
        assert_eq!((one.pulse.beats.iter().map(|beat| beat.left_out).sum::<u32>(), one.pulse.strays), (6, 2));
        let told = report(&works(vec![one], 2_350.0).beats);
        assert!(told.contains(" as foretold, 6 left out, 2 in between that are none;"), "{told}");
    }

    #[test]
    fn where_there_is_little_room_less_is_said_and_nothing_false() {
        let mut one = clock("a", &minutes(|i| f64::from(u8::from(i % 3 == 0))));
        (one.by, one.with) = (Some("zsh".into()), ["cpu", "rustc", "tx"].map(Into::into).to_vec());
        one.pulse.evidence = 186.5 * std::f64::consts::LN_10;
        one.pulse.likely = [0.06, 0.47, 0.47];
        let works = works(vec![one.clone()], 1_170.0);
        let wide = words(&works, 70, 6);
        assert_eq!(wide[2], "17 of 18 as foretold · chance 1 in 10^186");
        assert_eq!(wide[3], "a timer or a rest: its runs are too alike");
        assert_eq!(wide[4], "started by zsh · with cpu, rustc, tx");
        // The smallest screen has room for 26 letters.
        for width in 26..70 {
            let told = words(&works, width, 6);
            let odds = told[2].rsplit_once(" in ").map(|(_, odds)| odds);
            assert!(odds.is_none_or(|odds| odds == "10^186"), "{width}: {told:?}");
            let kin = &told[4];
            let named = ["cpu", "rustc", "tx"].iter().filter(|name| kin.contains(**name)).count();
            let more: usize =
                kin.strip_suffix(" more").map_or(0, |kin| kin.rsplit(' ').next().unwrap().parse().unwrap());
            assert!(kin.ends_with('…') || kin.contains('…') || named + more == 3, "{width}: {kin}");
        }
        assert_eq!(kin(&one, 30), "started by zsh · with 3 more");
        assert_eq!(kin(&one, 35), "started by zsh · with 3 more");
        assert_eq!(kin(&one, 36), "started by zsh · with cpu, rustc, tx");
        // If it is no more a timer than a rest by accident, that is not said.
        one.pulse.likely = [0.3, 0.45, 0.25];
        assert_eq!(words(&works_of(one.clone()), 70, 6)[3], "clock, timer or rest: not told yet");
        // The simpler one goes first, but it is not called more likely than it is.
        one.pulse.likely = [0.39, 0.61, 0.0];
        assert_eq!(words(&works_of(one.clone()), 70, 6)[3], "a clock or a timer: it is never late");
        one.pulse.likely = [0.86, 0.07, 0.07];
        assert_eq!(words(&works_of(one), 70, 6)[3], "clock 86 % · timer 7 % · rest 7 %");
    }

    fn works_of(clock: Clock) -> Clockwork {
        works(vec![clock], 1_170.0)
    }

    #[test]
    fn who_has_no_name_is_told_all_the_same() {
        let works = works(vec![clock(" ", &minutes(|_| 0.0))], 1_170.0);
        assert!(report(&works.beats).starts_with("\n  (no name)  begins to work every"), "{}", report(&works.beats));
    }

    #[test]
    fn what_is_to_come_stands_where_it_is_expected() {
        let works = works(vec![clock("a", &minutes(|_| 0.0))], 1_170.0);
        let area = Rect::new(0, 0, 60, 3);
        let mut buf = Buffer::empty(area);
        let mut hit = HitMap::default();
        draw_score(&mut buf, area, &works, &theme(), &mut hit);
        let (_, from, each) = hit.score.unwrap();
        let marks = |chars: &str| -> Vec<f64> {
            let cells = (0..60u16).filter(|x| chars.contains(buf[(*x, 0)].symbol()));
            cells.map(|x| from + (f64::from(x) + 0.5) * each).collect()
        };
        let (was, due) = (marks("▌▐█"), marks("▖▗▄"));
        assert!(was.len() == 2 && due.len() >= 2, "{was:?} {due:?}");
        for at in was.iter().chain(&due) {
            let off = (at / 60.0).round() * 60.0 - at;
            assert!(off.abs() <= each + 1.0, "{at}: {off} from a minute");
        }
        assert!(was.iter().all(|at| *at < 1_170.0) && due.iter().all(|at| *at > 1_170.0 - each));
    }

    #[test]
    fn words_are_taken_out_of_the_light_only_as_far_as_needed() {
        assert!((apart(Rgb(255, 255, 255), Rgb(0, 0, 0)) - 21.0).abs() < 1e-6);
        assert!((apart(Rgb(90, 90, 90), Rgb(90, 90, 90)) - 1.0).abs() < 1e-12);
        let theme = theme();
        let area = Rect::new(0, 0, 9, 1);
        let mut buf = Buffer::empty(area);
        let grounds = [theme.bg, Rgb(20, 20, 30), Rgb(240, 220, 160)];
        (0..9u16).for_each(|x| _ = buf[(x, 0)].set_bg(grounds[usize::from(x / 3)].color()));
        let labels = Labels { area, theme: &theme, scale: (1.0, 1.0), taken: Vec::new() };
        labels.say(&mut buf, area, "abcdefghi", false);
        for x in 0..9u16 {
            let Color::Rgb(r, g, b) = buf[(x, 0)].bg else { panic!("no colour") };
            assert!(apart(Rgb(r, g, b), theme.text) >= LEGIBLE, "{x}");
        }
        assert_eq!(buf[(4, 0)].bg, grounds[1].color(), "where it can be read already nothing is changed");
    }
}
