//! The best two groups of subpixels when every colour can be had. The proof is in the documentation of [`super`].

use super::{Cell, Family, Points, STEADY, vector};
use crate::light::{from_oklab, srgb};

const MOST: usize = 128; // ways to divide eight subpixels into two groups
const TOGETHER: usize = 8; // of which so many are looked at side by side

/// For every group of `n` subpixels, what its squared sum has to be multiplied by: `n / (k(n-k))`.
const fn weights(n: u32) -> [f32; MOST] {
    let mut out = [0.0; MOST];
    let mut group = 1;
    while group < 1 << (n - 1) {
        let k = (group as u32).count_ones();
        out[group] = n as f32 / (k * (n - k)) as f32;
        group += 1;
    }
    out
}

struct Weights<const N: usize>;

impl<const N: usize> Weights<N> {
    const ALL: [f32; MOST] = weights(N as u32);
}

/// The group that saves most of the squared error, and how much that is. It never has the last subpixel in it, for
/// that is the same as the other group with it.
fn best<const N: usize>(points: &Points<N>) -> (u8, f32) {
    // The groups among the first three subpixels, and one after the other those among the rest.
    let mut low = [[0.0; TOGETHER]; 3];
    for (low, off) in low.iter_mut().zip(&points.off) {
        for (bit, x) in off[..N - 1].iter().take(3).enumerate() {
            for (group, sum) in low.iter_mut().enumerate() {
                *sum += if group >> bit & 1 == 1 { *x } else { 0.0 };
            }
        }
    }
    let mut high = [[0.0; 3]; MOST / TOGETHER];
    let (mut most, mut at) = ([0.0; TOGETHER], [0; TOGETHER]);
    for block in 0..(1_usize << (N - 1)).div_ceil(TOGETHER) {
        if block > 0 {
            let (without, last) = (high[block & (block - 1)], 3 + block.trailing_zeros() as usize);
            for ((sum, without), off) in high[block].iter_mut().zip(without).zip(&points.off) {
                *sum = without + off[last];
            }
        }
        let mut gains = [0.0; TOGETHER];
        for (low, high) in low.iter().zip(&high[block]) {
            for (gain, low) in gains.iter_mut().zip(low) {
                *gain += (low + high) * (low + high);
            }
        }
        let weights = &Weights::<N>::ALL[block * TOGETHER..][..TOGETHER];
        for (((most, at), gain), weight) in most.iter_mut().zip(&mut at).zip(gains).zip(weights) {
            let gain = gain * weight;
            *at = if gain > *most { block as u32 } else { *at };
            *most = if gain > *most { gain } else { *most };
        }
    }
    let lane = (1..TOGETHER).fold(0, |best, lane| if most[lane] > most[best] { lane } else { best });
    (at[lane] as u8 * TOGETHER as u8 + lane as u8, most[lane])
}

/// The size of a group, never none or all, and its sum.
fn group<const N: usize>(points: &Points<N>, pattern: u8) -> (u32, [f32; 3]) {
    let mut sum = [0.0; 3];
    for (sum, off) in sum.iter_mut().zip(&points.off) {
        for (i, x) in off.iter().enumerate() {
            *sum += if pattern >> i & 1 == 1 { *x } else { 0.0 };
        }
    }
    (pattern.count_ones().clamp(1, N as u32 - 1), sum)
}

/// The cell for these subpixels, with the character it had `before` if that is nearly as good.
pub(super) fn cell<const N: usize>(points: &Points<N>, family: Family, before: Option<Cell>) -> Cell {
    let n = N as f32;
    let (mut pattern, most) = best(points);
    if let Some(held) = before.and_then(|cell| family.pattern(cell.glyph)) {
        let (k, sum) = group(points, held);
        let gain = sum.iter().map(|s| s * s).sum::<f32>() * n / (k as f32 * (n - k as f32));
        if f64::from(most - gain) <= STEADY * N as f64 {
            pattern = held;
        }
    }
    if family == Family::Braille && group(points, pattern).1[0] < 0.0 {
        pattern = !pattern;
    }
    let (k, sum) = group(points, pattern);
    let colour = |part: f32| srgb(from_oklab(points.mean + vector(sum) * f64::from(part)));
    family.paint(pattern, colour(1.0 / k as f32), colour(-1.0 / (n - k as f32)))
}
