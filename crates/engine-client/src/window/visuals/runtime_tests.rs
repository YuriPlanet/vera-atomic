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
    let mut shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    let original_aim = entity(8, scout, shooter.x + 2 * CELL, shooter.y);
    update(&mut visuals, 1, &[shooter, target], &[]);
    shooter.turret_facing = Some(4_096);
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
    let initial = animation.sample(&config, tank, 1, None);
    assert_eq!(initial.entity.turret_facing, Some(0));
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
    let animated = animation.sample(&config, tank, 2, None);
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
            "practice.shp" | "paired.shp" => {
                const SIDE: u16 = 11;
                let frames: u16 = if name == "paired.shp" { 22 } else { 23 };
                for word in [0, SIDE, SIDE, frames] {
                    bytes.extend_from_slice(&word.to_le_bytes());
                }
                for frame in 0..u32::from(frames) {
                    for word in [0, 0, SIDE, SIDE] {
                        bytes.extend_from_slice(&word.to_le_bytes());
                    }
                    bytes.extend_from_slice(&[0; 12]);
                    let offset = 8 + 24 * u32::from(frames) + frame * u32::from(SIDE).pow(2);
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
                for frame in 0..frames as u8 {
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
        identity: engine_render_proto::Identity::trusted(0),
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

pub(super) fn fire(frame: u64, shooter: Entity, target: Option<Handle>, aim: Entity) -> Cue {
    Cue {
        frame,
        sequence: 0,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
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
            contact_source: None,
            ability: None,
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
    animation.sample(&config, tank, 1, None);
    tank.facing = 16_384;
    tank.turret_facing = Some(16_384);
    let gap = animation.sample(&config, tank, 3, None);
    assert_eq!(gap.entity.facing, 8_192); // Authored rate still advances over both ticks.
    assert_eq!(gap.previous_body_facing, None);
    assert_eq!(gap.previous_turret_facing, None);
    tank.facing = 24_576;
    tank.turret_facing = Some(24_576);
    let adjacent = animation.sample(&config, tank, 4, None);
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
    animation.sample(&config, tank, 1, None);
    tank.facing = 16_384;
    let turned = animation.sample(&config, tank, 2, None);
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
    animation.sample(&immediate, tank, 1, None);
    tank.facing = 16_384;
    let turned = animation.sample(&immediate, tank, 2, None);
    assert_eq!(turned.entity.facing, 16_384);
    assert_eq!(turned.previous_body_facing, None);
}

mod aim;

#[test]
fn independent_loop_ticks_use_local_age_and_a_stable_interval() {
    let Fixture { bounds, tank, .. } = fixture();
    let c = compile_ini(
        "test",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let build = |raw: &str| VisualConfig::compile("test", raw, &c.rules, &c.symbols);
    let text = INI.replacen(
        "Anchor=5,8",
        "Anchor=5,8\nIdle.Frames=8\nIdle.Ticks=2\nIdle.TicksMax=4",
        1,
    );
    for bad in ["0", "1", "601", "4.5"] {
        assert!(build(&text.replace("TicksMax=4", &format!("TicksMax={bad}"))).is_err());
    }
    for bad in [
        "Idle.Frames=1",
        "Idle.Frames=8\nMove.Frames=2",
        "Idle.Frames=8\nFire.Frames=2",
    ] {
        assert!(build(&text.replace("Idle.Frames=8", bad)).is_err());
    }
    let invalid_layer = INI.replacen(
        "Idle.Facings=8",
        "Idle.Facings=8\nIdle.Frames=2\nIdle.TicksMax=4",
        1,
    );
    assert!(build(&invalid_layer).is_err());
    let mut view = SceneVisuals::load(build(&text).unwrap(), &Practice, bounds).unwrap();
    let mut units = (1..=20)
        .map(|id| entity(id, tank, 0, 0))
        .collect::<Vec<_>>();
    update(&mut view, 101, &units, &[]);
    let zero = image(&view, units[0], 0);
    let mut intervals = vec![None; units.len()];
    for tick in [1, 2, 2, 3, 4] {
        for unit in &mut units {
            unit.x = tick as i64 * CELL / 16;
        }
        update(&mut view, 101 + tick, &units, &[]);
        for (&unit, slot) in units.iter().zip(&mut intervals) {
            if !Arc::ptr_eq(&image(&view, unit, 0), &zero) {
                slot.get_or_insert(tick);
            } else {
                assert!(slot.is_none());
            }
        }
    }
    for dt in 2..=4 {
        assert!(intervals.contains(&Some(dt)), "{intervals:?}");
    }
    update(&mut view, 106, &[], &[]);
    update(&mut view, 107, &units, &[]);
    for &unit in &units {
        assert!(Arc::ptr_eq(&image(&view, unit, 0), &zero));
    }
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
    let gpu = TestRenderer::new();
    use crate::{
        geometry::{self, CacheStats, StaticGeometry},
        gpu::TestRenderer,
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
    let before = gpu.render(&camera, &cached, &geometry);
    append_effects(&mut geometry, &camera, &index, &visuals, frame.frame);
    let after = gpu.render(&camera, &cached, &geometry);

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
