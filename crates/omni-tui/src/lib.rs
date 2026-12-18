//! # omni
//!
//! The terminal front end of the omni system observatory, structured as The
//! Elm Architecture:
//!
//! * [`app`] — the [`Model`](app::Model), its messages and its pure reducer;
//! * [`ui`] — the view: layout, hand-written widgets, OKLab themes, SVG export;
//! * [`runtime`] — the event loop that connects input, the sampler thread and
//!   the terminal, executing the reducer's effects;
//! * [`headless`] — SVG export and recording analysis without a terminal.

#![forbid(unsafe_code)]

pub mod app;
pub mod cli;
pub mod headless;
pub mod runtime;
pub mod terminal;
pub mod ui;
