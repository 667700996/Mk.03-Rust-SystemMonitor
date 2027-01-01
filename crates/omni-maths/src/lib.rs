//! The numerical ground under omni.
//!
//! Everything here is `no_std`, needs nothing but `omni-core` and does the same on every machine, to the last bit. That is why
//! not even a sine comes from the platform: two machines that disagree in the last place soon tell two stories.

#![no_std]
#![forbid(unsafe_code)]

pub mod chance;
pub mod real;
pub mod space;
