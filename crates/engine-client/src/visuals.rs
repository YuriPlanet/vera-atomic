// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned, data-driven appearance definitions and bounded asset caches.

mod assets;
mod config;
pub mod voxel;

pub use assets::{AssetLimits, ResolvedVisual, VisualAssets};
pub use config::{
    FrameLayout, Remap, VisualConfig, VisualDef, VisualKind, VisualLayer, VisualPose,
};

use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisualError {
    pub source: String,
    pub section: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for VisualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{} [{}]: {}",
            self.source, self.line, self.section, self.message
        )
    }
}
impl Error for VisualError {}

#[cfg(test)]
mod tests;
