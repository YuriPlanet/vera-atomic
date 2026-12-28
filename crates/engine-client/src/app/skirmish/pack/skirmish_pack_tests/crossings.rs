// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, SurfaceCell, SurfaceId, SurfaceNode, SurfaceSection, TerrainCell};
use engine_sim::{HouseSetup, ScopeTarget, Sim};
use std::sync::Arc;

#[test]
fn skirmish_pack_section_break_and_engineer_repair() {
    for blocked in [false, true] {
        exercise_section(blocked);
    }
}
fn exercise_section(blocked: bool) {
    let (pack, _) = compile_skirmish_pack();
    let s = &pack.symbols;
    let floor = TerrainCell {
        height: 0,
        blocked: false,
        ramp: 0,
        land_type: 0,
        edges: 15,
    };
    let cell = |x, y| CellCoord { x, y };
    let surface = SurfaceId(1);
    let node = |x, y| SurfaceNode {
        cell: cell(x, y),
        surface,
    };
    let map = StaticMap::from_cells(
        (0..20)
            .flat_map(|x| {
                (0..20).map(move |y| {
                    (
                        cell(x, y),
                        TerrainCell {
                            blocked: blocked && x == 10 && y == 8,
                            ..floor
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
    .with_topology(
        (7..=9)
            .map(|y| SurfaceCell {
                node: node(10, y),
                terrain: TerrainCell { height: 4, ..floor },
            })
            .collect(),
        vec![],
    )
    .unwrap()
    .with_sections(
        vec![SurfaceSection {
            surface,
            first: cell(10, 7),
            last: cell(10, 9),
            enabled: true,
        }],
        vec![(cell(5, 6), surface)],
    )
    .unwrap();
    let scene = engine_sim::InitialScene {
        spawns: vec![engine_sim::InitialEntitySpawn {
            cell: cell(10, 8),
            template: s.template("Terrain_SectionAnchor").unwrap(),
            house: HouseId(2),
            surface_id: 0,
            facing: 0,
            health_override: None,
        }],
        ..Default::default()
    };
    let mut sim = Sim::try_start_on_map(
        pack.rules.clone(),
        (0..3)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect(),
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let anchor = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("Terrain_SectionAnchor"))
        .unwrap();
    let hut = spawn_template(&mut sim, s, "CABHUT", HouseId(2), 5, 6);
    sim.set_presentation_enabled(true);
    let engineer = spawn_template(&mut sim, s, "ENGINEER", PLAYER, 4, 6);
    let tank = spawn_template(&mut sim, s, "HTNK", PLAYER, 6, 8);
    let under = spawn_template(&mut sim, s, "MTNK", PLAYER, 10, 9);
    assert_eq!(sim.context_cast(PLAYER, engineer, hut), None);
    for cycle in 0..2 {
        sim.step(&[Command::SpawnOnSurface {
            house: PLAYER,
            template: s.template("MTNK").unwrap(),
            position: cell_pos(10, 7),
            surface_id: 1,
        }])
        .unwrap();
        let on = sim
            .entities()
            .find(|&id| sim.spatial_pose(id).is_some_and(|p| p.surface_id == 1))
            .unwrap();
        for _ in 0..2400 {
            if !sim.surface_enabled(node(10, 8)) {
                break;
            }
            sim.step(&[Command::ForceAttack {
                house: PLAYER,
                entities: vec![tank],
                target: if cycle == 0 {
                    AbilityTarget::Cell(cell(10, 8))
                } else {
                    AbilityTarget::Surface(engine_sim::SurfaceTarget {
                        node: node(10, 8),
                        position: cell_pos(10, 8),
                    })
                },
            }])
            .unwrap();
        }
        assert!(
            !sim.surface_enabled(node(10, 8)),
            "cycle {cycle} blocked {blocked} damage {:?} hp {:?}, {:?}",
            sim.counter(
                ScopeTarget::Entity(anchor),
                s.counter("Terrain_SectionDamage").unwrap()
            ),
            sim.health(anchor),
            sim.diagnostics().first()
        );
        assert!(!sim.is_alive(on));
        assert!(sim.is_alive(under));
        let e = if cycle == 0 {
            engineer
        } else {
            spawn_template(&mut sim, s, "ENGINEER", PLAYER, 4, 6)
        };
        assert_eq!(
            sim.context_cast(PLAYER, e, hut),
            s.ability("Engineer_RestoreBridge")
        );
        sim.step(&[mechanics::request(s, e, "Engineer_RestoreBridge")])
            .unwrap();
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: e.into(),
            cast: sim.cast_sessions(e)[0].id,
            target: AbilityTarget::Entity(hut),
        }])
        .unwrap();
        assert!(sim.is_alive(e));
        assert!(!sim.surface_enabled(node(10, 8)));
        let restored = |sim: &Sim, house| {
            sim.notices(house)
                .filter(|n| n.anchor == hut && Some(n.tag) == s.tag("Economy_BridgeRestored"))
                .count()
        };
        assert_eq!(restored(&sim, PLAYER), 0);
        for _ in 0..64 {
            if !sim.is_alive(e) {
                break;
            }
            assert!(!sim.surface_enabled(node(10, 8)));

            sim.step(&[]).unwrap();
        }
        assert!(sim.surface_enabled(node(10, 8)));
        assert!(!sim.is_alive(e));
        assert_eq!(restored(&sim, PLAYER), 1);
        assert_eq!(restored(&sim, HouseId(2)), 0);
        assert!(
            sim.notices(PLAYER)
                .any(|n| n.anchor == hut && Some(n.tag) == s.tag("Economy_BuildingRenovated"))
        );
    }
}
