// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str = "\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Tank]\nLocomotor=Track\nAbilities=Fire\nVitality.MaxHP=1000\n\
[Entity:Unarmed]\nLocomotor=Track\nVitality.MaxHP=1000\n\
[SearchArea:Range]\nRadius=2\n\
\
[Ability:Fire]\nSearchArea=Range\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,1)\n";

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup() -> (Sim, Symbols) {
    setup_with_rules(RULES)
}
fn setup_with_rules(rules: &str) -> (Sim, Symbols) {
    setup_with_isolated_cell(rules, None)
}
fn setup_with_isolated_cell(rules: &str, isolated: Option<CellCoord>) -> (Sim, Symbols) {
    let compiled = compile_ini("combat-movement.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: if isolated == Some(cell(x, y)) { 0 } else { 15 },
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        compiled.symbols,
    )
}
fn spawn(symbols: &Symbols, name: &str, x: i32, house: u32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, 1),
    }
}
fn move_to(entity: EntityId, target: i32) -> Command {
    Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: cell(target, 1),
        append: false,
    }
}

#[test]
fn stop_holds_the_current_straight_position_and_rejects_foreign_group_atomically() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Unarmed", 0, 0),
        spawn(&symbols, "Unarmed", 8, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(ids[0], 5)]).unwrap();
    assert_eq!(sim.position(ids[0]).unwrap().x.to_bits(), 1 << 32);
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![ids[0], ids[1]],
    }])
    .unwrap();
    assert_eq!(sim.position(ids[0]), Some(position(1, 1)));
    sim.step(&[]).unwrap();
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![ids[0]],
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    let stopped = sim.position(ids[0]).unwrap();
    assert_eq!(stopped.x.to_bits(), 2_i64 << 32);
    assert_eq!(stopped.cell_floor(), cell(2, 1));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(stopped));
    sim.step(&[spawn(&symbols, "Unarmed", 1, 0)]).unwrap();
    assert_eq!(
        sim.step(&[spawn(&symbols, "Unarmed", 2, 0)]),
        Err(engine_sim::StepError::InvalidPosition)
    );
}

#[test]
fn guard_without_post_uses_each_units_position_and_finishes_reserved_cell() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Unarmed", 0, 0),
        spawn(&symbols, "Unarmed", 4, 0),
        spawn(&symbols, "Unarmed", 8, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[move_to(ids[0], 3)]).unwrap();
    sim.step(&[Command::Guard {
        retaliate: true,
        house: HouseId(0),
        entities: vec![ids[0], ids[2]],
        target: None,
    }])
    .unwrap();
    assert_eq!(
        sim.position(ids[0]),
        Some(position(1, 1)),
        "foreign selection must reject the whole order"
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(ids[0]).unwrap().x.to_bits(), 2_i64 << 32);
    sim.step(&[Command::Guard {
        retaliate: true,
        house: HouseId(0),
        entities: vec![ids[0], ids[1]],
        target: None,
    }])
    .unwrap();
    assert_eq!(sim.position(ids[0]), Some(position(2, 1)));
    assert_eq!(sim.position(ids[1]), Some(position(4, 1)));
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(position(2, 1)));
    assert_eq!(sim.position(ids[1]), Some(position(4, 1)));
    assert!(!sim.movement_status(ids[0]).unwrap().ready);
    assert!(!sim.movement_status(ids[1]).unwrap().ready);
}

#[test]
fn attack_move_resumes_after_enemy_disappears_and_unarmed_unit_moves() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 4, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::AttackMove {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(8, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    let stopped = sim.position(ids[0]).unwrap();
    assert!(stopped.x.to_bits() < position(4, 1).x.to_bits());
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(stopped));
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(position(8, 1)));

    sim.step(&[spawn(&symbols, "Unarmed", 0, 0)]).unwrap();
    let unarmed = sim.entities().find(|&id| id != ids[0]).unwrap();
    sim.step(&[Command::AttackMove {
        house: HouseId(0),
        entities: vec![unarmed],
        target: cell(3, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unarmed), Some(position(3, 1)));
}

#[test]
fn force_attack_chases_out_of_range_and_stop_ends_chase() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 8, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(ids[0]).unwrap().x.to_bits() > position(0, 1).x.to_bits());
    assert!(sim.health(ids[1]).unwrap().0 < 1000);
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![ids[0]],
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let stopped = sim.position(ids[0]);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), stopped);
}

#[test]
fn queued_move_after_force_attack_survives_target_loss() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 8, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: cell(2, 1),
        append: true,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(position(2, 1)));
}

#[test]
fn ground_force_attack_chases_until_in_range_then_fires() {
    let rules = RULES.replace(
        "Eff_DealDamage(Target,1)",
        "Eff_SearchArea(TargetCell,BlastArea,BlastLeaf)",
    ) + "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nMaxTargets=256\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,1,Warhead=Blast)\n";
    let (mut sim, symbols) = setup_with_rules(&rules);
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 8, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Cell(cell(8, 1)),
    }])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(ids[0]).unwrap().x.to_bits() > position(0, 1).x.to_bits());
    assert!(sim.health(ids[1]).unwrap().0 < 1000);
}

#[test]
fn ground_force_chases_into_range_of_a_usable_secondary_weapon() {
    let base = RULES
        .replace("Abilities=Fire", "Abilities=DirectFire,Fire\nTags=Allowed")
        .replace(
            "SearchArea=Range\n",
            "SearchArea=Range\nSelectCondition=Cond_HasTag(Self,Allowed)\n",
        )
        .replace(
            "Eff_DealDamage(Target,1)",
            "Eff_SearchArea(TargetCell,BlastArea,BlastLeaf)",
        )
        + "[Tag:Allowed]\n[SearchArea:LongRange]\nRadius=8\n\
\
[Filter:Enemy]\nAllowRelation=Enemy\n\
[Ability:DirectFire]\nSearchArea=LongRange\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=3\nEffects=LONG_EFFECT\n\
[Tag:Marked]\n\
[Effect:DirectLeaf]\nOp=Eff_DealDamage(Target,10)\n\
[Effect:DirectSet]\nSet=DirectLeaf\n\
[Effect:DirectSequence]\nSequence=DirectLeaf\n\
[Effect:TargetArea]\nOp=Eff_SearchArea(Target,LongRange,DirectLeaf)\n\
[Effect:TargetAreaSet]\nSet=TargetArea\n\
[Effect:TargetAreaSequence]\nSequence=TargetArea\n\
[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nMaxTargets=256\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,1,Warhead=Blast)\n";
    for effect in [
        "Eff_DealDamage(Target,10)",
        "Eff_DealDamage(Target,0,Warhead=Blast)",
        "DirectSet",
        "DirectSequence",
        "Eff_SearchArea(Target,LongRange,DirectLeaf)",
        "TargetAreaSet",
        "TargetAreaSequence",
        "Eff_SetTag(Target,Marked,true)",
    ] {
        let rules = base.replace("LONG_EFFECT", effect);
        let (mut sim, symbols) = setup_with_rules(&rules);
        sim.step(&[
            spawn(&symbols, "Tank", 0, 0),
            spawn(&symbols, "Unarmed", 5, 0),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: AbilityTarget::Cell(cell(4, 1)),
        }])
        .unwrap();
        for _ in 0..16 {
            sim.step(&[]).unwrap();
        }
        assert!(
            sim.position(ids[0]).unwrap().x.to_bits() > position(0, 1).x.to_bits(),
            "{effect}"
        );
        assert!(sim.health(ids[1]).unwrap().0 < 1000, "{effect}");
    }
}

#[test]
fn guard_chases_within_post_radius_and_returns_after_target_leaves() {
    let (mut sim, symbols) = setup();
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 6, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Guard {
        retaliate: true,
        house: HouseId(0),
        entities: vec![ids[0]],
        target: Some(cell(5, 1)),
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let before = sim.position(ids[0]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![ids[1]],
        target: cell(7, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(ids[0]).unwrap().x.to_bits() > before.x.to_bits());
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![ids[1]],
        target: cell(9, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]), Some(position(5, 1)));
}

#[test]
fn force_attack_tries_reachable_neighbor_after_no_path() {
    let (mut sim, symbols) = setup_with_isolated_cell(RULES, Some(cell(6, 1)));
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 7, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    for _ in 0..50 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(ids[1]).unwrap().0 < 1000);
    assert!(sim.position(ids[0]).unwrap().x.to_bits() > position(0, 1).x.to_bits());
}

#[test]
fn guard_chases_around_an_unreachable_neighbor() {
    let rules = RULES.replace("Radius=2", "Radius=3");
    let (mut sim, symbols) = setup_with_isolated_cell(&rules, Some(cell(6, 0)));
    sim.step(&[
        spawn(&symbols, "Tank", 0, 0),
        spawn(&symbols, "Unarmed", 7, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Guard {
        retaliate: true,
        house: HouseId(0),
        entities: vec![ids[0]],
        target: Some(cell(6, 1)),
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let before = sim.position(ids[0]).unwrap();
    let health_before = sim.health(ids[1]).unwrap().0;
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![ids[1]],
        target: cell(7, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..50 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.position(ids[0]).unwrap().x.to_bits() > before.x.to_bits());
    assert!(sim.health(ids[1]).unwrap().0 < health_before);
}

#[test]
fn force_chase_keeps_its_reachable_destination_in_a_branched_corridor() {
    let rules = RULES
        .replace("SpeedPerTick=0.5", "SpeedPerTick=1")
        .replace("Radius=2", "Radius=1.5");
    let compiled = compile_ini("branched-corridor.ini", &rules).unwrap();
    let cells = [
        cell(3, 8),
        cell(4, 8),
        cell(4, 7),
        cell(4, 6),
        cell(4, 5),
        cell(5, 6),
        cell(5, 5),
        cell(5, 4),
        cell(5, 3),
        cell(4, 3),
        cell(4, 4),
        cell(3, 4),
    ];
    let map = Arc::new(
        StaticMap::from_cells(
            cells
                .into_iter()
                .map(|coord| {
                    (
                        coord,
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: if coord == cell(3, 4) { 0 } else { 15 },
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Tank").unwrap(),
            house: HouseId(0),
            position: position(3, 8),
        },
        Command::Spawn {
            template: compiled.symbols.template("Unarmed").unwrap(),
            house: HouseId(1),
            position: position(4, 4),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    let mut visited_post = false;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        visited_post |= sim
            .position(ids[0])
            .is_some_and(|position| position.cell_floor() == cell(4, 6));
    }
    assert!(visited_post, "the shooter must reach the corridor branch");
    assert!(
        sim.health(ids[1]).unwrap().0 < 1000,
        "the shooter must reach a firing position"
    );
}

#[test]
fn force_chase_after_original_move_finishes_handles_target_loss() {
    let rules = RULES
        .replace(
            "Vitality.MaxHP=1000",
            "Vitality.MaxHP=1000\nEvents=Arm,Enable",
        )
        .replace(
            "[Ability:Fire]\nSearchArea=Range",
            "[Ability:Fire]\nSearchArea=Range\nSelectCondition=Cond_HasTag(Target,Aimable)",
        )
        + "[Tag:Aimable]\n[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Enable,8)\n[Event:Enable]\nEvent=OnCustomSignal(Enable)\nEffect=Eff_SetTag(Self,Aimable,true)\n";
    let compiled = compile_ini("guarded-chase.ini", &rules).unwrap();
    let ability = compiled.symbols.ability("Fire").unwrap();
    assert_eq!(
        compiled.rules.abilities[ability.0 as usize].select_conditions,
        vec![engine_schema::ConditionOp::HasTag {
            actor: engine_schema::ActorSelector::Target,
            tag: compiled.symbols.tag("Aimable").unwrap(),
            present: true,
        }]
    );
    for during_reserved_step in [true, false] {
        let (mut sim, symbols) = setup_with_rules(&rules);
        sim.step(&[
            spawn(&symbols, "Tank", 0, 0),
            spawn(&symbols, "Unarmed", 9, 1),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[
            move_to(ids[0], 2),
            Command::ForceAttack {
                house: HouseId(0),
                entities: vec![ids[0]],
                target: AbilityTarget::Entity(ids[1]),
            },
        ])
        .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(ids[0]), Some(position(2, 1)));
        if during_reserved_step {
            for _ in 0..20 {
                sim.step(&[]).unwrap();
                if sim.position(ids[0]).unwrap().x.to_bits() > position(2, 1).x.to_bits() {
                    break;
                }
            }
            assert_eq!(sim.position(ids[0]).unwrap().x.to_bits(), 3_i64 << 32);
        } else {
            for _ in 0..30 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.position(ids[0]), Some(position(7, 1)));
        }
        sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
        let stopped = sim.position(ids[0]).unwrap();
        if during_reserved_step {
            assert_eq!(stopped, position(3, 1));
        }
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(ids[0]), Some(stopped));
    }
}
