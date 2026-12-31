//! # omni-collect
//!
//! Everything between the operating system and the UI:
//!
//! * [`model`] — the [`Snapshot`] data model, quantised at a fixed resolution
//!   so recordings round-trip *exactly*;
//! * [`Source`] — one trait, three implementations: [`LiveSource`]
//!   (`sysinfo`), [`SyntheticSource`] (a deterministic fictional workstation)
//!   and [`ReplaySource`] (a `.omni` recording at its original cadence);
//! * [`Sampler`] — a paced, backpressured, deadlock-free sampler thread;
//! * [`recording`] — the checksummed, delta-encoded `.omni` session codec;
//! * [`signal`] — PID-reuse-safe process termination;
//! * [`fleet`] — other machines, asked over any pipe that leads to an `omni --pipe`;
//! * [`hold`] — pausing processes for a moment, with a dead man's switch.

#![forbid(unsafe_code)]

pub mod fleet;
pub mod hold;
pub mod learned;
pub mod live;
pub mod model;
pub mod recording;
pub mod replay;
pub mod sampler;
pub mod signal;
pub mod source;
pub mod synthetic;

pub use fleet::{Fleet, Machine, News};
pub use hold::HoldError;
pub use live::LiveSource;
pub use model::{HostInfo, ProcState, ProcessKey, ProcessSample, Snapshot};
pub use recording::{RecordingReader, RecordingWriter};
pub use replay::ReplaySource;
pub use sampler::{RecordingStats, Sampler, SamplerEvent};
pub use source::{Source, SourceKind};
pub use synthetic::SyntheticSource;
