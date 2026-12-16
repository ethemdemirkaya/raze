//! Raze's Windows layer: everything that touches the registry, the filesystem layout,
//! services, scheduled tasks, package managers and privileges.
#![cfg(windows)]

pub mod adapters;
pub mod apps;
pub mod cleaners;
pub mod extensions;
pub mod fastsize;
pub mod hunter;
pub mod icons;
pub mod leftovers;
pub mod library;
pub mod ops;
pub mod orphans;
pub mod quarantine;
pub mod reg;
pub mod restore;
pub mod services;
pub mod settings;
pub mod startup;
pub mod sys;
pub mod tasks;
pub mod trace;
pub mod uninstall;
