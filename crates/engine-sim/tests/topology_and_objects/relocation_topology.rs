// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, Layer, Position, RuntimeUnsupported, Sim,
};
use std::sync::Arc;

#[test]
fn relocation_requires_a_later_sequence_for_topology_changes() {
    let input = "\
[Entity:Caster]
Abilities=Cast
[Entity:New]
[Ability:Cast]
TriggerMode=Active
CastSteps=Capture,Land
[CastStep:Capture]
Input=Cell
CaptureArea=Group
[CastStep:Land]
Input=Cell
Effects=Eff_Relocate(TargetGroup,TargetCell),Eff_TransformEntity(Self,New)
[SearchArea:Group]
Radius=1
IndexTag=Caster";
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let compiled = compile_ini("mixed-relocation.ini", input).unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let error = match Sim::try_new_on_map(compiled.rules, houses.clone(), Arc::clone(&map)) {
        Ok(_) => panic!("mixed immediate topology accepted"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Entity(caster))
    );

    let sequenced = input.replace("Eff_TransformEntity(Self,New)", "Later")
        + "\n[Effect:Later]\nSequence=Morph\n[Effect:Morph]\nOp=Eff_TransformEntity(Self,New)\n";
    let compiled = compile_ini("sequenced-relocation.ini", &sequenced).unwrap();
    assert!(Sim::try_new_on_map(compiled.rules, houses, map).is_ok());
}

const IMPULSE_CAST: &str = "\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n\
[Locomotor:Throw]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=1\nLifetime=30\n\
[Tag:VictimTag]\n\
[Entity:Caster]\nAbilities=Cast\n\
[Entity:Victim]\nLocomotor=Walk\nTags=VictimTag\n\
[Ability:Cast]\nTriggerMode=Active\nCastSteps=Capture,Land\n\
[CastStep:Capture]\nInput=Cell\nCaptureArea=Group\n\
[CastStep:Land]\nInput=Cell\nEffects=Eff_Relocate(TargetGroup,TargetCell),ACTION\n\
[SearchArea:Group]\nRadius=0\nMaxTargets=16\nIndexTag=VictimTag\n";

fn cast_map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..9).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

#[test]
fn same_cast_stage_rejects_direct_and_named_group_impulses() {
    let impulse = "Eff_ApplyImpulse(TargetGroup,Source,0,0,2,0,Throw)";
    for (action, extra) in [
        (impulse, ""),
        (
            "Bundle",
            "[Effect:Bundle]\nSet=Kick\n[Effect:Kick]\nOp=Eff_ApplyImpulse(TargetGroup,Source,0,0,2,0,Throw)\n",
        ),
    ] {
        let ini = IMPULSE_CAST.replace("ACTION", action) + extra;
        let compiled = compile_ini("relocate-impulse-conflict.ini", &ini).unwrap();
        let caster = compiled.symbols.template("Caster").unwrap();
        let err = match Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            cast_map(),
        ) {
            Ok(_) => panic!("same-stage relocation and impulse accepted"),
            Err(err) => err,
        };
        assert!(
            err.unsupported_operations
                .contains(&RuntimeUnsupported::Entity(caster))
        );
    }
}

#[test]
fn sequential_relocation_then_impulse_does_not_leave_an_occupied_air_cell() {
    let ini = IMPULSE_CAST.replace("ACTION", "Later")
        + "[Effect:Later]\nSequence=Kick\n[Effect:Kick]\nOp=Eff_ApplyImpulse(TargetGroup,Source,0,0,2,0,Throw)\n";
    let compiled = compile_ini("relocate-impulse-sequence.ini", &ini).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        cast_map(),
    )
    .unwrap();
    let position = |x| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: victim_type,
            house: HouseId(0),
            position: position(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (caster, victim) = (ids[0], ids[1]);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    for x in [2, 4] {
        let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
        let cast = pending.id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: pending.stage,
            attempt: pending.attempt,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: AbilityTarget::Cell(CellCoord { x, y: 0 }),
        }])
        .unwrap();
    }
    assert_eq!(sim.spatial_pose(victim).unwrap().layer, Layer::Air);
    assert_eq!(sim.position(victim), Some(position(4)));
    sim.step(&[Command::Spawn {
        template: victim_type,
        house: HouseId(0),
        position: position(4),
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(victim).unwrap().layer, Layer::Ground);
    assert_ne!(sim.position(victim), Some(position(4)));
    assert!(
        sim.entities()
            .any(|id| id != victim && sim.position(id) == Some(position(4)))
    );
}
