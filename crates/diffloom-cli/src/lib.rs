#![forbid(unsafe_code)]

//! Diffloom: modern, compatibility-first diff, approximate match, and fuzzy patch engine.
//!
//! This crate re-exports the full [`diffloom_core`] library API and ships the
//! `diffloom` command-line binary.

pub use diffloom_core::*;
