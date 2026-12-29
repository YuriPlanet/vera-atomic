// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Camera,
    geometry::{Geometry, Vertex, marker_opacity},
    project, select,
    sprite::{SpriteInstance, SpriteScene, pick},
    terrain::TerrainIndex,
    visuals::{AssetLimits, VisualAssets, VisualConfig, VisualError, VisualPose},
};
use engine_assets::ArchiveSource;
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind, Point},
};

mod animation;
mod animation_pool;
mod beam;
mod blueprint_preview;
#[cfg(test)]
mod blueprint_preview_tests;
mod building;
#[cfg(test)]
mod building_event_tests;
#[cfg(test)]
mod building_tests;
#[cfg(test)]
mod capture;
mod cloak;
mod connectivity;
mod cue_effects;
mod depth_bias;
mod depth_support;
mod effects;
mod emitters;
mod environment;
mod extended;
mod flash;
mod fog_memory;
mod gauges;
mod ground_pose;
mod illumination;
mod impact;
mod infantry;
mod light_stamps;
mod map_overlays;
mod markers;
#[cfg(test)]
mod mixed_tests;
mod observe;
pub(in crate::window) use observe::center_delta;
#[cfg(test)]
mod firing_tests;
#[cfg(test)]
mod parity_tests;
mod particles;
mod phase;
mod pointer;
mod reaction;
#[cfg(test)]
mod retail_shadow_assets_tests;
#[cfg(test)]
mod retail_wall_tests;
#[cfg(test)]
mod runtime_selection_tests;
#[cfg(test)]
pub(crate) mod runtime_tests;
#[cfg(test)]
mod scale_capture;
mod scene_update;
mod shade;
mod shadow;
mod sinking;
#[cfg(test)]
mod skirmish_capture;
#[cfg(test)]
mod skirmish_tests;
mod smudge_art;
mod state_tints;
mod strips;
mod subframe;
#[cfg(test)]
mod tactical_tests;
mod transient;
mod vehicle_motion;
mod voxel_pose;
mod wake;
#[cfg(test)]
pub use effects::append_effects;
pub use effects::append_effects_interpolated;
use effects::{Effect, Shape, Smudges};
pub(crate) use fog_memory::RememberedBuilding;
#[cfg(test)]
pub use gauges::append_meters;
pub(in crate::window) use gauges::append_meters_excluding;
pub use gauges::meter_colors;
pub(super) use illumination::SceneLighting;

const MAX_ACTIVE_EFFECTS: usize = 2_048;
const Q32: f64 = 4_294_967_296.0;

#[derive(Default)]
pub struct SceneVisuals {
    #[cfg(test)]
    audit: Option<crate::visuals::audit::Recorder>,
    connections: connectivity::Index,
    assets: Option<(VisualConfig, VisualAssets)>,
    strips: strips::Strips,
    pointer: Option<(crate::visuals::CursorState, std::time::Instant)>,
    bounds: Option<CellBounds>,
    markers: markers::MarkerFrames,
    map_overlays: std::sync::Arc<[engine_map::retail::OverlayRecord]>,
    map_overlay_cache: Option<map_overlays::Cache>,
    resource_art: scene_update::ResourceArt,
    overlay_history: Option<map_overlays::History>,
    pub sprites: SpriteScene,
    pub hidden_entities: BTreeSet<Handle>,
    pub authored_sprites: usize,
    flashes: flash::Flashes,
    animation: animation::Animation,
    voxel_tracker: voxel_pose::VoxelTracker,
    ground_poses: ground_pose::GroundPoses,
    depth_support: depth_support::Cache,
    animation_pool: animation_pool::Pool,
    building: building::Slots,
    cloak: cloak::CloakFades,
    state_tints: state_tints::StateTints,
    target_marks: state_tints::TargetMarks,
    fog_memory: fog_memory::Memory,
    environment: environment::Environment,
    debris: extended::Debris,
    body_samples: Vec<subframe::Sample>,
    air_shadow_samples: Vec<subframe::AirShadow>,
    infantry_water: Option<infantry::WaterIndex>,
    marker_samples: Vec<(usize, usize)>,
    effects: Vec<Effect>,
    last_effect_observation: Option<(Option<u32>, u64)>,
    observed_cues: std::collections::HashSet<(u64, u32)>,
    impact: impact::Impacts,
    emitters: emitters::Emitters,
    frame_beams: Vec<(beam::Segment, crate::visuals::BeamStyle, u64)>,
    smudges: Smudges,
    sinking: sinking::Sinking,
    wake: wake::Wakes,
}

/// Use the same shortest turn and straight drive for both handoffs.
/// A quarter of the interval is available for alignment at each end.
fn transfer_phase(from: [i64; 3], to: [i64; 3], start: u16, end: u16, phase: f32) -> (f32, u16) {
    let heading = animation::heading([from[0], from[1]], [to[0], to[1]]).unwrap_or(end);
    let turn = |a: u16, b: u16, t: f32| {
        a.wrapping_add(
            (f32::from(b.wrapping_sub(a) as i16) * t.clamp(0., 1.)).round() as i32 as u16,
        )
    };
    let yaw = if phase < 0.5 {
        turn(start, heading, phase * 4.)
    } else {
        turn(heading, end, phase * 4. - 3.)
    };
    ((phase * 2. - 0.5).clamp(0., 1.), yaw)
}

pub(in crate::window) fn world(point: Point) -> [f32; 3] {
    [point.x, point.y, point.z].map(|part| (part as f64 / Q32) as f32)
}

#[cfg(test)]
pub fn select_visible(
    camera: &Camera,
    terrain: &TerrainIndex,
    entities: &[Entity],
    sprites: &SpriteScene,
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let empty = BTreeSet::new();
    select_visible_excluding(camera, terrain, entities, sprites, &empty, start, end)
}

pub fn select_visible_excluding(
    camera: &Camera,
    terrain: &TerrainIndex,
    entities: &[Entity],
    sprites: &SpriteScene,
    hidden: &BTreeSet<Handle>,
    start: [f32; 2],
    end: [f32; 2],
) -> BTreeSet<Handle> {
    let click = (start[0] - end[0]).hypot(start[1] - end[1]) < 5.0;
    if !click || sprites.instances.is_empty() {
        let mut selected = select(camera, entities, start, end);
        if !sprites.instances.is_empty() {
            let allowed = selectable_sprites(sprites);
            selected.retain(|handle| allowed.contains(handle));
        }
        if !hidden.is_empty() {
            selected.retain(|handle| !hidden.contains(handle));
        }
        return selected;
    }
    pick(camera, terrain, sprites, end)
        .into_iter()
        .filter(|handle| !hidden.contains(handle))
        .collect()
}

pub fn selectable_sprites(sprites: &SpriteScene) -> BTreeSet<Handle> {
    sprites
        .instances
        .iter()
        .filter(|item| item.primary && item.pickable && !item.pick_through)
        .map(|item| item.entity)
        .collect()
}

impl SceneVisuals {
    #[cfg(test)]
    pub fn update(
        &mut self,
        frame: &RenderFramePacket,
        cues: &[Cue],
        visual_alpha: &[Option<i64>],
    ) -> Result<usize, VisualError> {
        self.update_with_terrain(frame, cues, visual_alpha, None, None)
    }

    pub fn hidden_entities(&self) -> &BTreeSet<Handle> {
        &self.hidden_entities
    }

    pub(super) fn camera_impacts(
        &self,
    ) -> impl Iterator<Item = (Point, crate::visuals::Shake, u32)> + '_ {
        self.impact.feedback.shakes()
    }
    pub(super) fn impact_lights(
        &self,
        frame: &RenderFramePacket,
    ) -> Vec<((u64, u32), crate::lighting::PointLight)> {
        self.impact.lights(frame)
    }

    pub(super) fn append_impact_flash(
        &self,
        geometry: &mut Geometry<'_>,
        camera: &Camera,
        tactical: [f32; 4],
        frame: &RenderFramePacket,
    ) {
        self.impact.append_flash(geometry, camera, tactical, frame);
    }

    pub(super) fn append_trails(&self, geometry: &mut Geometry<'_>, frame: u64) {
        self.impact.append_trails(geometry, frame);
    }

    pub(super) fn set_animation_rate(&mut self, tps: u32) {
        use crate::presentation::timing::{RATES, UNLIMITED};
        let rate = if tps == UNLIMITED {
            Some(RATES.len() - 1)
        } else {
            RATES.iter().position(|&v| v == tps)
        };
        self.apply_animation_rate(rate);
    }

    fn apply_animation_rate(&mut self, rate: Option<usize>) {
        if self.building.rate != rate {
            self.resource_art = Default::default();
            if let Some((cfg, _)) = &mut self.assets {
                let now = self.last_effect_observation.map_or(0, |(_, frame)| frame);
                self.building.retime(cfg, now, rate);
                self.animation_pool.retime(cfg, now, rate);
                self.debris.retime(cfg, now, rate);
                for clip in &mut cfg.animations.clips {
                    clip.set_rate(rate);
                }
                self.debris.refresh_landing_durations(cfg);
            }
            self.building.rate = rate;
        }
    }
    pub fn new(bounds: Option<CellBounds>) -> Self {
        Self {
            bounds,
            ..Self::default()
        }
    }

    pub fn load(
        config: VisualConfig,
        source: &impl ArchiveSource,
        bounds: Option<CellBounds>,
    ) -> Result<Self, VisualError> {
        let mut limits = AssetLimits::default();
        // Six retail profiles share one pool. Their distinct file names account
        // for about 163 MiB before SHP deduplication. Keep decode limits fixed.
        if !config.regions.is_empty() {
            limits.max_source_bytes = 192 * 1024 * 1024;
        }
        let assets = VisualAssets::load(&config, source, limits)?;
        Ok(Self {
            strips: strips::Strips::load(&config, &assets),
            assets: Some((config, assets)),
            ..Self::new(bounds)
        })
    }

    #[cfg(test)]
    fn effects(&self) -> &[Effect] {
        &self.effects
    }

    pub fn set_map_overlays(
        &mut self,
        records: std::sync::Arc<[engine_map::retail::OverlayRecord]>,
    ) {
        self.map_overlays = records;
        self.map_overlay_cache = None;
        self.overlay_history = None;
    }
    pub fn config(&self) -> Option<&VisualConfig> {
        self.assets.as_ref().map(|(config, _)| config)
    }

    pub fn shroud_mask(&self) -> Option<&std::sync::Arc<crate::visuals::FogMask>> {
        self.assets
            .as_ref()
            .and_then(|(_, assets)| assets.shroud_mask())
    }

    pub fn fog_mask(&self) -> Option<&std::sync::Arc<crate::visuals::FogMask>> {
        self.assets
            .as_ref()
            .and_then(|(_, assets)| assets.fog_mask())
    }

    pub(super) fn take_animation_audio(
        &mut self,
        audio: Option<&crate::presentation::audio::AudioConfig>,
        frame: u64,
    ) -> Vec<engine_render_proto::fx::AudioTrigger> {
        self.animation_pool
            .take_sounds()
            .into_iter()
            .filter_map(|event| {
                audio?.trigger_animation(
                    &event.name,
                    event.start,
                    event.frame.max(frame),
                    event.sequence,
                    event.position,
                )
            })
            .collect()
    }

    pub fn copy_map_overlays(&mut self, previous: &Self) {
        self.set_map_overlays(previous.map_overlays.clone());
    }

    pub fn copy_transients(&mut self, previous: &Self) {
        self.animation.copy_transients(&previous.animation);
        self.voxel_tracker.clone_from(&previous.voxel_tracker);
        self.ground_poses.clone_from(&previous.ground_poses);
        self.apply_animation_rate(previous.building.rate);
        self.building =
            building::Slots::compatible(&previous.building, previous.config(), self.config());
        let same_clips = self
            .config()
            .zip(previous.config())
            .is_some_and(|(a, b)| a.animations == b.animations);
        if same_clips {
            self.animation_pool.copy_from(&previous.animation_pool);
        }
        self.debris.copy_transients(&previous.debris, same_clips);
        self.cloak.clone_from(&previous.cloak);
        self.state_tints.clone_from(&previous.state_tints);
        self.effects.clone_from(&previous.effects);
        if !same_clips {
            self.effects.retain(|e| {
                !matches!(
                    e.shape,
                    Shape::Particle {
                        motion: Some(_),
                        ..
                    }
                )
            });
        }
        self.last_effect_observation = previous.last_effect_observation;
        if std::sync::Arc::ptr_eq(&self.map_overlays, &previous.map_overlays) {
            self.overlay_history = previous
                .map_overlay_cache
                .as_ref()
                .map(map_overlays::Cache::history);
        }
        self.observed_cues.clone_from(&previous.observed_cues);
        self.emitters = emitters::Emitters::compatible(&previous.emitters, self.config());
        self.smudges.copy_from(
            &previous.smudges,
            self.assets.as_ref().map(|(config, _)| config),
        );
        self.sinking.copy_from(&previous.sinking);
        self.wake.clone_from(&previous.wake);
    }

    pub fn observe_cloak(&mut self, frame: &RenderFramePacket, host: &crate::session::SessionHost) {
        self.cloak
            .observe(frame, self.assets.as_ref().map(|(config, _)| config), host);
        self.fog_memory
            .apply_observed_tints(frame.frame, &self.state_tints);
    }

    pub fn apply_cloak(&self, sprites: &mut SpriteScene, frame: u64, alpha: f32) {
        self.cloak.apply(sprites, frame, alpha);
        self.state_tints.apply(sprites);
        if let Some(config) = self.config() {
            self.target_marks.apply(config, sprites, frame);
        }
        self.fog_memory.apply_tints(sprites);
    }

    pub(crate) fn remembered_buildings(&self) -> impl Iterator<Item = &RememberedBuilding> {
        self.fog_memory.buildings()
    }
}

/// A short-lived visual-only confirmation around an entity selected as a target.
/// Duration and successful-command detection are owned by the window.
pub fn append_target_indicator(geometry: &mut Geometry, frame: &RenderFramePacket, handle: Handle) {
    let Some(entity) = frame.entities.iter().find(|entity| entity.handle == handle) else {
        return;
    };
    let position = world(Point {
        x: entity.x,
        y: entity.y,
        z: entity.z,
    });
    let p = project(position[0], position[1], position[2]);
    let points = [
        [p[0], p[1] - 12.0],
        [p[0] + 19.0, p[1]],
        [p[0], p[1] + 12.0],
        [p[0] - 19.0, p[1]],
    ];
    let mut vertices = Vec::with_capacity(24);
    for index in 0..4 {
        let a = points[index];
        let b = points[(index + 1) % 4];
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let n = [-d[1] / length * 1.5, d[0] / length * 1.5];
        let corners = [
            [a[0] + n[0], a[1] + n[1]],
            [b[0] + n[0], b[1] + n[1]],
            [b[0] - n[0], b[1] - n[1]],
            [a[0] - n[0], a[1] - n[1]],
        ];
        vertices.extend([0, 1, 2, 0, 2, 3].map(|i| Vertex {
            position: corners[i],
            color: [1.0, 0.8, 0.1, 1.0],
            depth: 0.0,
        }));
    }
    geometry.append_overlay(&vertices);
}

#[cfg(test)]
mod retail_depth_tests;
#[cfg(test)]
mod retail_occlusion_tests;
#[cfg(test)]
mod retail_resource_depth_tests;
#[cfg(test)]
mod retail_tests;

#[cfg(test)]
mod tests;
