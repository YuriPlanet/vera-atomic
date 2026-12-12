// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned, data-driven appearance definitions and bounded asset caches.

mod assets;
mod building_depth;
mod config;
#[cfg(feature = "window")]
pub(crate) use config::VehicleMotionConfig;
#[cfg(feature = "window")]
pub(crate) use config::animations::{Mode as AnimationMode, Trigger as AnimationTrigger};
#[cfg(feature = "window")]
pub(crate) use config::beam::{BeamKind, BeamStyle};
#[cfg(feature = "window")]
pub(crate) use config::building::Playback;
pub mod voxel;

pub use crate::ini::IniError as VisualError;
pub use assets::{AssetLimits, FogMask, ResolvedVisual, VisualAssets, VoxelOverrides};
#[cfg(feature = "window")]
pub(crate) use config::Pips;
pub use config::{
    CloakFade, CursorState, DebrisStyle, EmitterMode, EmitterStyle, FlashPulse, FlashStyle,
    FogVisual, FrameLayout, Illumination, InfantrySequence, LightStyle, OffsetFacing, OverlayArt,
    ParticleStyle, RallyStyle, Recoil, Remap, SmudgeStyle, StateTint, TerrainAnimation, TrailStyle,
    VisualConfig, VisualDef, VisualKind, VisualLayer, VisualPose,
};

#[cfg(test)]
mod extended_tests;
#[cfg(test)]
mod tests;
