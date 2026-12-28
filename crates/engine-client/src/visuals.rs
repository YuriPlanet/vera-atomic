// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned, data-driven appearance definitions and bounded asset caches.

mod assets;
#[cfg(all(test, feature = "window"))]
pub(crate) mod audit;
mod building_depth;
mod config;
#[cfg(feature = "window")]
pub(crate) use config::alpha::{Mask as AlphaMask, Projection as LightProjection};
#[cfg(feature = "window")]
pub(crate) use config::animations::{
    Clip as AnimationClip, Mode as AnimationMode, Trigger as AnimationTrigger,
};
#[cfg(feature = "window")]
pub(crate) use config::beam::{BeamKind, BeamStyle, ChargeArc};
#[cfg(feature = "window")]
pub(crate) use config::building::{ActivitySource, Audience, Placement, Playback};
#[cfg(feature = "window")]
pub(crate) use config::deck;
#[cfg(feature = "window")]
pub(crate) use config::emitter::ParticleMotion;
#[cfg(feature = "window")]
pub(crate) use config::environment::{Glint, Styles as SurfaceStyles, Twinkle};
#[cfg(feature = "window")]
pub(crate) use config::{VehicleMotionConfig, VisibleSeat, Wake};

#[cfg(feature = "window")]
pub(crate) use config::fragments::{
    Image as FragmentImage, Landing as FragmentLanding, Motion as FragmentMotion,
    Part as FragmentArt, Spread as FragmentSpread, Voxel as FragmentVoxel,
};
pub mod voxel;

pub use crate::ini::IniError as VisualError;
pub use assets::{AssetLimits, FogMask, ResolvedVisual, VisualAssets, VoxelOverrides};
pub use config::{
    CloakFade, CursorState, DebrisStyle, EmitterMode, EmitterStyle, FlashPulse, FlashStyle,
    FogVisual, FrameLayout, Illumination, ImpactStyle, InfantrySequence, LightShape, LightStyle,
    OffsetFacing, OverlayArt, ParticleStyle, RallyStyle, Recoil, Remap, Rock, Shake, SmudgeStyle,
    StateTint, TerrainAnimation, TrailStyle, VisualConfig, VisualDef, VisualKind, VisualLayer,
    VisualPose,
};
#[cfg(feature = "window")]
pub(crate) use config::{HealthBar, PipSource, Pips, TacticalStyle};

#[cfg(test)]
mod extended_tests;
#[cfg(test)]
mod tests;
