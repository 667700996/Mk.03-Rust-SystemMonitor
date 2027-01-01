//! A landscape made of time, traced by light.
//!
//! Along x runs the time inside a stretch, along z stand the stretches one behind the other, and the value is the
//! height: a week of load becomes seven ridges with their valleys. A [`field::Field`] is that land, a [`sky::Sky`] the
//! air over it, [`horizon`] what the one leaves of the other, a [`camera::Camera`] the eye, and a [`trace::Scene`]
//! turns them into light, row by row.

pub mod camera;
pub mod field;
pub mod ground;
pub mod horizon;
pub mod sky;
pub mod trace;
