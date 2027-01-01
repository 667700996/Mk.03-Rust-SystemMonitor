//! Light and colour: linear, OKLab, sRGB, and pictures made of them.
//!
//! A scene is computed in *linear* light, where two lamps add up. Whether two colours look alike is asked in *OKLab*
//! (B. Ottosson, 2020), where equal steps look equal: lightness in `x`, green to red in `y`, blue to yellow in `z`. A
//! terminal wants *sRGB*, three bytes. Between a scene and a screen stands the film: see [`tone`].
//!
//! ```
//! use omni_lumen::light::{from_srgb, srgb, tone};
//!
//! assert_eq!(srgb(from_srgb([18, 52, 86])), [18, 52, 86]);
//! assert_eq!(srgb(tone(from_srgb([255, 255, 255]) * 1e6)), [255, 255, 255], "the sun is white, not broken");
//! ```

use alloc::vec;
use alloc::vec::Vec;
use omni_core::math::clamp;
use omni_maths::real::cbrt;
use omni_maths::real::swift::{exp, sqrt};
use omni_maths::space::{Vec3, vec3};

/// Light: red, green and blue, linear, of any strength.
pub type Light = Vec3;

pub(crate) type Matrix = [[f64; 3]; 3];
/// From linear light to what the three kinds of cones receive.
const CONES: Matrix = [
    [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9],
    [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6],
    [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5],
];
/// From the cube roots of that to lightness and the two opponent colours.
const OPPONENTS: Matrix = [
    [0.210_454_255_3, 0.793_617_785_0, -0.004_072_046_8],
    [1.977_998_495_1, -2.428_592_205_0, 0.450_593_709_9],
    [0.025_904_037_1, 0.782_771_766_2, -0.808_675_766_0],
];
/// The way back from the opponent colours…
const FROM_OPPONENTS: Matrix = [
    [1.0, 0.396_337_777_4, 0.215_803_757_3],
    [1.0, -0.105_561_345_8, -0.063_854_172_8],
    [1.0, -0.089_484_177_5, -1.291_485_548_0],
];
/// …and from the cones.
const FROM_CONES: Matrix = [
    [4.076_741_662_1, -3.307_711_591_3, 0.230_969_929_2],
    [-1.268_438_004_6, 2.609_757_401_1, -0.341_319_396_5],
    [-0.004_196_086_3, -0.703_418_614_7, 1.707_614_701_0],
];

pub(crate) fn through(matrix: &Matrix, v: Vec3) -> Vec3 {
    let row = |[a, b, c]: &[f64; 3]| a * v.x + b * v.y + c * v.z;
    vec3(row(&matrix[0]), row(&matrix[1]), row(&matrix[2]))
}

/// Linear light in OKLab.
pub fn oklab(light: Light) -> Vec3 {
    through(&OPPONENTS, through(&CONES, light).map(cbrt))
}

/// The light that looks like a colour in OKLab. It may be one that no screen has, with a channel below 0 or above 1.
pub fn from_oklab(lab: Vec3) -> Light {
    through(&FROM_CONES, through(&FROM_OPPONENTS, lab).map(|c| c * c * c))
}

/// How a small change of light changes a colour in OKLab: the derivative of [`oklab`] at that colour. In the dark,
/// where it grows beyond all bounds, it is held at that of a tenth of the lightness of white.
pub(crate) fn slope(lab: Vec3) -> Matrix {
    let Vec3 { x, y, z } = through(&FROM_OPPONENTS, lab).map(|root| 1.0 / (3.0 * root.max(0.1) * root.max(0.1)));
    let cones = [x, y, z];
    OPPONENTS.map(|row| core::array::from_fn(|c| (0..3).map(|k| row[k] * cones[k] * CONES[k][c]).sum()))
}

/// The same light with a more vivid colour: what is pale gains the most, by up to `more` in OKLab, and grey stays grey.
/// For a palette in which there is nothing between grey and vivid.
pub fn vivid(light: Light, more: f64) -> Light {
    const PALE: f64 = 0.02;
    let lab = oklab(light);
    let chroma = sqrt(lab.y * lab.y + lab.z * lab.z);
    if chroma < 1e-6 {
        return light;
    }
    let gain = 1.0 + more * (1.0 - exp(-chroma / PALE)) / chroma;
    into_gamut(vec3(lab.x, lab.y * gain, lab.z * gain))
}

/// The same light with less colour the darker it is: with none up to the first of two lightnesses in OKLab, and with all of
/// it from the second one on. For a palette that has many dark greys and hardly any dark colours.
pub fn sober(light: Light, [none, all]: [f64; 2]) -> Light {
    let lab = oklab(light);
    let part = clamp((lab.x - none) / (all - none), 0.0, 1.0);
    let part = part * part * (3.0 - 2.0 * part);
    from_oklab(vec3(lab.x, lab.y * part, lab.z * part))
}

/// The light of a colour in OKLab, or if no screen has it, of the most colourful one as light and of the same hue.
pub fn into_gamut(lab: Vec3) -> Light {
    const SLACK: f64 = 1e-6;
    let shown = |light: Light| [light.x, light.y, light.z].iter().all(|c| (-SLACK..=1.0 + SLACK).contains(c));
    let paler = |part: f64| from_oklab(vec3(clamp(lab.x, 0.0, 1.0), lab.y * part, lab.z * part));
    let mut light = from_oklab(lab);
    if !shown(light) {
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..16 {
            let middle = f64::midpoint(low, high);
            if shown(paler(middle)) { low = middle } else { high = middle }
        }
        light = paler(low);
    }
    light.map(|c| clamp(c, 0.0, 1.0))
}

const fn narrow(matrix: &Matrix) -> [[f32; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    let mut i = 0;
    while i < 9 {
        out[i / 3][i % 3] = matrix[i / 3][i % 3] as f32;
        i += 1;
    }
    out
}

/// The cube root of a number from 1e-30 to 1: a third of the exponent as a guess, and two steps of Halley's method, each
/// of which triples the number of right digits. There is no branch in it, so a compiler can do many at once.
#[inline]
fn cube_root(x: f32) -> f32 {
    let mut y = f32::from_bits(x.to_bits() / 3 + 0x2A51_19F2);
    for _ in 0..2 {
        let cube = y * y * y;
        y *= (cube + 2.0 * x) / (2.0 * cube + x);
    }
    y
}

/// [`oklab`] for many colours at once and in place, each channel in a slice of its own, for light from 0 to 1.
pub(crate) fn oklab_lanes([r, g, b]: [&mut [f32]; 3]) {
    const TO_CONES: [[f32; 3]; 3] = narrow(&CONES);
    const TO_LAB: [[f32; 3]; 3] = narrow(&OPPONENTS);
    for ((r, g), b) in r.iter_mut().zip(g).zip(b) {
        let [l, m, s] = TO_CONES.map(|[x, y, z]| cube_root((x * *r + y * *g + z * *b).max(1e-30)));
        [*r, *g, *b] = TO_LAB.map(|[x, y, z]| x * l + y * m + z * s);
    }
}

/// The linear light of an sRGB level from 0 to 1. The curve asks for a power of 2.4: a square, times the fifth root of
/// that square, which Newton's method finds from above. So the compiler can fill the tables.
const fn linear(level: f64) -> f64 {
    if level <= 0.040_45 {
        return level / 12.92;
    }
    let base = (level + 0.055) / 1.055;
    let square = base * base;
    let (mut root, mut step) = (1.0, 0);
    while step < 24 {
        root = 0.8 * root + 0.2 * square / (root * root * root * root);
        step += 1;
    }
    square * root
}

/// The light of a level that lies `shift` steps above each byte.
const fn levels(shift: f64) -> [f64; 256] {
    let mut out = [0.0; 256];
    let mut byte = 0;
    while byte < 256 {
        out[byte] = linear((byte as f64 + shift) / 255.0);
        byte += 1;
    }
    out
}

/// The light of every byte…
const SHOWN: [f64; 256] = levels(0.0);
/// …and where the next byte becomes the closer one.
const EDGES: [f64; 256] = levels(0.5);
const OCTAVES: u64 = 13; // below 2 to the minus this everything is black
const FINE: u32 = 7; // each has 2 to this parts: so many that none has more than one edge in it
const FLOOR: u64 = (1023 - OCTAVES) << FINE;
/// The byte that belongs to the darkest light of every part, up to white.
const STARTS: [u8; (OCTAVES << FINE) as usize + 1] = {
    let mut out = [0; (OCTAVES << FINE) as usize + 1];
    let mut part = 1;
    while part < out.len() {
        let light = f64::from_bits((FLOOR + part as u64) << (52 - FINE));
        let before = out[part - 1];
        out[part] = before + (EDGES[before as usize] <= light) as u8;
        assert!(EDGES[out[part] as usize] > light, "two edges in one part");
        part += 1;
    }
    out
};

/// The byte whose light is closest on the scale of sRGB: the first bits of the number lead to it or to the one before.
fn byte(light: f64) -> u8 {
    let light = clamp(light, 0.0, 1.0);
    let start = STARTS[(light.to_bits() >> (52 - FINE)).saturating_sub(FLOOR) as usize];
    start + u8::from(EDGES[usize::from(start)] <= light)
}

/// Three bytes for a screen. What it cannot show is cut off.
pub fn srgb(light: Light) -> [u8; 3] {
    [light.x, light.y, light.z].map(byte)
}

/// The light that three bytes stand for.
pub fn from_srgb([r, g, b]: [u8; 3]) -> Light {
    vec3(SHOWN[usize::from(r)], SHOWN[usize::from(g)], SHOWN[usize::from(b)])
}

/// How film answers to light: K. Narkowicz's fit to the reference curve of the Academy (*ACES Filmic Tone Mapping
/// Curve*, 2016). It reaches 1 at about 7.3.
fn film(x: f64) -> f64 {
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).min(1.0)
}

/// Light without a limit, made to fit a screen, in the same hue.
///
/// The curve of film is applied to the strongest channel, and the others keep their proportion to it. The more light it
/// swallows the closer the colour moves to white, on the straight line in OKLab, along which the hue stays; how fast is
/// taken from the Khronos neutral tone mapper (2024).
pub fn tone(light: Light) -> Light {
    const BLEACH: f64 = 0.15;
    let light = light.map(|c| clamp(c, 0.0, 1e9));
    let peak = light.x.max(light.y).max(light.z);
    if peak == 0.0 {
        return Light::ZERO;
    }
    let shown = film(peak);
    let even = light * (shown / peak);
    if peak <= shown {
        return even;
    }
    into_gamut(vec3(1.0, 0.0, 0.0).towards(oklab(even), 1.0 / (1.0 + BLEACH * (peak - shown))))
}

/// A picture of light, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Pixels in a row.
    pub width: usize,
    /// All pixels; as many rows as they fill.
    pub pixels: Vec<Light>,
}

impl Picture {
    /// A dark one.
    #[must_use]
    pub fn dark(width: usize, height: usize) -> Self {
        Self { width, pixels: vec![Light::ZERO; width * height] }
    }

    /// Rows.
    pub fn height(&self) -> usize {
        if self.width == 0 { 0 } else { self.pixels.len() / self.width }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sober_colour_keeps_its_lightness_and_loses_its_hue_in_the_dark() {
        let chroma = |lab: Vec3| vec3(0.0, lab.y, lab.z).length();
        for (lightness, part) in [(0.2, 0.0), (0.4, 0.5), (0.7, 1.0)] {
            let orange = vec3(lightness, 0.05, 0.06);
            let lab = oklab(sober(from_oklab(orange), [0.3, 0.5]));
            assert!((lab.x - lightness).abs() < 1e-6, "{lightness} became {}", lab.x);
            assert!((chroma(lab) / chroma(orange) - part).abs() < 1e-4, "{lightness}: {lab:?}");
        }
    }
}
