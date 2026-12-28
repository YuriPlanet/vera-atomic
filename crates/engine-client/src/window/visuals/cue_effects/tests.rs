// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::{
    scenario::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{Layer, fx::Pose};
use engine_sim::{Command, HouseId, Position};

fn real_impact(lethal: bool) -> Vec<Cue> {
    let cells = (-3..=5)
        .flat_map(|x| {
            (-3..=5).map(move |y| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut text = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/combat.ini"
    ))
    .to_owned();
    if lethal {
        text = text.replace(
            "[Entity:FlightTarget]\r\nVitality.MaxHP=100",
            "[Entity:FlightTarget]\r\nVitality.MaxHP=40",
        );
        text = text.replace(
            "[Entity:FlightTarget]\nVitality.MaxHP=100",
            "[Entity:FlightTarget]\nVitality.MaxHP=40",
        );
        assert!(text.contains("Vitality.MaxHP=40"));
    }
    let rules = RuleLayerFile::new("combat.ini".into(), text);
    let scene = SceneFile::parse("scene.ini", "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n[Spawn:Target]\nTemplate=FlightTarget\nHouse=1\nCell=2,0\n").unwrap();
    let mut host = ScenarioSession::from_map_with_scene(map, Some(&rules), &scene)
        .unwrap()
        .host;
    host.enable_presentation();
    let spawn = Command::Spawn {
        template: host.symbols().template("CombatShooter").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let mut events = Vec::new();
    for step in 0..12 {
        host.step(if step == 0 {
            std::slice::from_ref(&spawn)
        } else {
            &[]
        })
        .unwrap();
        events.extend(host.snapshot().transient_fx.cues);
    }
    events
}

#[test]
fn committed_impact_flares_merge_using_target_and_projectile_handles() {
    for lethal in [false, true] {
        let events = real_impact(lethal);
        let arrival = events
            .iter()
            .find(|cue| matches!(cue.kind, CueKind::ProjectileArrived { .. }))
            .unwrap();
        let damage = events
            .iter()
            .find(|cue| matches!(cue.kind, CueKind::DamageApplied { .. }))
            .unwrap();
        let CueKind::ProjectileArrived {
            contact_land,
            projectile,
            target: Some(target),
            pose: impact,
            ..
        } = arrival.kind
        else {
            panic!("targeted arrival")
        };
        let CueKind::DamageApplied {
            entity,
            pose: Some(victim),
            ..
        } = damage.kind
        else {
            panic!("damage")
        };
        assert_eq!(
            (arrival.frame, target, impact.position),
            (damage.frame, entity, victim.position)
        );
        assert_eq!(contact_land, Some(0));
        assert_ne!(impact.layer, victim.layer);
        assert!(events.iter().any(|cue| cue.frame == arrival.frame && matches!(cue.kind, CueKind::EntityDestroyed { entity, pose: Some(pose), .. } if entity == projectile && pose == impact)));
        assert_eq!(
            events.iter().any(|cue| cue.frame == arrival.frame
                && matches!(cue.kind, CueKind::EntityDestroyed { entity, .. } if entity == target)),
            lethal
        );
        let map = StaticMap::from_cells(vec![
            (
                CellCoord { x: 0, y: 0 },
                TerrainCell {
                    ramp: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                    land_type: 0,
                },
            ),
            (
                CellCoord { x: 4, y: 4 },
                TerrainCell {
                    ramp: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                    land_type: 0,
                },
            ),
        ])
        .unwrap();
        let mut visuals = SceneVisuals::new(map.bounds());
        let frame = RenderFramePacket {
            frame: arrival.frame,
            ..Default::default()
        };
        let same_frame: Vec<_> = events
            .into_iter()
            .filter(|cue| cue.frame == frame.frame)
            .collect();
        visuals.update(&frame, &same_frame, &[]).unwrap();
        assert_eq!(
            visuals
                .effects()
                .iter()
                .filter(|effect| matches!(effect.shape, Shape::Flare { .. }))
                .count(),
            1,
            "lethal={lethal}"
        );
    }
}

fn fake_arrival(frame: u64, projectile: u64, target: Option<u64>, position: Point) -> Cue {
    Cue {
        frame,
        sequence: projectile as u32,
        kind: CueKind::ProjectileArrived {
            contact_land: None,
            projectile: Handle(projectile),
            template: 0,
            pose: Pose {
                position,
                layer: Layer::Air,
                surface_id: 0,
            },
            target: target.map(Handle),
        },
    }
}
fn fake_damage(frame: u64, entity: u64, position: Point) -> Cue {
    Cue {
        frame,
        sequence: 100,
        kind: CueKind::DamageApplied {
            hit: engine_render_proto::fx::Hit {
                alerts_owner: true,
                alerts_ally: false,
                warhead: None,
                previous: 10,
                current: 9,
                maximum: 10,
            },
            entity: Handle(entity),
            template: 1,
            pose: Some(Pose {
                position,
                layer: Layer::Ground,
                surface_id: 0,
            }),
        },
    }
}
fn fake_death(frame: u64, entity: u64, pose: Pose) -> Cue {
    Cue {
        frame,
        sequence: 101,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
            entity: Handle(entity),
            template: 1,
            pose: Some(pose),
            warhead: None,
        },
    }
}

#[test]
fn overlap_requires_unique_complete_identity_position_and_frame() {
    let point = Point {
        x: 1 << 32,
        y: 1 << 32,
        z: 0,
    };
    let arrival = fake_arrival(4, 20, Some(8), point);
    let damage = fake_damage(4, 8, point);
    let projectile_death = fake_death(
        4,
        20,
        Pose {
            position: point,
            layer: Layer::Air,
            surface_id: 0,
        },
    );
    let kept = |cues: &[Cue]| {
        overlap::suppressed(cues, |_| true, |_| true)
            .into_iter()
            .filter(|skip| !skip)
            .count()
    };
    assert_eq!(kept(&[arrival, damage, projectile_death]), 1);
    assert_eq!(
        kept(&[damage, arrival]),
        2,
        "a preceding independent damage is not merged into a later arrival"
    );
    assert_eq!(
        kept(&[projectile_death, arrival]),
        2,
        "a preceding death is not caused by a later arrival"
    );
    let later_damage = Cue {
        sequence: 10,
        ..damage
    };
    assert_eq!(
        kept(&[arrival, later_damage]),
        2,
        "contradictory sequence numbers are ambiguous"
    );
    assert_eq!(
        kept(&[
            arrival,
            fake_arrival(4, 21, Some(8), point),
            damage,
            projectile_death
        ]),
        3,
        "distinct simultaneous projectiles remain independent"
    );
    assert_eq!(kept(&[arrival, fake_damage(5, 8, point)]), 2, "cross-frame");
    assert_eq!(
        kept(&[arrival, fake_damage(4, 8 + (1 << 32), point)]),
        2,
        "generation matters"
    );
    assert_eq!(
        kept(&[
            arrival,
            fake_damage(
                4,
                8,
                Point {
                    x: point.x + 1,
                    ..point
                }
            )
        ]),
        2,
        "position must match exactly"
    );
    assert_eq!(
        kept(&[fake_arrival(4, 20, None, point), damage]),
        2,
        "no target is ambiguous"
    );
    assert_eq!(
        kept(&[arrival, fake_damage(4, 9, point)]),
        2,
        "splash victim remains independent"
    );
    let unrelated = fake_death(
        4,
        8,
        Pose {
            position: point,
            layer: Layer::Subterranean,
            surface_id: 0,
        },
    );
    assert_eq!(
        kept(&[arrival, damage, unrelated]),
        3,
        "different target poses are ambiguous"
    );
}

#[test]
fn authored_arrival_is_evidence_without_being_suppressed() {
    let point = Point {
        x: 1 << 32,
        y: 1 << 32,
        z: 0,
    };
    let arrival = fake_arrival(4, 20, Some(8), point);
    let damage = fake_damage(4, 8, point);
    let projectile_death = fake_death(
        4,
        20,
        Pose {
            position: point,
            layer: Layer::Air,
            surface_id: 0,
        },
    );
    let cues = [arrival, damage, projectile_death];
    let skipped = overlap::suppressed(
        &cues,
        |cue| !matches!(cue.kind, CueKind::ProjectileArrived { .. }),
        |_| true,
    );
    assert_eq!(skipped, [false, false, true]);
}

#[test]
fn authored_impact_and_configured_effects_survive_fallback_deduplication() {
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    use std::sync::Arc;
    struct Source;
    impl ArchiveSource for Source {
        fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
            let bytes = match name {
                "anim.pal" => vec![63; 768],
                "anim.shp" => {
                    let mut bytes: Vec<u8> = [0_u16, 1, 1, 2]
                        .into_iter()
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    for offset in [56_u32, 57] {
                        bytes.extend([0_u16, 0, 1, 1].into_iter().flat_map(u16::to_le_bytes));
                        bytes.extend_from_slice(&[0; 12]);
                        bytes.extend_from_slice(&offset.to_le_bytes());
                    }
                    bytes.extend([1, 2]);
                    bytes
                }
                _ => return Ok(None),
            };
            Ok(Some(Arc::<[u8]>::from(bytes).into()))
        }
    }
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Shell]\n").unwrap();
    let text = "[Animation:Hit]\nImage=anim.shp\nPalette=anim.pal\nFrames=2\nTicksPerFrame=1\n\
[AnimationBinding:Hit]\nTrigger=ProjectileArrived\nSubject=Shell\nAnimList=Hit\n\
[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nParticle.Trigger=DamageApplied\nParticle.Count=2\n\
[VisualEffects:Tank]\nLight.Trigger=DamageApplied\nLight.Radius=256\nLight.Ticks=12\n";
    let config = VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 1, y: 1 },
        TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        },
    )])
    .unwrap();
    let mut scene = SceneVisuals::load(config, &Source, map.bounds()).unwrap();
    let point = Point {
        x: 1 << 32,
        y: 1 << 32,
        z: 0,
    };
    let mut arrival = fake_arrival(4, 20, Some(8), point);
    let mut damage = fake_damage(4, 8, point);
    if let CueKind::ProjectileArrived {
        ref mut template, ..
    } = arrival.kind
    {
        *template = rules.symbols.template("Shell").unwrap().0;
    }
    if let CueKind::DamageApplied {
        ref mut template, ..
    } = damage.kind
    {
        *template = rules.symbols.template("Tank").unwrap().0;
    }
    let death = fake_death(
        4,
        20,
        Pose {
            position: point,
            layer: Layer::Air,
            surface_id: 0,
        },
    );
    scene
        .update(
            &RenderFramePacket {
                frame: 4,
                ..Default::default()
            },
            &[arrival, damage, death],
            &[],
        )
        .unwrap();
    assert_eq!(scene.sprites.instances.len(), 1, "authored SHP remains");
    assert_eq!(
        scene
            .effects()
            .iter()
            .filter(|e| matches!(e.shape, Shape::Flare { .. }))
            .count(),
        1
    );
    assert_eq!(
        scene
            .effects()
            .iter()
            .filter(|e| matches!(e.shape, Shape::Particle { .. }))
            .count(),
        2
    );
    assert_eq!(
        scene
            .impact_lights(&RenderFramePacket {
                frame: 4,
                ..Default::default()
            })
            .len(),
        1
    );
}
