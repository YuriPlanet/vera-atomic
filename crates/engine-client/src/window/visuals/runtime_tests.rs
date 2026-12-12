// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sprite::SpriteFrame;
use engine_assets::{AssetError, SharedBytes};
use engine_map::{StaticMap, TerrainCell};
use engine_render_proto::{Cell, Layer, TerrainPacket, fx::Pose};
use engine_schema::compile_ini;
use std::sync::Arc;

const INI: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/presentation-m4b.visuals.ini"
));
const CELL: i64 = 1 << 32;

#[test]
fn authored_muzzle_animation_uses_displayed_turret_heading() {
    let Fixture {
        tank,
        scout,
        bounds,
        ..
    } = fixture();
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let text = format!(
        "{INI}\n[Animation:Flash]\nImage=practice.shp\nPalette=practice.pal\nFrames=1\nTicksPerFrame=2\nYSortAdjust=17\n[AnimationBinding:Flash]\nTrigger=WeaponFired\nSubject=Gun\nAnimList=Flash\n"
    );
    let config =
        VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Practice, bounds).unwrap();
    let shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    let original_aim = entity(8, scout, shooter.x + 2 * CELL, shooter.y);
    update(&mut visuals, 1, &[shooter, target], &[]);
    update(
        &mut visuals,
        2,
        &[shooter, target],
        &[fire(2, shooter, Some(target.handle), original_aim)],
    );
    let flash = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.frame.sort_adjust() == 17.0)
        .unwrap();
    assert!(
        flash.position[1] > 0.63 && flash.position[1] < 0.65,
        "{:?}",
        flash.position
    );
    assert!(
        !visuals
            .effects()
            .iter()
            .any(|effect| matches!(effect.shape, Shape::Flare { .. }))
    );
}

#[test]
fn offset_projectile_uses_committed_turret_heading_on_the_launch_frame() {
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let config = VisualConfig::compile("visual", INI, &compiled.rules, &compiled.symbols).unwrap();
    let mut animation = super::animation::Animation::default();
    let tank = entity(1, compiled.symbols.template("Tank").unwrap().0, CELL, CELL);
    let target = entity(7, 0, 0, CELL);
    assert_eq!(
        animation.sample(&config, tank, 1).entity.turret_facing,
        Some(0)
    );
    let fire = fire(2, tank, None, target);
    let source_pose = pose(tank);
    let mut muzzle = source_pose;
    muzzle.position.x -= 96 * (1 << 24);
    let launch = Cue {
        frame: 2,
        sequence: 0,
        kind: CueKind::ProjectileLaunched {
            projectile: Handle(3),
            template: 0,
            source: tank.handle,
            source_pose,
            source_facing: 0,
            target: None,
            pose: muzzle,
            aim: pose(target).position,
        },
    };
    animation.capture(&config, &fire, 2, true, None, None);
    animation.observe_offset_launches(&[launch, fire], 2);
    let animated = animation.sample(&config, tank, 2);
    assert_eq!(animated.entity.turret_facing, Some(32_768));
    assert_eq!(animated.previous_turret_facing, None);
    let facing = animation.muzzle_facing(&config, &fire, 2);
    assert_eq!(
        config.muzzle_facing(&fire.kind, facing),
        Some(muzzle.position)
    );
}

pub(crate) struct Practice;

impl ArchiveSource for Practice {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let mut bytes = Vec::new();
        match name {
            "practice.pal" => {
                for index in 0..=u8::MAX {
                    let rgb = match index {
                        1 => [18, 35, 53],
                        2..=9 => [32 + index, 54, 63],
                        10..=17 => [48 + index % 10, 43, 21],
                        18..=21 => [42, 57 + index % 4, 24],
                        22..=23 => [54, 13 + index % 3, 9],
                        _ => [0; 3],
                    };
                    bytes.extend_from_slice(&rgb);
                }
            }
            "practice.shp" => {
                const SIDE: u16 = 11;
                const FRAMES: u16 = 23;
                for word in [0, SIDE, SIDE, FRAMES] {
                    bytes.extend_from_slice(&word.to_le_bytes());
                }
                for frame in 0..u32::from(FRAMES) {
                    for word in [0, 0, SIDE, SIDE] {
                        bytes.extend_from_slice(&word.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    let offset = 8 + 24 * u32::from(FRAMES) + frame * u32::from(SIDE).pow(2);
                    bytes.extend_from_slice(&offset.to_le_bytes());
                }
                let directions = [
                    [1, 1],
                    [0, 1],
                    [-1, 1],
                    [-1, 0],
                    [-1, -1],
                    [0, -1],
                    [1, -1],
                    [1, 0],
                ];
                for frame in 0..FRAMES as u8 {
                    for y in -5..=5_i32 {
                        for x in -5..=5_i32 {
                            let visible = match frame {
                                0 => x.abs() <= 4 && (0..=4).contains(&y),
                                1..=8 => x * x + y * y <= 6,
                                9..=16 => {
                                    let [dx, dy] = directions[(frame - 9) as usize];
                                    (2..=5).any(|n| [dx * n, dy * n] == [x, y])
                                }
                                17..=20 => {
                                    x.abs() <= 1 && (-4..=1).contains(&y)
                                        || y == 2 && x == (i32::from(frame) % 3) - 1
                                }
                                _ => x.abs() <= 4 && (-1..=1).contains(&y),
                            };
                            bytes.push(if visible { frame + 1 } else { 0 });
                        }
                    }
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

struct Fixture {
    visuals: SceneVisuals,
    config: VisualConfig,
    bounds: Option<CellBounds>,
    terrain: TerrainPacket,
    scout: u32,
    tank: u32,
}

fn fixture() -> Fixture {
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let terrain = TerrainPacket {
        cells: (-4..=4)
            .flat_map(|x| {
                (-4..=4).map(move |y| Cell {
                    x,
                    y,
                    height: 0,
                    blocked: false,
                })
            })
            .collect(),
    };
    let bounds = StaticMap::from_cells(
        terrain
            .cells
            .iter()
            .map(|cell| {
                (
                    CellCoord {
                        x: cell.x,
                        y: cell.y,
                    },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap()
    .bounds();
    let config = VisualConfig::compile(
        "practice.visuals.ini",
        INI,
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    Fixture {
        visuals: SceneVisuals::load(config.clone(), &Practice, bounds).unwrap(),
        config,
        bounds,
        terrain,
        scout: compiled.symbols.template("Scout").unwrap().0,
        tank: compiled.symbols.template("Tank").unwrap().0,
    }
}

pub(super) fn entity(handle: u64, template_id: u32, x: i64, y: i64) -> Entity {
    Entity {
        handle: Handle(handle),
        template_id,
        x,
        y,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        turret_facing: None,
        house: 0,
        blueprint_pending: false,
        health: None,
        teleport_seq: Some(0),
    }
}

fn pose(entity: Entity) -> Pose {
    Pose {
        position: Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        },
        layer: entity.layer,
        surface_id: entity.surface_id,
    }
}

fn fire(frame: u64, shooter: Entity, target: Option<Handle>, aim: Entity) -> Cue {
    Cue {
        frame,
        sequence: 0,
        kind: CueKind::WeaponFired {
            source: shooter.handle,
            source_template: shooter.template_id,
            ability: 0,
            source_pose: pose(shooter),
            facing: shooter.facing,
            target,
            aim: pose(aim),
        },
    }
}

fn destroy(frame: u64, entity: Entity) -> Cue {
    Cue {
        frame,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            entity: entity.handle,
            template: entity.template_id,
            pose: Some(pose(entity)),
            warhead: None,
        },
    }
}

pub(super) fn packet(frame: u64, entities: &[Entity]) -> RenderFramePacket {
    RenderFramePacket {
        frame,
        entities: entities.to_vec(),
        ..Default::default()
    }
}

#[test]
fn resource_sprites_follow_live_amount_and_reappear_after_regrowth() {
    use engine_render_proto::ResourceCell;
    let mut scene = SceneVisuals::default();
    let mut frame = packet(1, &[]);
    frame.resources = vec![ResourceCell {
        x: 2,
        y: 3,
        height: 0,
        resource: 4,
        amount: 12,
        capacity: 12,
    }]
    .into();
    scene.update(&frame, &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 1);
    let full = scene.sprites.instances[0].frame.clone();
    assert!(!scene.sprites.instances[0].pickable);
    assert!(scene.sprites.instances[0].pick_through);
    Arc::make_mut(&mut frame.resources)[0].amount = 1;
    frame.frame += 1;
    scene.update(&frame, &[], &[]).unwrap();
    assert_eq!(scene.sprites.instances.len(), 1);
    assert!(!std::sync::Arc::ptr_eq(
        &full,
        &scene.sprites.instances[0].frame
    ));
    Arc::make_mut(&mut frame.resources)[0].amount = 0;
    frame.frame += 1;
    scene.update(&frame, &[], &[]).unwrap();
    assert!(scene.sprites.instances.is_empty());
    Arc::make_mut(&mut frame.resources)[0].amount = 12;
    frame.frame += 1;
    scene.update(&frame, &[], &[]).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &full,
        &scene.sprites.instances[0].frame
    ));
}

fn update(visuals: &mut SceneVisuals, frame: u64, entities: &[Entity], cues: &[Cue]) {
    assert_eq!(
        visuals.update(&packet(frame, entities), cues, &[]).unwrap(),
        0
    );
}

fn part(visuals: &SceneVisuals, entity: Entity, index: usize) -> &SpriteInstance {
    visuals
        .sprites
        .instances
        .iter()
        .filter(|sprite| sprite.entity == entity.handle)
        .nth(index)
        .unwrap()
}

fn image(visuals: &SceneVisuals, entity: Entity, index: usize) -> Arc<SpriteFrame> {
    part(visuals, entity, index).frame.clone()
}

#[test]
fn fallback_marker_uses_display_facing_without_rotating_blueprints() {
    let mut visuals = SceneVisuals::new(None);
    let mut unit = entity(1, 0, 0, 0);
    unit.facing = 16_384;
    let mut blueprint = entity(2, 1, 0, 0);
    blueprint.blueprint_pending = true;
    update(&mut visuals, 2, &[unit, blueprint], &[]);
    let mut sprites = visuals.sprites.clone();
    let current = sprites.instances[0].frame.clone();
    let blueprint_frame = sprites.instances[1].frame.clone();
    let mut shown = RenderFramePacket {
        frame: 2,
        entities: vec![unit, blueprint],
        ..Default::default()
    };
    shown.entities[0].facing = 8_192;
    visuals.interpolate_markers(&mut sprites, &shown);
    assert!(!Arc::ptr_eq(&current, &sprites.instances[0].frame));
    assert!(Arc::ptr_eq(&blueprint_frame, &sprites.instances[1].frame));
    assert_eq!(unit.facing, 16_384);
}

#[test]
fn authored_subframe_facing_requires_adjacent_observations() {
    let compiled = compile_ini("practice", "[Entity:Tank]\n").unwrap();
    let text = "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nBodyTurnPerTick=4096\n[Layer:Tank:Turret]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFacing=Turret\n";
    let config = VisualConfig::compile("visual", text, &compiled.rules, &compiled.symbols).unwrap();
    let mut animation = super::animation::Animation::default();
    let mut tank = entity(1, compiled.symbols.template("Tank").unwrap().0, 0, 0);
    tank.turret_facing = Some(0);
    animation.sample(&config, tank, 1);
    tank.facing = 16_384;
    tank.turret_facing = Some(16_384);
    let gap = animation.sample(&config, tank, 3);
    assert_eq!(gap.entity.facing, 8_192); // Authored rate still advances over both ticks.
    assert_eq!(gap.previous_body_facing, None);
    assert_eq!(gap.previous_turret_facing, None);
    tank.facing = 24_576;
    tank.turret_facing = Some(24_576);
    let adjacent = animation.sample(&config, tank, 4);
    assert_eq!(adjacent.previous_body_facing, Some(8_192));
    assert_eq!(adjacent.previous_turret_facing, Some(16_384));
}

#[test]
fn default_voxel_turns_per_tick_and_zero_override_is_immediate() {
    let compiled = compile_ini("practice", "[Entity:Tank]\n").unwrap();
    let base = "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("visual", base, &compiled.rules, &compiled.symbols).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    assert_eq!(
        config.definition(template).unwrap().body_turn_per_tick,
        4096
    );
    let mut tank = entity(1, template, 0, 0);
    let mut animation = super::animation::Animation::default();
    animation.sample(&config, tank, 1);
    tank.facing = 16_384;
    let turned = animation.sample(&config, tank, 2);
    assert_eq!(turned.entity.facing, 4096);
    assert_eq!(turned.previous_body_facing, Some(0));
    let immediate = VisualConfig::compile(
        "visual",
        &format!("{base}BodyTurnPerTick=0\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut animation = super::animation::Animation::default();
    tank.facing = 0;
    animation.sample(&immediate, tank, 1);
    tank.facing = 16_384;
    let turned = animation.sample(&immediate, tank, 2);
    assert_eq!(turned.entity.facing, 16_384);
    assert_eq!(turned.previous_body_facing, None);
}

#[test]
fn subframe_body_turn_uses_cached_sprites_without_rotating_turret() {
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let text = INI.replace(
        "[Visual:Tank]",
        "[Visual:Tank]\nBodyTurnPerTick=16384\nIdle.Start=1\nIdle.Facings=8",
    );
    let config =
        VisualConfig::compile("visual", &text, &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut tank = entity(1, compiled.symbols.template("Tank").unwrap().0, 0, 0);
    update(&mut visuals, 1, &[tank], &[]);
    tank.facing = 16384;
    update(&mut visuals, 2, &[tank], &[]);
    let mut start = visuals.sprites.clone();
    let mut middle = visuals.sprites.clone();
    let mut end = visuals.sprites.clone();
    let mut denied = visuals.sprites.clone();
    visuals.interpolate_facing(&mut start, 0.0).unwrap();
    visuals.interpolate_facing(&mut middle, 0.5).unwrap();
    visuals.interpolate_facing(&mut end, 1.0).unwrap();
    visuals
        .interpolate_facing_with_snaps(
            &mut denied,
            0.0,
            &std::collections::HashSet::from([tank.handle]),
        )
        .unwrap();
    assert!(Arc::ptr_eq(
        &denied.instances[0].frame,
        &end.instances[0].frame
    ));
    let mut nonfinite = visuals.sprites.clone();
    visuals
        .interpolate_facing(&mut nonfinite, f32::NAN)
        .unwrap();
    assert!(Arc::ptr_eq(
        &nonfinite.instances[0].frame,
        &end.instances[0].frame
    ));
    assert!(!Arc::ptr_eq(
        &start.instances[0].frame,
        &middle.instances[0].frame
    ));
    assert!(!Arc::ptr_eq(
        &middle.instances[0].frame,
        &end.instances[0].frame
    ));
    assert!(Arc::ptr_eq(
        &start.instances[1].frame,
        &end.instances[1].frame
    ));
}

#[test]
fn turret_tracks_a_live_target_at_a_bounded_rate_and_only_the_barrel_recoils() {
    let Fixture {
        mut visuals,
        tank,
        scout,
        ..
    } = fixture();
    let mut shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    let original_aim = entity(8, scout, shooter.x + 2 * CELL, shooter.y);
    update(&mut visuals, 1, &[shooter, target], &[]);
    let hull = image(&visuals, shooter, 0);
    let idle_turret = image(&visuals, shooter, 1);

    update(
        &mut visuals,
        2,
        &[shooter, target],
        &[fire(2, shooter, Some(target.handle), original_aim)],
    );
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));
    let pivot = part(&visuals, shooter, 0).position;
    assert_eq!(part(&visuals, shooter, 1).position, pivot);
    let length = |[x, y, _]: [f32; 3]| (x - pivot[0]).hypot(y - pivot[1]);
    let kick = length(part(&visuals, shooter, 2).position);
    assert!(kick > 0.18 && kick < 0.19);
    let muzzle = visuals
        .effects()
        .iter()
        .find_map(|effect| match effect.shape {
            Shape::Flare { center, .. } => Some(center),
            _ => None,
        })
        .unwrap();
    assert!(
        muzzle[1] > 0.63 && muzzle[1] < 0.65,
        "FLH follows the bounded turret yaw"
    );

    update(&mut visuals, 3, &[shooter, target], &[]);
    assert!(!Arc::ptr_eq(
        &part(&visuals, shooter, 1).frame,
        &idle_turret
    ));
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 0).frame, &hull));
    assert!(length(part(&visuals, shooter, 2).position) < kick);
    assert_eq!(shooter.turret_facing, None);

    shooter.x += CELL;
    shooter.teleport_seq = Some(1);
    update(&mut visuals, 4, &[shooter, target], &[]);
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));
    assert_eq!(
        part(&visuals, shooter, 2).position,
        part(&visuals, shooter, 0).position
    );

    // New identity in the same slot has neither the shot nor the old motion sample.
    let stale = fire(4, shooter, Some(target.handle), target);
    shooter.handle = Handle(shooter.handle.0 + (1 << 32));
    update(&mut visuals, 5, &[shooter, target], &[stale]);
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));

    shooter.y += CELL / 8;
    update(&mut visuals, 6, &[shooter, target], &[]);
    shooter.y += CELL / 8;
    update(&mut visuals, 7, &[shooter, target], &[]);
    assert!(!Arc::ptr_eq(
        &part(&visuals, shooter, 1).frame,
        &idle_turret
    ));
}

#[test]
fn committed_target_rotates_turret_before_any_shot_and_interpolates() {
    let Fixture {
        mut visuals,
        tank,
        scout,
        ..
    } = fixture();
    let shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    update(&mut visuals, 1, &[shooter, target], &[]);
    let idle = image(&visuals, shooter, 1);
    let mut frame = packet(2, &[shooter, target]);
    frame.aim_intents = vec![engine_render_proto::AimIntent {
        source: shooter.handle,
        target: engine_render_proto::AimTarget::Entity(target.handle),
    }]
    .into();
    visuals.update(&frame, &[], &[]).unwrap();
    let first_turn = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!(first_turn.previous, 0);
    assert_eq!(first_turn.entity.turret_facing, Some(4_096));
    // This eight-facing SHP uses 8,192 turn units per sprite frame.
    assert!(Arc::ptr_eq(&image(&visuals, shooter, 1), &idle));

    frame.frame = 3;
    visuals.update(&frame, &[], &[]).unwrap();
    let second_turn = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!(second_turn.previous, 4_096);
    assert_eq!(second_turn.entity.turret_facing, Some(8_192));
    let advanced = image(&visuals, shooter, 1);
    assert!(!Arc::ptr_eq(&advanced, &idle));
    let mut early = visuals.sprites.clone();
    visuals.interpolate_facing(&mut early, 0.0).unwrap();
    let part = early
        .instances
        .iter()
        .filter(|item| item.entity == shooter.handle)
        .nth(1)
        .unwrap();
    assert!(Arc::ptr_eq(&part.frame, &idle));
    let mut late = visuals.sprites.clone();
    visuals.interpolate_facing(&mut late, 1.0).unwrap();
    let part = late
        .instances
        .iter()
        .filter(|item| item.entity == shooter.handle)
        .nth(1)
        .unwrap();
    assert!(Arc::ptr_eq(&part.frame, &advanced));
}

#[test]
fn infantry_uses_motion_fire_and_a_non_interactive_death_clip_after_slot_reuse() {
    let Fixture {
        mut visuals,
        config,
        bounds,
        scout,
        ..
    } = fixture();
    let mut unit = entity(1, scout, CELL / 2, CELL / 2);
    update(&mut visuals, 1, &[unit], &[]);
    let idle = image(&visuals, unit, 0);
    unit.x += CELL / 8;
    update(&mut visuals, 2, &[unit], &[]);
    let walk = image(&visuals, unit, 0);
    assert!(!Arc::ptr_eq(&idle, &walk));
    unit.x += CELL / 8;
    update(&mut visuals, 3, &[unit], &[]);
    assert!(!Arc::ptr_eq(&part(&visuals, unit, 0).frame, &walk));
    unit.x += CELL / 8;
    update(&mut visuals, 4, &[unit], &[fire(4, unit, None, unit)]);
    let firing = image(&visuals, unit, 0);
    assert!(!Arc::ptr_eq(&firing, &walk));
    update(&mut visuals, 5, &[unit], &[]);
    assert!(Arc::ptr_eq(&part(&visuals, unit, 0).frame, &idle));

    let replacement = entity((1 << 32) + unit.handle.0, scout, 2 * CELL, CELL);
    update(&mut visuals, 6, &[replacement], &[destroy(6, unit)]);
    assert!(!part(&visuals, unit, 0).primary);
    assert!(!part(&visuals, unit, 0).pickable);
    assert_eq!(part(&visuals, unit, 0).position, world(pose(unit).position));
    assert!(part(&visuals, replacement, 0).primary);
    let death = image(&visuals, unit, 0);
    assert!(!Arc::ptr_eq(&death, &firing));

    let mut reloaded = SceneVisuals::load(config, &Practice, bounds).unwrap();
    reloaded.copy_transients(&visuals);
    update(&mut reloaded, 6, &[replacement], &[]);
    assert_eq!(part(&reloaded, unit, 0).frame.rgba(), death.rgba());
    update(&mut reloaded, 8, &[replacement], &[]);
    assert_ne!(part(&reloaded, unit, 0).frame.rgba(), death.rgba());
    update(&mut reloaded, 10, &[replacement], &[]);
    assert_eq!(reloaded.sprites.instances.len(), 1);
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_presentation_effects_render_offscreen() {
    use crate::{
        geometry::{self, CacheStats, StaticGeometry},
        gpu::render_offscreen,
        project_cell,
    };
    use std::io::Write;

    let Fixture {
        mut visuals,
        terrain,
        tank,
        scout,
        ..
    } = fixture();
    let tank = entity(1, tank, -CELL / 2, -CELL / 2);
    let target = entity(2, scout, tank.x, tank.y + 2 * CELL);
    let old_crater = entity(3, scout, -2 * CELL - CELL / 2, CELL / 2);
    let fresh_death = entity(4, scout, CELL + CELL / 2, -CELL - CELL / 2);
    let mut walker = entity(5, scout, CELL + CELL / 2, CELL + CELL / 2);
    let units = [tank, target, fresh_death, walker];
    update(&mut visuals, 1, &units, &[destroy(1, old_crater)]);
    update(&mut visuals, 5, &units, &[]);
    update(
        &mut visuals,
        6,
        &units,
        &[fire(6, tank, Some(target.handle), target)],
    );
    walker.y += CELL / 4;
    update(
        &mut visuals,
        7,
        &[tank, target, walker],
        &[destroy(7, fresh_death)],
    );
    walker.y += CELL / 4;
    let frame = packet(8, &[tank, target, walker]);
    visuals.update(&frame, &[], &[]).unwrap();
    assert!(part(&visuals, fresh_death, 0).position[0] > 1.0);
    assert!(
        visuals
            .effects()
            .iter()
            .any(|effect| matches!(effect.shape, Shape::Particle { .. }))
    );

    let (width, height) = (880, 520);
    let camera = Camera {
        center: [0.0, 8.0],
        zoom: 2.1,
        size: [width as f32, height as f32],
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let mut geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &visuals.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let before = pollster::block_on(render_offscreen(&camera, &cached, &geometry)).unwrap();
    append_effects(&mut geometry, &camera, &index, &visuals, frame.frame);
    let after = pollster::block_on(render_offscreen(&camera, &cached, &geometry)).unwrap();

    let [x, y] = camera
        .screen(project_cell(-3, 0, 0))
        .map(|point| point as usize);
    let pixel = (y * width + x) * 4;
    let intensity = |rgba: &[u8]| {
        rgba[pixel..pixel + 3]
            .iter()
            .copied()
            .map(u16::from)
            .sum::<u16>()
    };
    assert!(
        intensity(&after) < intensity(&before),
        "impact decal must darken the actual ground"
    );
    assert!(
        before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count()
            > 50
    );

    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("presentation-effects.ppm");
        let mut output = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
        write!(output, "P6\n{width} {height}\n255\n").unwrap();
        for rgba in after.as_chunks::<4>().0 {
            output.write_all(&rgba[..3]).unwrap();
        }
    }
}
