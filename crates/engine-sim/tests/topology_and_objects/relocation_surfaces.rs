// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

#[test]
fn ini_relocation_rejects_illegal_members_and_allows_a_valid_retry() {
    let ini = "\
[Tag:Picked]\n\
[Locomotor:Ground]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Road(0)\n\
[Locomotor:Amphibious]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
[Entity:Caster]\nAbilities=Cast\n\
[Entity:Amphibian]\nLocomotor=Amphibious\nTags=Picked\n\
[Entity:GroundUnit]\nLocomotor=Ground\nTags=Picked\n\
[SearchArea:Group]\nRadius=1\nMaxTargets=2\nIndexTag=Picked\n\
[Ability:Cast]\nTriggerMode=Active\nCastSteps=Capture,Move\n\
[CastStep:Capture]\nInput=Cell\nCaptureArea=Group\n\
[CastStep:Move]\nInput=Cell\nEffects=Eff_Relocate(TargetGroup,TargetCell)\n";
    let compiled = compile_ini("relocation-surfaces.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..10)
                .map(|x| {
                    let land_type = match x {
                        4 | 5 | 8 => 3,
                        7 => 1,
                        _ => 0,
                    };
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let commands: Vec<_> = ["Caster", "Amphibian", "GroundUnit"]
        .iter()
        .enumerate()
        .map(|(x, name)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: position(x as i32),
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert_eq!(entities.len(), 3);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: entities[0].into(),
        ability: compiled.symbols.ability("Cast").unwrap(),
    }])
    .unwrap();
    let cast = sim
        .cast_sessions(entities[0])
        .into_iter()
        .next()
        .unwrap()
        .id;
    let select = |sim: &mut Sim, x| {
        let pending = sim.cast_session(entities[0], cast).unwrap();
        sim.step(&[Command::SelectAbilityTarget {
            stage: pending.stage,
            attempt: pending.attempt,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(entities[0]),
            cast,
            target: AbilityTarget::Cell(CellCoord { x, y: 0 }),
        }])
        .unwrap();
    };
    select(&mut sim, 1);
    assert_eq!(
        sim.cast_sessions(entities[0])
            .into_iter()
            .next()
            .unwrap()
            .captured
            .len(),
        2
    );
    for x in [4, 6] {
        select(&mut sim, x);
        assert_eq!(sim.position(entities[1]), Some(position(1)));
        assert_eq!(sim.position(entities[2]), Some(position(2)));
        assert_eq!(
            sim.cast_sessions(entities[0])
                .into_iter()
                .next()
                .unwrap()
                .stage,
            1
        );
    }
    select(&mut sim, 8);
    assert_eq!(sim.position(entities[1]), Some(position(8)));
    assert_eq!(sim.position(entities[2]), Some(position(9)));
    assert!(sim.cast_sessions(entities[0]).into_iter().next().is_none());
}
