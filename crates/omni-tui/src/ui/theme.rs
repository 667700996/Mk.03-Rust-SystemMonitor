//! Colour: themes, perceptual gradients and terminal colour depth.
//!
//! Gradients are interpolated in **OKLab** (Björn Ottosson, 2020), a
//! perceptually uniform space: equal steps in the parameter look like equal
//! steps in colour, with none of the muddy greys or sudden hue jumps that
//! naïve sRGB interpolation produces between, say, blue and orange. Each
//! gradient is baked once into a 256-entry lookup table, so colouring a cell
//! during rendering is a single array index.
//!
//! Terminals without 24-bit colour get the same frame quantised to the
//! xterm-256 palette in one pass over the finished buffer (see
//! [`ColorDepth::apply`]), so no drawing code ever has to care.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

/// An sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Parses `0xRRGGBB`.
    #[must_use]
    pub const fn hex(v: u32) -> Self {
        Self((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// As a ratatui colour.
    #[must_use]
    pub const fn color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }

    /// Linear blend towards `other` in OKLab (`t = 0` → self, `1` → other).
    #[must_use]
    pub fn mix(self, other: Self, t: f64) -> Self {
        let (a, b) = (Oklab::from(self), Oklab::from(other));
        Oklab { l: lerp(a.l, b.l, t), a: lerp(a.a, b.a, t), b: lerp(a.b, b.b, t) }.into()
    }

    /// Scales perceptual lightness by `k` while keeping hue.
    #[must_use]
    pub fn dim(self, k: f64) -> Self {
        let mut c = Oklab::from(self);
        c.l *= k;
        c.a *= k.sqrt();
        c.b *= k.sqrt();
        c.into()
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// A colour in the OKLab perceptual space.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Oklab {
    l: f64,
    a: f64,
    b: f64,
}

fn srgb_to_linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f64) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

impl From<Rgb> for Oklab {
    fn from(Rgb(r, g, b): Rgb) -> Self {
        let (r, g, b) = (srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        Self {
            l: 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
            a: 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
            b: 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
        }
    }
}

impl From<Oklab> for Rgb {
    fn from(c: Oklab) -> Self {
        let l = (c.l + 0.396_337_777_4 * c.a + 0.215_803_757_3 * c.b).powi(3);
        let m = (c.l - 0.105_561_345_8 * c.a - 0.063_854_172_8 * c.b).powi(3);
        let s = (c.l - 0.089_484_177_5 * c.a - 1.291_485_548_0 * c.b).powi(3);
        Self(
            linear_to_srgb(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
            linear_to_srgb(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
            linear_to_srgb(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s),
        )
    }
}

/// A multi-stop gradient baked into a 256-entry OKLab-interpolated LUT.
#[derive(Clone, Debug)]
pub struct Gradient {
    lut: Box<[Rgb; 256]>,
}

impl Gradient {
    /// Evenly spaced stops.
    ///
    /// # Panics
    ///
    /// Panics if `stops` is empty.
    #[must_use]
    pub fn new(stops: &[Rgb]) -> Self {
        assert!(!stops.is_empty(), "a gradient needs at least one stop");
        let labs: Vec<Oklab> = stops.iter().map(|&c| c.into()).collect();
        let mut lut = Box::new([Rgb(0, 0, 0); 256]);
        for (i, slot) in lut.iter_mut().enumerate() {
            let t = i as f64 / 255.0 * (labs.len() - 1) as f64;
            let k = (t.floor() as usize).min(labs.len().saturating_sub(2));
            let f = if labs.len() == 1 { 0.0 } else { t - k as f64 };
            let (a, b) = (labs[k], labs[(k + 1).min(labs.len() - 1)]);
            *slot = Oklab { l: lerp(a.l, b.l, f), a: lerp(a.a, b.a, f), b: lerp(a.b, b.b, f) }.into();
        }
        Self { lut }
    }

    /// Colour at `t ∈ [0, 1]` (clamped; NaN maps to 0).
    #[inline]
    #[must_use]
    pub fn at(&self, t: f64) -> Rgb {
        let i = if t.is_nan() { 0 } else { (t.clamp(0.0, 1.0) * 255.0).round() as usize };
        self.lut[i]
    }
}

/// A complete visual identity.
///
/// Colours are written as CSS-style `0xRRGGBB` triplets, so the
/// `unreadable_literal` lint is silenced for this module's palettes.
#[derive(Clone, Debug)]
pub struct Theme {
    /// Display name.
    pub name: &'static str,
    /// Screen background.
    pub bg: Rgb,
    /// Panel background.
    pub surface: Rgb,
    /// Alternating-row / subtle fill.
    pub surface_alt: Rgb,
    /// Panel borders.
    pub border: Rgb,
    /// Primary text.
    pub text: Rgb,
    /// Secondary text.
    pub text_dim: Rgb,
    /// Tertiary text, grid lines.
    pub muted: Rgb,
    /// Brand accent.
    pub accent: Rgb,
    /// Good / nominal.
    pub ok: Rgb,
    /// Warning.
    pub warn: Rgb,
    /// Critical.
    pub crit: Rgb,
    /// Selected row background.
    pub selection: Rgb,
    /// Time-travel cursor column.
    pub cursor: Rgb,
    /// CPU chart, bottom → top.
    pub cpu: Gradient,
    /// Memory chart.
    pub mem: Gradient,
    /// Network receive.
    pub rx: Gradient,
    /// Network transmit.
    pub tx: Gradient,
    /// Temperature.
    pub temp: Gradient,
    /// Core heatmap, idle → saturated.
    pub heat: Gradient,
    /// Gauges, 0 → 100 %.
    pub load: Gradient,
}

#[allow(clippy::unreadable_literal)]
impl Theme {
    /// Every built-in theme, default first.
    #[must_use]
    pub fn all() -> Vec<Self> {
        vec![Self::nebula(), Self::aurora(), Self::ember(), Self::paper()]
    }

    /// Whether it is dark writing on a light ground.
    pub(super) fn is_light(&self) -> bool {
        Oklab::from(self.surface).l > 0.5
    }

    /// A background for things that are told apart by number only: as light as the panels ask for, each hue as far
    /// from the ones before as the golden angle can take it.
    #[must_use]
    pub fn tint(&self, n: usize) -> Rgb {
        let (l, chroma) = if self.is_light() { (0.87, 0.07) } else { (0.38, 0.085) };
        let angle = (n as f64 * 137.507_764 + 250.0).to_radians();
        Oklab { l, a: chroma * angle.cos(), b: chroma * angle.sin() }.into()
    }

    /// A colour for lines and shapes that are told apart by number only: all as light as each other, beginning with that of
    /// the accent, and each hue as far from the ones before as the golden angle can take it.
    #[must_use]
    pub fn hue(&self, n: usize) -> Rgb {
        let first = Oklab::from(self.accent);
        let (l, chroma) = if self.is_light() { (0.55, 0.13) } else { (0.78, 0.125) };
        let angle = first.b.atan2(first.a) + (n as f64 * 137.507_764).to_radians();
        Oklab { l, a: chroma * angle.cos(), b: chroma * angle.sin() }.into()
    }

    /// Looks a built-in theme up by (case-insensitive) name.
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Names of the built-in themes.
    #[must_use]
    pub fn names() -> Vec<&'static str> {
        Self::all().iter().map(|t| t.name).collect()
    }

    /// Deep-space blues with cyan and violet light.
    #[must_use]
    pub fn nebula() -> Self {
        let h = Rgb::hex;
        Self {
            name: "nebula",
            bg: h(0x0B0D17),
            surface: h(0x0F121F),
            surface_alt: h(0x141829),
            border: h(0x2A304A),
            text: h(0xE4E9F5),
            text_dim: h(0x939CB8),
            muted: h(0x4A526E),
            accent: h(0x5EE7FF),
            ok: h(0x4ADE80),
            warn: h(0xFBBF24),
            crit: h(0xFF4D6D),
            selection: h(0x262E52),
            cursor: h(0x3B2F6B),
            cpu: Gradient::new(&[h(0x1E3A8A), h(0x06B6D4), h(0x5EE7FF), h(0xE0FBFF)]),
            mem: Gradient::new(&[h(0x3B0F6B), h(0x8B5CF6), h(0xD8B4FE)]),
            rx: Gradient::new(&[h(0x064E3B), h(0x10B981), h(0xA7F3D0)]),
            tx: Gradient::new(&[h(0x7C2D12), h(0xF97316), h(0xFED7AA)]),
            temp: Gradient::new(&[h(0x1D4ED8), h(0xFBBF24), h(0xEF4444)]),
            heat: Gradient::new(&[h(0x111424), h(0x1E3A8A), h(0x06B6D4), h(0xFACC15), h(0xFF4D6D)]),
            load: Gradient::new(&[h(0x22C55E), h(0xFACC15), h(0xFF4D6D)]),
        }
    }

    /// Polar night with green and violet aurora.
    #[must_use]
    pub fn aurora() -> Self {
        let h = Rgb::hex;
        Self {
            name: "aurora",
            bg: h(0x0A1214),
            surface: h(0x0D171A),
            surface_alt: h(0x121F23),
            border: h(0x243B40),
            text: h(0xE6F4F1),
            text_dim: h(0x8FAFAA),
            muted: h(0x405C5A),
            accent: h(0x7CFFC4),
            ok: h(0x7CFFC4),
            warn: h(0xF6D365),
            crit: h(0xFF6B8B),
            selection: h(0x1D3A3A),
            cursor: h(0x3A2A5C),
            cpu: Gradient::new(&[h(0x0F3D3E), h(0x14B8A6), h(0x7CFFC4), h(0xF0FFF8)]),
            mem: Gradient::new(&[h(0x2E1065), h(0xA78BFA), h(0xF5D0FE)]),
            rx: Gradient::new(&[h(0x0C4A6E), h(0x38BDF8), h(0xBAE6FD)]),
            tx: Gradient::new(&[h(0x6B21A8), h(0xE879F9), h(0xFAE8FF)]),
            temp: Gradient::new(&[h(0x0E7490), h(0xF6D365), h(0xFF6B8B)]),
            heat: Gradient::new(&[h(0x0D171A), h(0x134E4A), h(0x14B8A6), h(0xA78BFA), h(0xFF6B8B)]),
            load: Gradient::new(&[h(0x34D399), h(0xF6D365), h(0xFF6B8B)]),
        }
    }

    /// Warm charcoal and molten amber.
    #[must_use]
    pub fn ember() -> Self {
        let h = Rgb::hex;
        Self {
            name: "ember",
            bg: h(0x120D0B),
            surface: h(0x17110E),
            surface_alt: h(0x1F1713),
            border: h(0x3D2D25),
            text: h(0xF7ECE4),
            text_dim: h(0xB8A090),
            muted: h(0x5E4A3F),
            accent: h(0xFFA53D),
            ok: h(0xA3E635),
            warn: h(0xFFC857),
            crit: h(0xFF4545),
            selection: h(0x3D261A),
            cursor: h(0x4A2A20),
            cpu: Gradient::new(&[h(0x5C1A0B), h(0xEA580C), h(0xFFA53D), h(0xFFF1C1)]),
            mem: Gradient::new(&[h(0x4C0D2E), h(0xE11D74), h(0xFBCFE8)]),
            rx: Gradient::new(&[h(0x365314), h(0xA3E635), h(0xECFCCB)]),
            tx: Gradient::new(&[h(0x713F12), h(0xFACC15), h(0xFEF9C3)]),
            temp: Gradient::new(&[h(0xA16207), h(0xEA580C), h(0xFF4545)]),
            heat: Gradient::new(&[h(0x17110E), h(0x5C1A0B), h(0xEA580C), h(0xFFC857), h(0xFFFBEB)]),
            load: Gradient::new(&[h(0xA3E635), h(0xFFC857), h(0xFF4545)]),
        }
    }

    /// A light theme for bright rooms and printed screenshots.
    #[must_use]
    pub fn paper() -> Self {
        let h = Rgb::hex;
        Self {
            name: "paper",
            bg: h(0xF6F4EF),
            surface: h(0xFBFAF7),
            surface_alt: h(0xF0EDE6),
            border: h(0xCFC9BC),
            text: h(0x1F232B),
            text_dim: h(0x5B616E),
            muted: h(0xA7A399),
            accent: h(0x2563EB),
            ok: h(0x15803D),
            warn: h(0xB45309),
            crit: h(0xDC2626),
            selection: h(0xDBE7FE),
            cursor: h(0xECDFFB),
            cpu: Gradient::new(&[h(0x93C5FD), h(0x3B82F6), h(0x1E3A8A)]),
            mem: Gradient::new(&[h(0xD8B4FE), h(0x9333EA), h(0x4C1D95)]),
            rx: Gradient::new(&[h(0x86EFAC), h(0x16A34A), h(0x14532D)]),
            tx: Gradient::new(&[h(0xFDBA74), h(0xEA580C), h(0x7C2D12)]),
            temp: Gradient::new(&[h(0x60A5FA), h(0xF59E0B), h(0xDC2626)]),
            heat: Gradient::new(&[h(0xF0EDE6), h(0xBFDBFE), h(0x3B82F6), h(0xF59E0B), h(0xDC2626)]),
            load: Gradient::new(&[h(0x16A34A), h(0xF59E0B), h(0xDC2626)]),
        }
    }
}

/// How many colours the terminal can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorDepth {
    /// 24-bit colour.
    #[default]
    TrueColor,
    /// The xterm 256-colour palette.
    Ansi256,
    /// No colour at all: only glyphs, bold, underline and reverse video.
    Monochrome,
}

impl ColorDepth {
    /// Guesses from `$NO_COLOR` (<https://no-color.org>), `$COLORTERM` (the
    /// de-facto truecolor signal) and `$TERM_PROGRAM`.
    #[must_use]
    pub fn detect() -> Self {
        let var = |name| std::env::var(name).unwrap_or_default();
        Self::from_env(&var("NO_COLOR"), &var("COLORTERM"), &var("TERM_PROGRAM"))
    }

    /// The guess for these values; an unset variable is an empty one.
    fn from_env(no_color: &str, colorterm: &str, program: &str) -> Self {
        let colorterm = colorterm.to_ascii_lowercase();
        if !no_color.is_empty() {
            Self::Monochrome
        } else if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            Self::TrueColor
        } else if program == "Apple_Terminal" {
            // Terminal.app silently mangles 24-bit escapes.
            Self::Ansi256
        } else {
            Self::TrueColor
        }
    }

    /// Makes `buf`, drawn with `theme`, fit for a terminal of this depth: every RGB colour is rewritten, and whatever
    /// a terminal would obey instead of showing it is taken out.
    pub fn apply(self, buf: &mut Buffer, theme: &Theme) {
        disarm(buf);
        match self {
            Self::TrueColor => {}
            Self::Ansi256 => {
                for cell in &mut buf.content {
                    if let Color::Rgb(r, g, b) = cell.fg {
                        cell.fg = Color::Indexed(to_ansi256(Rgb(r, g, b)));
                    }
                    if let Color::Rgb(r, g, b) = cell.bg {
                        cell.bg = Color::Indexed(to_ansi256(Rgb(r, g, b)));
                    }
                }
            }
            Self::Monochrome => {
                let (knockout, cursor) = (theme.bg.color(), theme.cursor.color());
                for cell in &mut buf.content {
                    // Two backgrounds carry meaning: a badge's, whose text is
                    // knocked out in the page colour, and the time cursor's.
                    if cell.fg == knockout || cell.bg == cursor {
                        cell.modifier.insert(Modifier::REVERSED);
                    }
                    cell.fg = Color::Reset;
                    cell.bg = Color::Reset;
                }
            }
        }
    }

    /// The colour of a gauge's unfilled track. Without colour it would look
    /// like the filled part, so there is none.
    #[must_use]
    pub fn track(self, colour: Rgb) -> Option<Rgb> {
        (self != Self::Monochrome).then_some(colour)
    }
}

/// Takes out what a terminal would obey instead of showing it: control characters, and marks that turn the direction
/// of writing around. Names of programs and machines come from elsewhere, and anything may be in them.
fn disarm(buf: &mut Buffer) {
    let obeyed = |c: char| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    for cell in &mut buf.content {
        // Nearly every cell holds one printable letter or one sign of ours.
        if cell.symbol().chars().any(obeyed) {
            let rest: String = cell.symbol().chars().filter(|c| !obeyed(*c)).collect();
            cell.set_symbol(if rest.is_empty() { " " } else { &rest });
        }
    }
}

/// The levels of the 6×6×6 cube of xterm.
const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];

/// What xterm shows for a number of its cube or its greys. The first 16 are up to the terminal.
#[must_use]
pub fn from_ansi256(index: u8) -> Option<Rgb> {
    let level = |part: u8| LEVELS[usize::from(part % 6)] as u8;
    match index {
        0..=15 => None,
        16..=231 => Some(Rgb(level((index - 16) / 36), level((index - 16) / 6), level(index - 16))),
        _ => {
            let grey = 8 + 10 * (index - 232);
            Some(Rgb(grey, grey, grey))
        }
    }
}

/// Nearest xterm-256 colour: the better of the 6×6×6 cube and the 24-step grey ramp.
#[must_use]
pub fn to_ansi256(Rgb(r, g, b): Rgb) -> u8 {
    let nearest_level = |v: u8| -> usize {
        let v = i32::from(v);
        (0..6).min_by_key(|&i| (LEVELS[i] - v).abs()).unwrap_or(0)
    };
    let dist = |a: (i32, i32, i32), b: (i32, i32, i32)| {
        // "Redmean" weighting approximates perceptual distance cheaply.
        let rm = i32::midpoint(a.0, b.0);
        let (dr, dg, db) = (a.0 - b.0, a.1 - b.1, a.2 - b.2);
        (((512 + rm) * dr * dr) >> 8) + 4 * dg * dg + (((767 - rm) * db * db) >> 8)
    };
    let target = (i32::from(r), i32::from(g), i32::from(b));
    let (ri, gi, bi) = (nearest_level(r), nearest_level(g), nearest_level(b));
    let cube = (LEVELS[ri], LEVELS[gi], LEVELS[bi]);
    let cube_index = 16 + 36 * ri + 6 * gi + bi;

    let avg = (target.0 + target.1 + target.2) / 3;
    let gi = ((avg - 8).max(0) / 10).min(23);
    let grey_level = 8 + 10 * gi;
    let grey = (grey_level, grey_level, grey_level);

    if dist(target, grey) < dist(target, cube) { (232 + gi) as u8 } else { cube_index as u8 }
}

#[cfg(test)]
#[allow(clippy::unreadable_literal)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_is_exact_for_srgb() {
        for v in [0x000000, 0xFFFFFF, 0x5EE7FF, 0xFF4D6D, 0x123456, 0x808080] {
            let c = Rgb::hex(v);
            assert_eq!(Rgb::from(Oklab::from(c)), c, "{v:06x}");
        }
    }

    #[test]
    fn every_colour_of_xterm_is_the_nearest_to_itself() {
        assert_eq!(
            (from_ansi256(15), from_ansi256(16), from_ansi256(231)),
            (None, Some(Rgb(0, 0, 0)), Some(Rgb(255, 255, 255)))
        );
        for i in 16..=255 {
            let colour = from_ansi256(i).unwrap();
            assert_eq!(from_ansi256(to_ansi256(colour)), Some(colour), "{i}");
        }
    }

    #[test]
    fn gradient_hits_its_stops() {
        let g = Gradient::new(&[Rgb::hex(0x0000FF), Rgb::hex(0xFF8000)]);
        assert_eq!(g.at(0.0), Rgb::hex(0x0000FF));
        assert_eq!(g.at(1.0), Rgb::hex(0xFF8000));
        assert_eq!(g.at(f64::NAN), g.at(0.0));
        assert_eq!(g.at(7.0), g.at(1.0));
    }

    #[test]
    fn oklab_midpoint_is_not_muddy() {
        // Blue ↔ yellow through sRGB passes a desaturated grey; OKLab stays lighter and cleaner.
        let (blue, yellow) = (Rgb::hex(0x0000FF), Rgb::hex(0xFFFF00));
        let mid = blue.mix(yellow, 0.5);
        let srgb_mid = Rgb(127, 127, 127);
        assert!(Oklab::from(mid).l > Oklab::from(srgb_mid).l);
    }

    #[test]
    fn ansi256_quantisation() {
        assert_eq!(to_ansi256(Rgb(0, 0, 0)), 16);
        assert_eq!(to_ansi256(Rgb(255, 255, 255)), 231);
        assert_eq!(to_ansi256(Rgb(255, 0, 0)), 196);
        assert_eq!(to_ansi256(Rgb(128, 128, 128)), 244);
        // What the palette has is found, and beyond its greys there is white.
        assert_eq!(to_ansi256(Rgb(95, 135, 175)), 16 + 36 + 12 + 3);
        assert_eq!((to_ansi256(Rgb(238, 238, 238)), to_ansi256(Rgb(17, 17, 17))), (255, 232));
        assert_eq!((to_ansi256(Rgb(252, 252, 252)), to_ansi256(Rgb(248, 248, 248))), (231, 231));
    }

    #[test]
    fn a_terminal_of_256_colours_is_sent_no_others() {
        let theme = Theme::nebula();
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 3, 1));
        buf.set_string(0, 0, "abc", ratatui::style::Style::new().fg(theme.accent.color()).bg(theme.bg.color()));
        ColorDepth::Ansi256.apply(&mut buf, &theme);
        let (fg, bg) = (Color::Indexed(to_ansi256(theme.accent)), Color::Indexed(to_ansi256(theme.bg)));
        assert!(buf.content.iter().all(|c| c.fg == fg && c.bg == bg));
    }

    #[test]
    fn a_gradient_is_even_to_the_eye() {
        let g = Gradient::new(&[Rgb::hex(0x0000FF), Rgb::hex(0xFFFF00)]);
        let light = |at: f64| Oklab::from(g.at(at)).l;
        let (dark, bright) = (light(0.0), light(1.0));
        for at in [0.25, 0.5, 0.75] {
            assert!((light(at) - dark - (bright - dark) * at).abs() < 0.01, "at {at}");
        }
    }

    #[test]
    fn no_color_outranks_the_other_variables_unless_it_is_empty() {
        use ColorDepth::{Ansi256, Monochrome, TrueColor};
        assert_eq!(ColorDepth::from_env("1", "truecolor", ""), Monochrome);
        assert_eq!(ColorDepth::from_env("0", "", "Apple_Terminal"), Monochrome, "any value counts");
        assert_eq!(ColorDepth::from_env("", "", "Apple_Terminal"), Ansi256);
        assert_eq!(ColorDepth::from_env("", "TrueColor", "Apple_Terminal"), TrueColor);
        assert_eq!(ColorDepth::from_env("", "", ""), TrueColor);
    }

    #[test]
    fn themes_are_named_uniquely() {
        let names = Theme::names();
        let mut dedup = names.clone();
        dedup.dedup();
        assert_eq!(names, dedup);
        assert!(Theme::by_name("NEBULA").is_some());
    }

    #[test]
    fn text_can_be_read_on_every_tint_and_neighbours_differ() {
        let light = |c: Rgb| {
            let [r, g, b] = [c.0, c.1, c.2].map(srgb_to_linear);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for theme in Theme::all() {
            for n in 0..64 {
                let tint = theme.tint(n);
                let (a, b) = (light(theme.text) + 0.05, light(tint) + 0.05);
                let ratio = a.max(b) / a.min(b);
                assert!(ratio >= 4.5, "{} {n}: {ratio:.2}", theme.name);
                let (x, y) = (Oklab::from(tint), Oklab::from(theme.tint(n + 1)));
                assert!((x.a - y.a).hypot(x.b - y.b) > 0.1, "{} {n}: {tint:?}", theme.name);
            }
        }
    }
}
