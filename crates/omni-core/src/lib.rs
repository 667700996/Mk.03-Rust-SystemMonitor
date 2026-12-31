//! # omni-core
//!
//! The dependency-free, `#![no_std]` algorithmic heart of **omni**.
//!
//! Everything in this crate is a *streaming* algorithm: it observes one value
//! at a time, runs in O(1) (amortised) time per observation and keeps a
//! bounded amount of memory, no matter how long the observatory runs. None of
//! it knows about terminals, operating systems or threads, which is what makes
//! every piece independently testable, benchmarkable and property-checked.
//!
//! | Module        | What it provides                                                     |
//! |---------------|----------------------------------------------------------------------|
//! | [`ring`]      | A fixed-capacity circular buffer with exact-size, double-ended iteration |
//! | [`window`]    | Sliding-window minimum / maximum in amortised O(1) (monotonic deque)  |
//! | [`pyramid`]   | A stream at every scale at once: all of it, in logarithmic memory      |
//! | [`chapters`]  | The best division of a stream into stretches, and which cuts are certain |
//! | [`mine`]      | What a law that nobody wrote needs: two groups, waits, luck, room |
//! | [`stats`]     | Welford's online moments (with Chan's parallel merge) and EWMA/EWMV    |
//! | [`quantile`]  | The P² algorithm: percentiles in O(1) memory, without storing samples |
//! | [`anomaly`]   | An adaptive z-score spike detector with warm-up and refractory period |
//! | [`align`]     | The cheapest pairing of two series, in linear memory (DTW + Hirschberg) |
//! | [`analog`]    | Exact nearest-neighbour search over a series' own past, O(1) per lag   |
//! | [`rhythm`]    | The period of a series that repeats itself, exact, O(1) per lag       |
//! | [`fuzzy`]     | An fzy-style optimal fuzzy matcher with match positions for highlighting |
//! | [`braille`]   | A 2×4 sub-cell Braille rasteriser with Bresenham lines and area fills  |
//! | [`law`]       | Statements about time (metric temporal logic), judged on a stream      |
//! | [`clock`]     | Between which two values the difference of two clocks lies, for certain  |
//! | [`accord`]    | The correlation of two series at every shift in time at once: agreement, or luck? |
//! | [`atlas`]     | Points in a frame, near what they are tied to, never made worse by a step |
//! | [`lull`]      | When to run a job that can wait: exact plans from a chain of load levels  |
//! | [`trial`]     | Exact judgement of paired, randomised trials with many outcomes        |
//! | [`codec`]     | LEB128 varints and zig-zag coding for the session recording format    |
//! | [`entropy`]   | An arithmetic coder whose probabilities are learnt from what it codes   |
//! | [`rng`]       | PCG32 and fractal value noise for deterministic synthetic workloads    |
//! | [`fmt`]       | Allocation-free human readable byte sizes, rates and durations        |
//! | [`math`]      | The handful of float routines `core` does not provide                 |
//!
//! The crate forbids `unsafe` code and never panics on untrusted input: all
//! decoders return [`codec::DecodeError`] instead.

#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod accord;
pub mod align;
pub mod analog;
pub mod anomaly;
pub mod atlas;
pub mod braille;
pub mod chapters;
pub mod clock;
pub mod codec;
pub mod entropy;
pub mod fmt;
pub mod forecast;
pub mod fuzzy;
pub mod law;
pub mod lull;
pub mod math;
pub mod mine;
pub mod pyramid;
pub mod quantile;
pub mod rhythm;
pub mod ring;
pub mod rng;
pub mod stats;
pub mod trial;
pub mod window;

pub use analog::{AnalogSearch, Twin};
pub use anomaly::{Anomaly, SpikeDetector};
pub use braille::BrailleCanvas;
pub use forecast::Forecaster;
pub use fuzzy::FuzzyMatcher;
pub use law::Law;
pub use pyramid::Pyramid;
pub use quantile::P2Quantile;
pub use rhythm::Rhythm;
pub use ring::Ring;
pub use rng::Pcg32;
pub use stats::{EwmStats, Ewma, Welford};
pub use window::{SlidingMax, SlidingMin};
