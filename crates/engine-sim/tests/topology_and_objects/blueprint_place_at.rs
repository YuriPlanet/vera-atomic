// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, Command, HouseId, HouseSetup, Position,
    PresentationEvent, ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str = "\
[Counter:Credits]
Scope=House
Min=0
Max=100
Initial=50
[Counter:Placed]
Scope=House
Min=0
Max=10
Initial=0
[Counter:PaidNotice]
Scope=House
Min=0
Max=10
Initial=0
[Counter:After]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Plan]
Blueprint=yes
Footprint=Offset(0,0),Offset(1,0)
Abilities=Place
[Entity:Block]
[Ability:Place]
TriggerMode=Active
CostMode=PayOnCast
Cost=Credits(10)
CastSteps=Choose
[CastStep:Choose]
Input=Cell
Effects=PlaceSet,Follow
[Effect:PlaceSet]
Set=Placement,MarkPlaced
[Effect:Placement]
Op=Eff_PlaceBlueprintAt(Self,TargetCell)
[Effect:MarkPlaced]
Op=Eff_AddCounter(OwnerHouse,Placed,1)
[Effect:Follow]
Sequence=FollowLeaf
[Effect:FollowLeaf]
Op=Eff_AddCounter(OwnerHouse,After,1)
[Event:PaymentNotice]
Global=yes
Event=OnCounterChanged(Credits)
Effect=Eff_AddCounter(OwnerHouse,PaidNotice,1)
";

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(template: TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: position(x, y),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: if (x, y) == (4, 3) { 2 } else { 0 },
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
fn buildings_and_blueprints_cannot_occupy_water() {
    let compiled = compile_ini("blueprint-water.ini", INI).unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let building = compiled.symbols.template("Block").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let water = TerrainCell {
        land_type: 3,
        ..terrain
    };
    let world = Arc::new(
        StaticMap::from_cells(vec![
            (CellCoord { x: 0, y: 0 }, terrain),
            (CellCoord { x: 1, y: 0 }, terrain),
            (CellCoord { x: 2, y: 0 }, water),
        ])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[spawn(plan, 0, 0)]).unwrap();
    let blueprint = sim.entities().next().unwrap();
    assert!(
        !sim.preview_blueprint_at(HouseId(0), blueprint, CellCoord { x: 1, y: 0 })
            .unwrap()
            .valid
    );
    assert!(matches!(
        sim.step(&[spawn(building, 2, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
}

#[test]
fn occupied_target_retries_same_cast_and_commits_placement_and_payment_together() {
    let compiled = compile_ini("blueprint-place-at.ini", INI).unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let block = compiled.symbols.template("Block").unwrap();
    let place = compiled.symbols.ability("Place").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let placed = compiled.symbols.counter("Placed").unwrap();
    let notice = compiled.symbols.counter("PaidNotice").unwrap();
    let after = compiled.symbols.counter("After").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(plan, 1, 1)]).unwrap();
    let blueprint = sim.entities().next().unwrap();
    let target = CellCoord { x: 4, y: 3 };
    assert!(
        sim.preview_blueprint_at(HouseId(0), blueprint, target)
            .unwrap()
            .valid
    );
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: blueprint.into(),
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(blueprint).into_iter().next().unwrap().id;
    sim.step(&[
        spawn(block, 5, 3),
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: blueprint.into(),
            cast,
            target: AbilityTarget::Cell(target),
        },
    ])
    .unwrap();
    let blocker = sim
        .entities()
        .find(|&id| sim.template(id) == Some(block))
        .unwrap();
    let waiting = sim.cast_sessions(blueprint).into_iter().next().unwrap();
    assert_eq!(waiting.id, cast);
    assert_eq!(waiting.stage, 0);
    assert!(waiting.selected.is_none());
    assert_eq!(sim.position(blueprint), Some(position(1, 1)));
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(true));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(50)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), placed), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), notice), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), after), Some(0));
    assert!(
        !sim.presentation_events()
            .iter()
            .any(|event| matches!(event, PresentationEvent::BlueprintPlaced { .. }))
    );

    sim.step(&[
        Command::Despawn { entity: blocker },
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: waiting.attempt,
            house: HouseId(0),
            caster: blueprint.into(),
            cast,
            target: AbilityTarget::Cell(target),
        },
    ])
    .unwrap();
    assert!(sim.cast_sessions(blueprint).into_iter().next().is_none());
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(false));
    assert_eq!(sim.position(blueprint), Some(position(4, 3)));
    assert_eq!(
        sim.spatial_pose(blueprint).unwrap().z,
        engine_math::terrain_level_z(2)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(40)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), placed), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), notice), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), after), Some(1));
    assert_eq!(sim.presentation_events().iter().filter(|event| matches!(event,
        PresentationEvent::BlueprintPlaced { entity, pose, .. } if *entity == blueprint && pose.position == position(4, 3)
    )).count(), 1);
    assert_eq!(sim.teleport_seq(blueprint), Some(1));
    sim.step(&[spawn(plan, 0, 0)]).unwrap();
    let another = sim.entities().find(|&id| id != blueprint).unwrap();
    assert!(
        !sim.preview_blueprint_at(HouseId(0), another, target)
            .unwrap()
            .valid
    );
}

#[test]
fn stale_caster_cannot_place_a_reused_slot() {
    let compiled = compile_ini("blueprint-place-at.ini", INI).unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let place = compiled.symbols.ability("Place").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(plan, 1, 1)]).unwrap();
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: old.into(),
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(old).into_iter().next().unwrap().id;
    sim.step(&[Command::Despawn { entity: old }, spawn(plan, 2, 2)])
        .unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(replacement, old);
    assert_eq!(replacement.to_wire() as u32, old.to_wire() as u32);
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(old),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 4, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.position(replacement), Some(position(2, 2)));
    assert_eq!(sim.is_blueprint_pending(replacement), Some(true));
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::InvalidCaster)
    );
}

#[test]
fn target_cell_effect_rejects_missing_or_deferred_target_context() {
    let deferred = INI.replace(
        "Op=Eff_PlaceBlueprintAt(Self,TargetCell)",
        "Sequence=Deferred\n[Effect:Deferred]\nOp=Eff_PlaceBlueprintAt(Self,TargetCell)",
    );
    let wrong_input = INI.replace("Input=Cell", "Input=Entity");
    let wrong_destination = INI.replace("Self,TargetCell", "Self,RallyPoint");
    let unbound_target = INI.replace("Self,TargetCell", "Target,TargetCell");
    for text in [&deferred, &wrong_input, &wrong_destination, &unbound_target] {
        let compiled = compile_ini("unsupported-placement.ini", text).unwrap();
        assert!(
            Sim::try_new_on_map(
                compiled.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0
                }],
                map(),
            )
            .is_err()
        );
    }

    // Both bound actors remain supported inside a named Set.
    let source = INI.replace("Self,TargetCell", "Source,TargetCell");
    let compiled = compile_ini("source-placement.ini", &source).unwrap();
    assert!(
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map(),
        )
        .is_ok()
    );
}

#[test]
fn mixed_surface_footprint_commits_only_after_full_validation() {
    let ini = INI.replace(
        "Footprint=Offset(0,0),Offset(1,0)",
        "Footprint=Offset(0,0),Offset(1,0)\nFootprint.Surfaces=Ground|Water",
    ) + "\n[Entity:Wide]\nFootprint=Offset(0,0),Offset(1,0)\nFootprint.Surfaces=Ground|Water\n[Entity:WaterBlock]\nFootprint.Surfaces=Water\n[Locomotor:Boat]\nMode=Ground\nSpeedPerTick=1\nSurfaces=Water\n[Entity:Boat]\nLocomotor=Boat\n";
    let compiled = compile_ini("mixed-footprint.ini", &ini).unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let wide = compiled.symbols.template("Wide").unwrap();
    let block = compiled.symbols.template("Block").unwrap();
    let water_block = compiled.symbols.template("WaterBlock").unwrap();
    let boat = compiled.symbols.template("Boat").unwrap();
    let place = compiled.symbols.ability("Place").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let placed = compiled.symbols.counter("Placed").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let water = TerrainCell {
        land_type: 3,
        ..terrain
    };
    let blocked = TerrainCell {
        blocked: true,
        ..water
    };
    let map = Arc::new(
        StaticMap::from_cells(vec![
            (CellCoord { x: 0, y: 0 }, terrain),
            (CellCoord { x: 1, y: 0 }, terrain),
            (CellCoord { x: 2, y: 0 }, water),
            (CellCoord { x: 3, y: 0 }, terrain),
            (CellCoord { x: 4, y: 0 }, blocked),
            (CellCoord { x: 5, y: 0 }, water),
        ])
        .unwrap(),
    );
    let make_sim = || {
        Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::clone(&map),
        )
        .unwrap()
    };

    // An invalid trusted spawn halts the simulation, so each rejection gets
    // its own instance. Blueprint rejection below checks the live transaction.
    assert!(matches!(
        make_sim().step(&[spawn(wide, 3, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
    assert!(matches!(
        make_sim().step(&[spawn(boat, 0, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
    let mut direct = make_sim();
    direct.step(&[spawn(boat, 5, 0)]).unwrap();
    direct.step(&[spawn(wide, 1, 0)]).unwrap();
    assert!(matches!(
        direct.step(&[spawn(water_block, 2, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
    let mut direct_ground = make_sim();
    direct_ground.step(&[spawn(wide, 1, 0)]).unwrap();
    assert!(matches!(
        direct_ground.step(&[spawn(block, 1, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));

    let mut sim = make_sim();
    sim.step(&[spawn(plan, 0, 0)]).unwrap();
    let blueprint = sim.entities().next().unwrap();
    let invalid = CellCoord { x: 3, y: 0 };
    let valid = CellCoord { x: 1, y: 0 };
    assert!(
        !sim.preview_blueprint_at(HouseId(0), blueprint, invalid)
            .unwrap()
            .valid
    );
    assert!(
        sim.preview_blueprint_at(HouseId(0), blueprint, valid)
            .unwrap()
            .valid
    );
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: blueprint.into(),
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(blueprint)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: blueprint.into(),
        cast,
        target: AbilityTarget::Cell(invalid),
    }])
    .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(50)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), placed), Some(0));
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(true));
    sim.step(&[spawn(block, 3, 0)]).unwrap(); // rejection reserved no first cell
    let blocker = sim
        .entities()
        .find(|&id| sim.template(id) == Some(block))
        .unwrap();
    sim.step(&[
        Command::Despawn { entity: blocker },
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: sim.cast_session(blueprint, cast).unwrap().attempt,
            house: HouseId(0),
            caster: blueprint.into(),
            cast,
            target: AbilityTarget::Cell(valid),
        },
    ])
    .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(40)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), placed), Some(1));
    assert_eq!(sim.is_blueprint_pending(blueprint), Some(false));
    // Check the water claim on the placed blueprint as the final trusted command.
    assert!(matches!(
        sim.step(&[spawn(water_block, 2, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    ));
}

#[test]
fn footprint_surface_policy_rejects_unsupported_input() {
    for surfaces in ["Air", "Ground|Air", "Water|Water", "Bogus"] {
        assert!(
            compile_ini(
                "bad-surfaces.ini",
                &format!("[Entity:E]\nFootprint.Surfaces={surfaces}\n")
            )
            .is_err()
        );
    }
    let no_map = compile_ini("no-map.ini", "[Entity:E]\nFootprint.Surfaces=Water\n").unwrap();
    assert!(Sim::try_new(no_map.rules, 1).is_err());
    let ini = "[Locomotor:L]\nMode=Ground\nSpeedPerTick=1\n[Entity:E]\nLocomotor=L\nFootprint.Surfaces=Water\n";
    let compiled = compile_ini("moving-footprint.ini", ini).unwrap();
    assert!(
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map()
        )
        .is_err()
    );
}

#[test]
fn mixed_surface_transform_checks_the_entire_destination() {
    let ini = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=50\n[Entity:Old]\nAbilities=Morph\n[Entity:New]\nFootprint=Offset(0,0),Offset(1,0)\nFootprint.Surfaces=Ground|Water\n[Ability:Morph]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nEffects=Eff_TransformEntity(Self,New)\n";
    let compiled = compile_ini("mixed-transform.ini", ini).unwrap();
    let old = compiled.symbols.template("Old").unwrap();
    let new = compiled.symbols.template("New").unwrap();
    let ability = compiled.symbols.ability("Morph").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let land = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let water = TerrainCell {
        land_type: 3,
        ..land
    };
    let blocked = TerrainCell {
        blocked: true,
        ..water
    };
    let world = Arc::new(
        StaticMap::from_cells(vec![
            (CellCoord { x: 0, y: 0 }, land),
            (CellCoord { x: 1, y: 0 }, water),
            (CellCoord { x: 2, y: 0 }, land),
            (CellCoord { x: 3, y: 0 }, blocked),
        ])
        .unwrap(),
    );
    for (x, expected, balance) in [(0, new, 40), (2, old, 50)] {
        let mut sim = Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::clone(&world),
        )
        .unwrap();
        sim.step(&[spawn(old, x, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: entity.into(),
            ability,
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.entities().any(|id| sim.template(id) == Some(expected)));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(balance)
        );
    }
}
