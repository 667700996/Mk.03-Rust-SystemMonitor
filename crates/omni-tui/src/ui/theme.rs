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
use ratatui::style::Color;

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

impl Theme {
    /// Every built-in theme, default first.
    #[must_use]
    pub fn all() -> Vec<Self> {
        vec![Self::nebula(), Self::aurora(), Self::ember(), Self::paper()]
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
            bg: h(0x0B_0D_17),
            surface: h(0x0F_12_1F),
            surface_alt: h(0x14_18_29),
            border: h(0x2A_30_4A),
            text: h(0xE4_E9_F5),
            text_dim: h(0x93_9C_B8),
            muted: h(0x4A_52_6E),
            accent: h(0x5E_E7_FF),
            ok: h(0x4A_DE_80),
            warn: h(0xFB_BF_24),
            crit: h(0xFF_4D_6D),
            selection: h(0x26_2E_52),
            cursor: h(0x3B_2F_6B),
            cpu: Gradient::new(&[h(0x1E_3A_8A), h(0x06_B6_D4), h(0x5E_E7_FF), h(0xE0_FB_FF)]),
            mem: Gradient::new(&[h(0x3B_0F_6B), h(0x8B_5C_F6), h(0xD8_B4_FE)]),
            rx: Gradient::new(&[h(0x06_4E_3B), h(0x10_B9_81), h(0xA7_F3_D0)]),
            tx: Gradient::new(&[h(0x7C_2D_12), h(0xF9_73_16), h(0xFE_D7_AA)]),
            temp: Gradient::new(&[h(0x1D_4E_D8), h(0xFB_BF_24), h(0xEF_44_44)]),
            heat: Gradient::new(&[h(0x11_14_24), h(0x1E_3A_8A), h(0x06_B6_D4), h(0xFA_CC_15), h(0xFF_4D_6D)]),
            load: Gradient::new(&[h(0x22_C5_5E), h(0xFA_CC_15), h(0xFF_4D_6D)]),
        }
    }

    /// Polar night with green and violet aurora.
    #[must_use]
    pub fn aurora() -> Self {
        let h = Rgb::hex;
        Self {
            name: "aurora",
            bg: h(0x0A_12_14),
            surface: h(0x0D_17_1A),
            surface_alt: h(0x12_1F_23),
            border: h(0x24_3B_40),
            text: h(0xE6_F4_F1),
            text_dim: h(0x8F_AF_AA),
            muted: h(0x40_5C_5A),
            accent: h(0x7C_FF_C4),
            ok: h(0x7C_FF_C4),
            warn: h(0xF6_D3_65),
            crit: h(0xFF_6B_8B),
            selection: h(0x1D_3A_3A),
            cursor: h(0x3A_2A_5C),
            cpu: Gradient::new(&[h(0x0F_3D_3E), h(0x14_B8_A6), h(0x7C_FF_C4), h(0xF0_FF_F8)]),
            mem: Gradient::new(&[h(0x2E_10_65), h(0xA7_8B_FA), h(0xF5_D0_FE)]),
            rx: Gradient::new(&[h(0x0C_4A_6E), h(0x38_BD_F8), h(0xBA_E6_FD)]),
            tx: Gradient::new(&[h(0x6B_21_A8), h(0xE8_79_F9), h(0xFA_E8_FF)]),
            temp: Gradient::new(&[h(0x0E_74_90), h(0xF6_D3_65), h(0xFF_6B_8B)]),
            heat: Gradient::new(&[h(0x0D_17_1A), h(0x13_4E_4A), h(0x14_B8_A6), h(0xA7_8B_FA), h(0xFF_6B_8B)]),
            load: Gradient::new(&[h(0x34_D3_99), h(0xF6_D3_65), h(0xFF_6B_8B)]),
        }
    }

    /// Warm charcoal and molten amber.
    #[must_use]
    pub fn ember() -> Self {
        let h = Rgb::hex;
        Self {
            name: "ember",
            bg: h(0x12_0D_0B),
            surface: h(0x17_11_0E),
            surface_alt: h(0x1F_17_13),
            border: h(0x3D_2D_25),
            text: h(0xF7_EC_E4),
            text_dim: h(0xB8_A0_90),
            muted: h(0x5E_4A_3F),
            accent: h(0xFF_A5_3D),
            ok: h(0xA3_E6_35),
            warn: h(0xFF_C8_57),
            crit: h(0xFF_45_45),
            selection: h(0x3D_26_1A),
            cursor: h(0x4A_2A_20),
            cpu: Gradient::new(&[h(0x5C_1A_0B), h(0xEA_58_0C), h(0xFF_A5_3D), h(0xFF_F1_C1)]),
            mem: Gradient::new(&[h(0x4C_0D_2E), h(0xE1_1D_74), h(0xFB_CF_E8)]),
            rx: Gradient::new(&[h(0x36_53_14), h(0xA3_E6_35), h(0xEC_FC_CB)]),
            tx: Gradient::new(&[h(0x71_3F_12), h(0xFA_CC_15), h(0xFE_F9_C3)]),
            temp: Gradient::new(&[h(0xA1_62_07), h(0xEA_58_0C), h(0xFF_45_45)]),
            heat: Gradient::new(&[h(0x17_11_0E), h(0x5C_1A_0B), h(0xEA_58_0C), h(0xFF_C8_57), h(0xFF_FB_EB)]),
            load: Gradient::new(&[h(0xA3_E6_35), h(0xFF_C8_57), h(0xFF_45_45)]),
        }
    }

    /// A light theme for bright rooms and printed screenshots.
    #[must_use]
    pub fn paper() -> Self {
        let h = Rgb::hex;
        Self {
            name: "paper",
            bg: h(0xF6_F4_EF),
            surface: h(0xFB_FA_F7),
            surface_alt: h(0xF0_ED_E6),
            border: h(0xCF_C9_BC),
            text: h(0x1F_23_2B),
            text_dim: h(0x5B_61_6E),
            muted: h(0xA7_A3_99),
            accent: h(0x25_63_EB),
            ok: h(0x15_80_3D),
            warn: h(0xB4_53_09),
            crit: h(0xDC_26_26),
            selection: h(0xDB_E7_FE),
            cursor: h(0xEC_DF_FB),
            cpu: Gradient::new(&[h(0x93_C5_FD), h(0x3B_82_F6), h(0x1E_3A_8A)]),
            mem: Gradient::new(&[h(0xD8_B4_FE), h(0x93_33_EA), h(0x4C_1D_95)]),
            rx: Gradient::new(&[h(0x86_EF_AC), h(0x16_A3_4A), h(0x14_53_2D)]),
            tx: Gradient::new(&[h(0xFD_BA_74), h(0xEA_58_0C), h(0x7C_2D_12)]),
            temp: Gradient::new(&[h(0x60_A5_FA), h(0xF5_9E_0B), h(0xDC_26_26)]),
            heat: Gradient::new(&[h(0xF0_ED_E6), h(0xBF_DB_FE), h(0x3B_82_F6), h(0xF5_9E_0B), h(0xDC_26_26)]),
            load: Gradient::new(&[h(0x16_A3_4A), h(0xF5_9E_0B), h(0xDC_26_26)]),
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
}

impl ColorDepth {
    /// Guesses from `$COLORTERM` (the de-facto truecolor signal) and `$TERM_PROGRAM`.
    #[must_use]
    pub fn detect() -> Self {
        let colorterm = std::env::var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let program = std::env::var("TERM_PROGRAM").unwrap_or_default();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            Self::TrueColor
        } else if program == "Apple_Terminal" {
            // Terminal.app silently mangles 24-bit escapes.
            Self::Ansi256
        } else {
            Self::TrueColor
        }
    }

    /// Rewrites every RGB colour in `buf` for this depth.
    pub fn apply(self, buf: &mut Buffer) {
        if self == Self::TrueColor {
            return;
        }
        for cell in &mut buf.content {
            if let Color::Rgb(r, g, b) = cell.fg {
                cell.fg = Color::Indexed(to_ansi256(Rgb(r, g, b)));
            }
            if let Color::Rgb(r, g, b) = cell.bg {
                cell.bg = Color::Indexed(to_ansi256(Rgb(r, g, b)));
            }
        }
    }
}

/// Nearest xterm-256 colour: the better of the 6×6×6 cube and the 24-step grey ramp.
#[must_use]
pub fn to_ansi256(Rgb(r, g, b): Rgb) -> u8 {
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let nearest_level = |v: u8| -> usize {
        let v = i32::from(v);
        (0..6).min_by_key(|&i| (LEVELS[i] - v).abs()).unwrap_or(0)
    };
    let dist = |a: (i32, i32, i32), b: (i32, i32, i32)| {
        // "Redmean" weighting approximates perceptual distance cheaply.
        let rm = (a.0 + b.0) / 2;
        let (dr, dg, db) = (a.0 - b.0, a.1 - b.1, a.2 - b.2);
        ((512 + rm) * dr * dr >> 8) + 4 * dg * dg + ((767 - rm) * db * db >> 8)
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
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_is_exact_for_srgb() {
        for v in [0x00_00_00, 0xFF_FF_FF, 0x5E_E7_FF, 0xFF_4D_6D, 0x12_34_56, 0x80_80_80] {
            let c = Rgb::hex(v);
            assert_eq!(Rgb::from(Oklab::from(c)), c, "{v:06x}");
        }
    }

    #[test]
    fn gradient_hits_its_stops() {
        let g = Gradient::new(&[Rgb::hex(0x00_00_FF), Rgb::hex(0xFF_80_00)]);
        assert_eq!(g.at(0.0), Rgb::hex(0x00_00_FF));
        assert_eq!(g.at(1.0), Rgb::hex(0xFF_80_00));
        assert_eq!(g.at(f64::NAN), g.at(0.0));
        assert_eq!(g.at(7.0), g.at(1.0));
    }

    #[test]
    fn oklab_midpoint_is_not_muddy() {
        // Blue ↔ yellow through sRGB passes a desaturated grey; OKLab stays lighter and cleaner.
        let (blue, yellow) = (Rgb::hex(0x00_00_FF), Rgb::hex(0xFF_FF_00));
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
    }

    #[test]
    fn themes_are_named_uniquely() {
        let names = Theme::names();
        let mut dedup = names.clone();
        dedup.dedup();
        assert_eq!(names, dedup);
        assert!(Theme::by_name("NEBULA").is_some());
    }
}
