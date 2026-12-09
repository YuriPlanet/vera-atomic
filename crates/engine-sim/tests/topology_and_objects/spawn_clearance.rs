// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{
    Command, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, Position, SceneInitError,
    SceneProblem, Sim, StepError,
};
use std::sync::Arc;
fn position(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1 << 31)),
    }
}
fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn houses() -> Vec<HouseSetup> {
    vec![HouseSetup {
        side: 0,
        alliance: 0,
    }]
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: if y == 1 || (y == 2 && x >= 4) { 3 } else { 0 },
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn spawn(template: TemplateId, at: CellCoord) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: position(at),
    }
}
fn scene_spawn(template: TemplateId, at: CellCoord) -> InitialEntitySpawn {
    InitialEntitySpawn {
        cell: at,
        template,
        house: HouseId(0),
        surface_id: 0,
        facing: 0,
        health_override: None,
    }
}
const RULES: &str = "[Locomotor:Narrow]\nMode=Ground\nSpeed=64\nSurfaces=Water\n[Locomotor:Wide]\nMode=Ground\nSpeed=64\nSurfaces=Water\nNavClearance=2\n[Entity:Narrow]\nLocomotor=Narrow\n[Entity:Wide]\nLocomotor=Wide\n[Entity:Ghost]\nLocomotor=Wide\nOccupiesCell=no\n";
#[test]
fn direct_and_initial_spawn_obey_wide_clearance_and_default_narrow() {
    let c = compile_ini("spawn-clearance.ini", RULES).unwrap();
    let narrow = c.symbols.template("Narrow").unwrap();
    let wide = c.symbols.template("Wide").unwrap();
    let ghost = c.symbols.template("Ghost").unwrap();
    let make = || Sim::try_new_on_map(c.rules.clone(), houses(), map()).unwrap();
    for template in [wide, ghost] {
        assert!(matches!(
            make().step(&[spawn(template, cell(1, 1))]),
            Err(StepError::InvalidPosition)
        ));
        let invalid = InitialScene {
            spawns: vec![scene_spawn(template, cell(1, 1))],
            ..Default::default()
        };
        assert!(matches!(
            Sim::try_start_on_map(c.rules.clone(), houses(), map(), &invalid, &[]),
            Err(SceneInitError::Spawn {
                problem: SceneProblem::InvalidFootprint(_),
                ..
            })
        ));
        let valid = InitialScene {
            spawns: vec![scene_spawn(template, cell(4, 1))],
            ..Default::default()
        };
        assert!(Sim::try_start_on_map(c.rules.clone(), houses(), map(), &valid, &[]).is_ok());
        let mut direct = make();
        direct.step(&[spawn(template, cell(4, 1))]).unwrap();
        assert_eq!(direct.entities().count(), 1);
    }
    let mut direct = make();
    direct.step(&[spawn(narrow, cell(1, 1))]).unwrap();
    assert_eq!(direct.entities().count(), 1);
    let scene = InitialScene {
        spawns: vec![scene_spawn(narrow, cell(1, 1))],
        ..Default::default()
    };
    assert!(Sim::try_start_on_map(c.rules, houses(), map(), &scene, &[]).is_ok());
}
#[test]
fn production_retries_narrow_exit_and_uses_wide_or_default_exit() {
    for (product, x, expected) in [("Wide", 1, false), ("Wide", 4, true), ("Narrow", 1, true)] {
        let ini = format!(
            "{RULES}[Entity:Factory]\nAbilities=Build\n[QueueManager:Queue]\nMode=SingleThread\nCapacity=2\nExitOffsets=Offset(0,1)\n[Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\nProduceEntity={product}\n"
        );
        let c = compile_ini("production-clearance.ini", &ini).unwrap();
        let factory = c.symbols.template("Factory").unwrap();
        let child = c.symbols.template(product).unwrap();
        let ability = c.symbols.ability("Build").unwrap();
        let mut sim = Sim::try_new_on_map(c.rules, houses(), map()).unwrap();
        sim.step(&[spawn(factory, cell(x, 0))]).unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: id,
            ability,
        }])
        .unwrap();
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.entities().any(|e| sim.template(e) == Some(child)),
            expected,
            "{product} exit {x}"
        );
        if !expected {
            assert!(!sim.production_queue(id).is_empty());
        }
    }
}
#[test]
fn explicit_footprint_surface_rule_applies_on_authored_nonzero_surface() {
    let ini = "[SurfaceSpan:Water]\nSurfaceId=7\nFrom=0,1\nTo=2,1\nHeight=2\nLandType=Water\n[Entity:WaterBlock]\nFootprint.Surfaces=Water\n[Entity:GroundBlock]\nFootprint.Surfaces=Ground\n[Entity:WaterGhost]\nOccupiesCell=no\nFootprint.Surfaces=Water\n";
    let c = compile_ini("footprint-surface.ini", ini).unwrap();
    let make = || Sim::try_new_on_map(c.rules.clone(), houses(), map()).unwrap();
    let cmd = |name: &str, x| Command::SpawnOnSurface {
        template: c.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(cell(x, 1)),
        surface_id: 7,
    };
    let mut accepted = make();
    accepted
        .step(&[cmd("WaterBlock", 0), cmd("WaterGhost", 1)])
        .unwrap();
    assert_eq!(accepted.entities().count(), 2);
    assert!(matches!(
        make().step(&[cmd("GroundBlock", 2)]),
        Err(StepError::InvalidPosition)
    ));
}
