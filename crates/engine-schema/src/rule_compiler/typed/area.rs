// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Area selection rule definitions.

use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaShape {
    #[default]
    Cylinder,
    Sphere,
    Square,
    /// Chebyshev distance between cells, independent of subcell offsets.
    GridSquare,
    Cone {
        cos_half_angle: i64,
    },
    Line {
        half_width: i64,
        /// Restrict the strip to the normal plane through the actual target.
        stop_at_target: bool,
    },
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaSort {
    #[default]
    Nearest,
    Farthest,
    LowestHp,
    DeterministicRandom,
    HighestPriority,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaLayer {
    #[default]
    Ground,
    Air,
    Subterranean,
}
/// How an area selects its physical surface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaSurfaceSource {
    #[default]
    Fixed,
    Contact,
    /// Highest active support below the *current* search origin.
    Support,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AreaSample {
    /// Weapon searches and directed shapes sample occupied cells.
    #[default]
    Auto,
    Occupied,
    Center,
    Anchor,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SearchAreaDef {
    /// Radius in Q32.32 cells.
    pub radius: i64,
    pub shape: AreaShape,
    pub sort_mode: AreaSort,
    pub max_targets: u16,
    pub layer: Option<AreaLayer>,
    pub surface_id: Option<u16>,
    pub surface_source: AreaSurfaceSource,
    pub sample: AreaSample,
    pub index_tag: Option<TagId>,
    pub target_filter: Option<FilterId>,
    pub priority_profile: Option<u32>,
}
impl Default for SearchAreaDef {
    fn default() -> Self {
        Self {
            radius: 0,
            shape: AreaShape::Cylinder,
            sort_mode: AreaSort::Nearest,
            max_targets: 1,
            layer: None,
            surface_id: None,
            surface_source: AreaSurfaceSource::Fixed,
            sample: AreaSample::Auto,
            index_tag: None,
            target_filter: None,
            priority_profile: None,
        }
    }
}
/// Authored additive weights, evaluated only for priority-ranked searches.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AreaPriorityDef {
    pub templates: Vec<(TemplateId, i32)>,
    pub tags: Vec<(TagId, i32)>,
}
