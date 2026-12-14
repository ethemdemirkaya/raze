//! Raze core: everything that does not need to touch Win32 directly.
//!
//! The Windows crate (`raze-win`) feeds facts in (installed apps, filesystem and
//! registry observations); this crate decides what those facts mean: which
//! leftovers belong to an app and how confident we are, what changed between two
//! snapshots, what an operation will do before it does it, and how to record it.

pub mod dedupe;
pub mod error;
pub mod journal;
pub mod leftover;
pub mod model;
pub mod report;
pub mod scan;
pub mod scoring;
pub mod shred;
pub mod snapshot;
pub mod startup;
pub mod text;

pub use error::{Error, Result};
