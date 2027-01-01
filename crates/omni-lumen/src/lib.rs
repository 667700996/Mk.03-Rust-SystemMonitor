//! Light for terminals.
//!
//! A scene is computed as light: numbers per pixel, linear, without a limit. [`cells`] then finds for every character
//! cell the glyph and the two colours that come closest to the pixels behind it.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod cells;
pub mod land;
pub mod light;
pub mod orrery;
