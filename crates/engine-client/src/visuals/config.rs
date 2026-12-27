// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Visual definitions and their read-only presentation queries.
use engine_assets::pal_file::Color;
use engine_render_proto::Entity;
use engine_render_proto::fx::{CueKind, Point};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod animations;
pub(crate) mod beam;
pub(crate) mod building;
mod connectivity;
mod cues;
mod cursor;
pub(crate) mod fragments;
mod insignia;
#[cfg(feature = "window")]
pub(crate) use insignia::{HealthBar, PipSource, Pips};
mod rally;
mod tactical;
pub use cursor::{CursorState, OverlayArt};
pub use rally::RallyStyle;
#[cfg(feature = "window")]
pub(crate) use tactical::TacticalStyle;
pub(crate) mod alpha;
pub(crate) mod discovery;
mod display;
mod effects;
pub(crate) mod emitter;
pub(crate) mod environment;
mod extended;
mod fog;
mod illumination;
mod impact;
pub(crate) mod infantry;
mod lighting;
pub(crate) mod palette;
mod parse;
mod resources;
mod smudge;
pub(crate) mod state_tint;
mod terrain_animation;
mod terrain_shadow;
mod vehicle_motion;
mod voxel_pose;
pub use connectivity::Connectivity;
use effects::Triggered;
pub use effects::{ParticleStyle, Recoil, SmudgeStyle};
pub use emitter::{EmitterMode, EmitterStyle, OffsetFacing};
pub use extended::{DebrisStyle, LightShape, LightStyle, StateTint};
pub use fog::FogVisual;
pub use illumination::Illumination;
pub use impact::{FlashPulse, FlashStyle, ImpactStyle, Rock, Shake, TrailStyle};
pub use infantry::InfantrySequence;
pub use terrain_animation::TerrainAnimation;
pub(crate) use terrain_shadow::TerrainShadowDef;
pub(crate) use vehicle_motion::VehicleMotionConfig;
pub use voxel_pose::VoxelPoseConfig;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VisualKind {
    Shp,
    Vxl { hva: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Remap {
    None,
    Viewer,
    House,
}

pub(crate) use super::building_depth::ShpDepthMode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameLayout {
    pub start: u32,
    pub facings: u16,
    pub facing_stride: u32,
    pub frames: u32,
    pub ticks_per_frame: u32,
    /// Rotation of source-facing 0 in u16-turn units.
    pub facing_offset: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualPose {
    Frame {
        index: u32,
    },
    Action {
        action: u8,
        elapsed_frames: u64,
    },
    Connectivity {
        index: u32,
    },
    Idle {
        elapsed_frames: u64,
    },
    Moving {
        elapsed_frames: u64,
    },
    Firing {
        elapsed_frames: u64,
    },
    Death {
        elapsed_frames: u64,
    },
    DeathByWarhead {
        elapsed_frames: u64,
        warhead: Option<u32>,
    },
}

impl FrameLayout {
    pub(crate) fn duration(self) -> u64 {
        u64::from(self.frames) * u64::from(self.ticks_per_frame)
    }

    pub(crate) fn max_frame(self, vxl: bool) -> Option<u32> {
        let facing = if vxl {
            0
        } else {
            u32::from(self.facings.checked_sub(1)?).checked_mul(self.facing_stride)?
        };
        self.start
            .checked_add(facing)?
            .checked_add(self.frames.checked_sub(1)?)
    }

    pub fn frame(self, facing: u16, elapsed: u64) -> Option<u32> {
        if self.facings == 0 || self.frames == 0 || self.ticks_per_frame == 0 {
            return None;
        }
        let direction =
            u32::from(facing.wrapping_add(self.facing_offset)) * u32::from(self.facings) / 65_536;
        let step = (elapsed / u64::from(self.ticks_per_frame)) % u64::from(self.frames);
        self.start
            .checked_add(direction.checked_mul(self.facing_stride)?)?
            .checked_add(step as u32)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct VisibleSeat {
    pub entry_status: Option<engine_schema::StatusId>,
    pub exit_ticks: u16,
    pub offset: [i32; 4],
    pub facing: Option<u16>,
}
impl VisualDef {
    #[cfg(feature = "window")]
    pub(crate) fn is_fog_memory_building(&self) -> bool {
        matches!(self.depth_mode, ShpDepthMode::Building(_))
    }

    /// Pick this part's firing window independently, falling back to global idle time.
    pub fn pose(&self, now: u64, firing_started: Option<u64>) -> VisualPose {
        self.pose_with_motion(now, firing_started, None)
    }

    pub fn pose_with_motion(
        &self,
        now: u64,
        firing_started: Option<u64>,
        moving_since: Option<u64>,
    ) -> VisualPose {
        self.pose_on_surface(now, firing_started, moving_since, false)
    }

    pub fn pose_on_surface(
        &self,
        now: u64,
        firing_started: Option<u64>,
        moving_since: Option<u64>,
        wet: bool,
    ) -> VisualPose {
        if let Some(sequence) = &self.infantry {
            let fire = if sequence.layout(29).is_some() {
                29
            } else if wet && sequence.layout(22).is_some() {
                22
            } else {
                4
            };
            if let Some(elapsed) = firing_started.and_then(|start| now.checked_sub(start)) {
                if let Some(layout) = sequence.layout(fire) {
                    if elapsed < layout.duration() {
                        return VisualPose::Action {
                            action: fire,
                            elapsed_frames: elapsed,
                        };
                    }
                } else if self.fire.is_some_and(|layout| elapsed < layout.duration()) {
                    return VisualPose::Firing {
                        elapsed_frames: elapsed,
                    };
                }
            }
            let walk = if wet && sequence.layout(17).is_some() {
                17
            } else {
                3
            };
            if let Some(elapsed) = moving_since.and_then(|start| now.checked_sub(start)) {
                if let Some(pose) = sequence.action_pose(walk, elapsed) {
                    return pose;
                }
                if self.moving.is_some() {
                    return VisualPose::Moving {
                        elapsed_frames: elapsed,
                    };
                }
            }
            let ready = if sequence.layout(28).is_some() {
                28
            } else if wet && sequence.layout(16).is_some() {
                16
            } else {
                0
            };
            if let Some(pose) = sequence.action_pose(ready, now) {
                return pose;
            }
        }
        if let Some(elapsed) = firing_started.and_then(|started| now.checked_sub(started))
            && let Some(fire) = self.fire
            && elapsed < fire.duration()
        {
            VisualPose::Firing {
                elapsed_frames: elapsed,
            }
        } else if self.has_move()
            && let Some(elapsed) = moving_since.and_then(|started| now.checked_sub(started))
        {
            VisualPose::Moving {
                elapsed_frames: elapsed,
            }
        } else {
            VisualPose::Idle {
                elapsed_frames: now,
            }
        }
    }

    pub fn has_move(&self) -> bool {
        self.moving.is_some()
            || self.infantry.as_ref().is_some_and(|sequence| {
                sequence.layout(3).is_some() || sequence.layout(17).is_some()
            })
    }

    pub fn death_duration(&self) -> Option<u64> {
        self.death_duration_for(None)
    }

    pub fn death_duration_for(&self, warhead: Option<u32>) -> Option<u64> {
        self.death_layout(warhead)
            .map(FrameLayout::duration)
            .or_else(|| {
                self.infantry.as_ref().and_then(|sequence| {
                    [11, 20]
                        .into_iter()
                        .filter_map(|action| sequence.layout(action).map(FrameLayout::duration))
                        .max()
                })
            })
    }

    pub(crate) fn death_layout(&self, warhead: Option<u32>) -> Option<FrameLayout> {
        warhead
            .and_then(|id| self.inf_death_warheads.get(&id).copied())
            .or(self.inf_death)
    }

    pub(crate) fn layouts(&self) -> impl Iterator<Item = FrameLayout> {
        [Some(self.idle), self.moving, self.fire, self.inf_death]
            .into_iter()
            .flatten()
            .chain(self.inf_death_warheads.values().copied())
            .chain(self.connectivity.as_ref().map(Connectivity::layout))
            .chain(
                self.infantry
                    .iter()
                    .flat_map(|sequence| sequence.actions.iter().copied().flatten()),
            )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FactoryExit {
    pub offset: [i32; 2],
    pub ticks: u8,
    pub door_ticks: u16,
    pub depth_bias: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisualDef {
    /// Offset in 1/256 cells from the producer and handoff duration in ticks.
    pub(crate) factory_exit: Option<FactoryExit>,
    pub(crate) dock_motion: Option<[i32; 3]>,
    pub(crate) y_sort: i32,
    pub(crate) front_arc: Option<[u8; 2]>,
    pub template_id: u32,
    pub template_name: String,
    pub kind: VisualKind,
    pub image: String,
    pub(crate) discovery: Option<discovery::DiscoveryMode>,
    pub(crate) voxel_parts: discovery::VoxelParts,
    pub palette: String,
    pub(crate) palette_style: palette::PaletteStyle,
    /// Missing optional art falls back to the standard entity marker.
    pub optional: bool,
    /// Controls whether the primary sprite can be selected and whether it blocks clicks behind it.
    pub pickable: bool,
    pub pick_through: bool,
    /// A four-neighbor frame family, derived solely from the current frame.
    pub connectivity: Option<Connectivity>,
    /// Optional voxel lighting table, independent of the gameplay rules.
    pub vpl: Option<String>,
    pub voxel_lighting: super::voxel::LightingMode,
    pub voxel_pose: Option<VoxelPoseConfig>,
    /// Pixels subtracted from the SHP canvas or VXL raster's foot-relative origin.
    pub anchor: [i32; 2],
    pub(crate) center_anchor: bool,
    pub(crate) depth_mode: ShpDepthMode,
    pub(crate) depth_only: bool,
    pub(crate) writes_depth: bool,
    pub(crate) display_layer: Option<crate::sprite::DisplayBand>,
    pub(crate) air_bands: Option<[u16; 2]>,
    pub(crate) slope_depth_bias: i32,
    pub(crate) cliff_depth_bias: i32,
    pub(crate) cliff_depth_height: i16,
    pub(crate) body_half: bool,
    pub(crate) depth_bias: i32,
    pub shadow: bool,
    /// Disables this object's shadow, inherited by attached visual layers.
    pub no_shadow: bool,
    /// VXL section used by the independent ground shadow.
    pub shadow_index: u32,
    pub(crate) shadow_scale: Option<super::voxel::HeightScale>,
    /// Authored screen-pixel displacement of a projected VXL shadow.
    pub shadow_offset: [i32; 2],
    /// Independent airborne SHP mask, alongside the paired ground mask.
    pub shadow_image: Option<String>,
    pub shadow_frame: u32,
    pub idle: FrameLayout,
    pub(crate) idle_ticks_max: Option<u32>,
    pub infantry: Option<std::sync::Arc<InfantrySequence>>,
    pub(crate) prone_tag: Option<engine_schema::TagId>,
    pub(crate) action_tags: Vec<(u8, engine_schema::TagId)>,
    /// Maximum presentation body turn per logical frame, in u16 turn units; zero snaps.
    pub body_turn_per_tick: u16,
    pub(crate) turret_spin_per_tick: i16,
    pub(crate) charge_arcs: Vec<beam::ChargeArc>,
    pub(crate) vehicle_motion: Option<VehicleMotionConfig>,
    pub impact: Option<ImpactStyle>,
    pub cloak_fade: Option<CloakFade>,
    pub state_tint: Option<StateTint>,
    pub light: Option<LightStyle>,
    pub flash: Option<FlashStyle>,
    pub trail: Option<TrailStyle>,
    pub debris: Option<DebrisStyle>,
    pub(crate) moving: Option<FrameLayout>,
    /// Use the same motion frames throughout flight, even when hovering.
    pub(crate) airborne_motion: bool,
    pub fire: Option<FrameLayout>,
    pub(crate) inf_death: Option<FrameLayout>,
    pub(crate) inf_death_warheads: BTreeMap<u32, FrameLayout>,
    pub remap: Remap,
    pub alpha: Option<f32>,
    pub(crate) fallback_flash: bool,
    /// F/L/H in leptons, indexed by logical weapon-slot ID.
    pub fire_pivot: i32,
    pub(crate) link_ports: Box<[[i32; 3]]>,
    pub(crate) seat: Option<VisibleSeat>,
    pub(crate) fire_ports: Vec<[i32; 2]>,
    pub(crate) fire_flh: BTreeMap<u32, beam::FireMount>,
    pub fire_beam: BTreeSet<u32>,
    pub(crate) assist_fire: BTreeSet<u32>,
    /// Align the start of a firing strip with an existing operation's charge clock.
    pub(crate) charge_actions: Vec<(engine_schema::AbilityId, u64)>,
    particle: Option<Triggered<ParticleStyle>>,
    smudge: Option<Triggered<SmudgeStyle>>,
    pub(crate) hide_pending_blueprint: bool,
    /// Clip this template below the waterline for this many presentation frames after death.
    pub(crate) sink_frames: u32,
    /// Emit a translucent surface wake while moving on water.
    pub(crate) wake: Option<Wake>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wake {
    pub clip: usize,
    pub interval: u16,
    pub entry: Option<usize>,
    pub behind: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloakFade {
    pub out_tag: engine_schema::TagId,
    pub in_tag: engine_schema::TagId,
    pub hidden_tag: engine_schema::TagId,
    pub frames: u16,
}

/// An independently cached image attached to the same logical entity.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualLayer {
    pub(crate) name: String,
    pub(crate) visual: VisualDef,
    pub(crate) state: building::LayerState,
    pub behind: bool,
    pub turret_facing: bool,
    pub show_blueprint: bool,
    pub pickable: bool,
    pub recoil: Option<Recoil>,
}
impl VisualLayer {
    pub fn pose(&self, now: u64, firing_started: Option<u64>) -> VisualPose {
        self.visual.pose(now, firing_started)
    }

    pub fn pose_with_motion(
        &self,
        now: u64,
        firing_started: Option<u64>,
        moving_since: Option<u64>,
    ) -> VisualPose {
        self.visual
            .pose_with_motion(now, firing_started, moving_since)
    }

    pub fn has_move(&self) -> bool {
        self.visual.has_move()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldStyle {
    pub color: [u8; 3],
    pub tint: u8,
    pub light: u8,
}
#[derive(Clone, Debug, PartialEq)]
pub struct VisualConfig {
    pub(crate) region_index: BTreeMap<engine_map::CellCoord, usize>,
    pub(crate) regions: Vec<VisualConfig>,
    pub(crate) cursors: cursor::Cursors,
    pub(crate) insignia: insignia::Insignia,
    pub(crate) tactical: Option<tactical::TacticalStyle>,
    pub(crate) death_effects: crate::presentation::RemovalFilter,
    pub(crate) rally: Option<RallyStyle>,
    pub(crate) fields: Vec<Option<FieldStyle>>,
    pub(crate) static_beams: Vec<Option<beam::StaticBeam>>,
    pub(crate) target_tints: Vec<state_tint::TargetTint>,
    pub(crate) beam_styles: BTreeMap<String, beam::BeamStyle>,
    pub(crate) beam_bindings: Vec<BTreeMap<(u32, beam::Binding), String>>,
    pub(crate) terrain_animation: Option<TerrainAnimation>,
    pub(crate) environment: environment::Styles,
    pub(crate) fog_visual: FogVisual,
    pub(crate) damage_flash: bool,
    pub(crate) alpha_images: BTreeMap<u32, alpha::AlphaImage>,
    pub(crate) light_detail: alpha::LightDetail,
    pulse_sizes: BTreeMap<(u32, u32), [u8; 16]>,
    pub(crate) state_styles: Vec<Vec<state_tint::StateStyle>>,
    pub(crate) animations: animations::Animations,
    pub(crate) emitters: Vec<Vec<EmitterStyle>>,
    pub(crate) asset_profile: Option<discovery::AssetProfile>,
    pub(crate) alternate_defs: Vec<Option<VisualDef>>,
    pub(crate) terrain_shadows: BTreeMap<u32, TerrainShadowDef>,
    pub(crate) defs: Vec<Option<VisualDef>>,
    lighting: Option<crate::lighting::Lighting>,
    scenes: std::collections::BTreeMap<
        u8,
        (
            lighting::Switch,
            Option<lighting::Ramp>,
            crate::lighting::Lighting,
        ),
    >,
    illumination: Vec<Option<Illumination>>,
    extended_effects: Vec<Option<extended::ExtendedVisual>>,
    pub(crate) layers: Vec<Vec<VisualLayer>>,
    pub(crate) delivery_layers: bool,
    stateful_layers: Vec<bool>,
    pub(crate) resources: Vec<Option<resources::ResourceSet>>,
    pub(crate) resource_art: Vec<VisualDef>,
    pub(crate) smudge_art: Vec<VisualDef>,
    pub(crate) smudge_catalog: BTreeMap<String, std::ops::Range<usize>>,
    pub(crate) smudge_bindings: Vec<Option<String>>,
    pub(crate) hidden_body: Vec<bool>,
    pub(crate) cast_shadows: [u8; 2],
    pub(crate) map_overlays: BTreeMap<String, VisualDef>,
    pub(crate) meter_colors: Vec<Option<[f32; 3]>>,
    pub(crate) houses: [Option<[Color; 16]>; 32],
}

impl VisualConfig {
    pub(crate) fn overlay_frames(&self) -> Vec<(&OverlayArt, u16)> {
        let mut frames = self.insignia.frames();
        if let Some(art) = self.tactical.as_ref().and_then(|s| s.placement.as_ref()) {
            for image in art.iter().filter(|a| a.opacity != 0) {
                frames.extend([(image, 0), (image, 2)])
            }
        }
        if let Some(warning) = self
            .tactical
            .as_ref()
            .and_then(|s| s.impact_warning.as_ref())
        {
            frames.extend((0..warning.frames).map(|i| (&warning.art, warning.start + i)));
        }
        for clip in self.cursors.clips.values() {
            frames.extend((0..clip.frames).map(|i| (&clip.art, clip.start + i)));
        }
        frames
    }

    pub fn ability_cursor(&self, id: engine_schema::AbilityId) -> Option<CursorState> {
        self.cursors.abilities.get(&id.0).copied()
    }
    #[cfg(feature = "window")]
    pub(crate) fn beam(&self, cue: &CueKind) -> Option<beam::BeamStyle> {
        self.beam_styles.get(self.beam_name(cue)?).copied()
    }
    #[cfg(feature = "window")]
    pub(crate) fn beam_name(&self, cue: &CueKind) -> Option<&str> {
        let (template, key) = match *cue {
            CueKind::Distributed {
                source_template,
                ability,
                ..
            } => (source_template, (ability, beam::Binding::Fire)),
            CueKind::WeaponFired {
                source_template,
                ability,
                ..
            } => (source_template, (ability, beam::Binding::Fire)),
            CueKind::Assisted {
                source_template,
                ability,
                ..
            } => (source_template, (ability, beam::Binding::Assist)),
            _ => return None,
        };
        self.beam_bindings
            .get(template as usize)?
            .get(&key)
            .map(String::as_str)
    }
    pub fn terrain_animation(&self) -> Option<TerrainAnimation> {
        self.terrain_animation
    }
    pub fn fog_visual(&self) -> &FogVisual {
        &self.fog_visual
    }
    pub fn meter_colors(&self) -> Vec<[f32; 3]> {
        self.meter_colors
            .iter()
            .map(|color| color.unwrap_or([0.88; 3]))
            .collect()
    }
    pub fn radar_offline(&self) -> [u8; 4] {
        let [r, g, b] = self.fog_visual.radar_offline_color;
        [r, g, b, 255]
    }

    pub fn emitters(&self, template: u32) -> &[EmitterStyle] {
        self.emitters
            .get(template as usize)
            .map_or(&[], Vec::as_slice)
    }
    #[cfg(any(feature = "window", test))]
    pub(crate) fn periodic_emitters(&self, template: u32) -> &[EmitterStyle] {
        let all = self.emitters(template);
        &all[..all.partition_point(EmitterStyle::periodic)]
    }
    #[cfg(feature = "window")]
    pub(crate) fn has_emitters(&self) -> bool {
        self.emitters
            .iter()
            .any(|entries| entries.first().is_some_and(EmitterStyle::periodic))
    }

    #[cfg(feature = "window")]
    pub(crate) fn has_connectivity(&self) -> bool {
        self.defs
            .iter()
            .flatten()
            .any(|def| def.connectivity.is_some())
    }

    #[cfg(feature = "window")]
    pub(crate) fn needs_voxel_tracking(&self) -> bool {
        self.defs.iter().flatten().any(|def| {
            def.voxel_pose
                .is_some_and(|pose| pose.tracks_orientation() || pose.firers_palette)
        })
    }

    #[cfg(feature = "window")]
    pub(crate) fn has_stateful_layers(&self, template: u32) -> bool {
        self.stateful_layers
            .get(template as usize)
            .copied()
            .unwrap_or(false)
    }
    pub fn lighting(&self) -> crate::lighting::Lighting {
        self.lighting.unwrap_or_default()
    }
    #[cfg(feature = "window")]
    pub(crate) fn explicit_lighting(&self) -> Option<crate::lighting::Lighting> {
        self.lighting
    }
    #[cfg(feature = "window")]
    pub(crate) fn illumination_styles(&self) -> &[Option<Illumination>] {
        &self.illumination
    }
    pub fn illumination(&self, template: u32) -> Option<Illumination> {
        self.illumination.get(template as usize).copied().flatten()
    }
    pub fn has_state_tints(&self) -> bool {
        self.state_styles.iter().any(|styles| !styles.is_empty())
            || self
                .defs
                .iter()
                .flatten()
                .any(|def| def.state_tint.is_some())
            || self
                .extended_effects
                .iter()
                .flatten()
                .any(|effect| effect.tint.is_some())
    }
    #[cfg(any(feature = "window", test))]
    pub(crate) fn state_styles(&self, template: u32) -> &[state_tint::StateStyle] {
        self.state_styles
            .get(template as usize)
            .map_or(&[], Vec::as_slice)
    }
    pub fn state_tint(&self, template: u32) -> Option<StateTint> {
        self.extended_effects
            .get(template as usize)
            .copied()
            .flatten()
            .and_then(|effect| effect.tint)
            .or_else(|| self.definition(template).and_then(|def| def.state_tint))
    }
    pub fn light(&self, cue: &CueKind) -> Option<LightStyle> {
        let (_, template) = effects::cue_owner(cue);
        self.extended_effects
            .get(template as usize)
            .copied()
            .flatten()
            .and_then(|effect| effect.light)
            .or_else(|| self.definition(template).and_then(|def| def.light))
            .filter(|style| style.matches(cue) && self.light_detail.allows(style.shape))
            .map(|style| self.size_for_shot(cue, style))
    }

    #[cfg(feature = "window")]
    pub(crate) fn flash(&self, cue: &CueKind) -> Option<FlashStyle> {
        let (_, template) = effects::cue_owner(cue);
        self.definition(template)
            .and_then(|def| def.flash)
            .filter(|style| style.matches(cue))
    }

    #[cfg(feature = "window")]
    pub(crate) fn has_trails(&self) -> bool {
        self.defs.iter().flatten().any(|def| def.trail.is_some())
    }
    pub fn debris(&self, cue: &CueKind) -> Option<DebrisStyle> {
        let (_, template) = effects::cue_owner(cue);
        self.extended_effects
            .get(template as usize)
            .copied()
            .flatten()
            .and_then(|effect| effect.debris)
            .or_else(|| self.definition(template).and_then(|def| def.debris))
            .filter(|style| style.matches(cue))
    }

    pub fn definition(&self, template: u32) -> Option<&VisualDef> {
        self.defs.get(template as usize)?.as_ref()
    }
    pub fn hides_pending_blueprint(&self, template: u32) -> bool {
        self.definition(template)
            .is_some_and(|def| def.hide_pending_blueprint)
    }

    #[cfg(feature = "window")]
    pub(crate) fn needs_infantry_water(&self) -> bool {
        self.defs
            .iter()
            .flatten()
            .filter_map(|def| def.infantry.as_ref())
            .any(|sequence| {
                [16, 17, 20, 22]
                    .into_iter()
                    .any(|action| sequence.layout(action).is_some())
            })
    }
    #[cfg(feature = "window")]
    pub(crate) fn exit_layer(&self, kind: &CueKind) -> Option<usize> {
        let CueKind::EntityDestroyed {
            template,
            ability: Some(id),
            ..
        } = *kind
        else {
            return None;
        };
        self.layers(template)
            .iter()
            .position(|l| l.state.exit_ability == Some(id))
    }

    pub fn layers(&self, template: u32) -> &[VisualLayer] {
        self.layers
            .get(template as usize)
            .map_or(&[], Vec::as_slice)
    }
    pub fn fire_duration(&self, template: u32) -> Option<u64> {
        self.definition(template)
            .and_then(|def| def.fire)
            .into_iter()
            .chain(
                self.layers(template)
                    .iter()
                    .filter_map(|layer| layer.visual.fire),
            )
            .chain(
                self.definition(template)
                    .and_then(|def| def.infantry.as_ref())
                    .into_iter()
                    .flat_map(|sequence| {
                        [4, 8, 22, 29]
                            .into_iter()
                            .filter_map(|action| sequence.layout(action))
                    }),
            )
            .map(FrameLayout::duration)
            .max()
    }
    pub fn alpha(&self, entity: &Entity) -> f32 {
        self.definition(entity.template_id)
            .and_then(|def| def.alpha)
            .unwrap_or(if entity.blueprint_pending { 0.5 } else { 1.0 })
    }
    /// Authored alpha for fallback markers, indexed by template ID.
    pub fn marker_alphas(&self) -> Vec<Option<i64>> {
        self.defs
            .iter()
            .map(|def| {
                def.as_ref()
                    .and_then(|visual| visual.alpha)
                    .map(|alpha| (f64::from(alpha) * 4_294_967_296.0) as i64)
            })
            .collect()
    }
    pub fn house_colors(&self, house: u32) -> Option<&[Color; 16]> {
        self.houses.get(house as usize)?.as_ref()
    }

    #[cfg(feature = "window")]
    pub(crate) fn representative_color(&self, house: u32) -> Option<[u8; 3]> {
        // Share the minimap's bright mid-ramp sample with tactical guides.
        let color = self
            .house_colors(house)?
            .iter()
            .enumerate()
            .min_by_key(|(index, color)| {
                let peak = i32::from(color.r.max(color.g).max(color.b));
                ((peak - 192).abs(), index.abs_diff(10))
            })?
            .1;
        Some([color.r, color.g, color.b])
    }

    /// Map authored color indices onto the active houses in session order.
    pub fn apply_house_color_indices(&mut self, colors: &[u32]) {
        for region in &mut self.regions {
            region.apply_house_color_indices(colors);
        }
        let authored = self.houses;
        for (house, &color) in colors.iter().enumerate().take(self.houses.len()) {
            if let Some(Some(remap)) = authored.get(color as usize) {
                self.houses[house] = Some(*remap);
            }
        }
    }
}
