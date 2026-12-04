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
        caster: blueprint,
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(blueprint).into_iter().next().unwrap().id;
    sim.step(&[
        spawn(block, 5, 3),
        Command::SelectAbilityTarget {
            house: HouseId(0),
            caster: blueprint,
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
            house: HouseId(0),
            caster: blueprint,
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
        caster: old,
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
        house: HouseId(0),
        caster: old,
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
