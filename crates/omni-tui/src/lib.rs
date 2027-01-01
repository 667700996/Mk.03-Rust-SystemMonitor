//! # omni
//!
//! The terminal front end of the omni system observatory, structured as The
//! Elm Architecture:
//!
//! * [`app`] — the [`Model`](app::Model), its messages and its pure reducer;
//! * [`ui`] — the view: layout, hand-written widgets, OKLab themes, SVG export;
//! * [`runtime`] — the event loop that connects input, the sampler thread and
//!   the terminal, executing the reducer's effects;
//! * [`signals`] — termination signals as messages for that loop;
//! * [`headless`] — SVG export and recording analysis without a terminal;
//! * [`backtest`] — forecasts scored against a recording;
//! * [`cli`] and [`verbs`] — the command line, in flags and in words;
//! * [`job`], [`attend`] and [`rehearsal`] — a command that is run in the lulls of the machine: the process, the way to
//!   look after it without a screen, and what would have come of it on a recording.

#![forbid(unsafe_code)]

pub mod app;
pub mod attend;
pub mod backtest;
pub mod cli;
pub mod headless;
pub mod job;
pub mod rehearsal;
pub mod runtime;
pub mod signals;
pub mod terminal;
pub mod ui;
pub mod verbs;
