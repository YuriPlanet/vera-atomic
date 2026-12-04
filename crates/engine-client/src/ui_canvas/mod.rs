// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! INI-authored in-match presentation, independent of simulation ownership.
pub mod assets;
pub mod budget;
mod config;
mod context;
pub mod layout;
mod model;

pub use model::*;
