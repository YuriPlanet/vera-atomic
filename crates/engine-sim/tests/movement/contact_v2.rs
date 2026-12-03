// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, ScopeTarget, Sim};
use std::sync::Arc;

fn world(width: i32, height: i32, blocked: &[(i32, i32)]) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            coord(x, y),
                            TerrainCell {
                                land_type: 0,
                                height: 0,
                                blocked: blocked.contains(&(x, y)),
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
fn teleport_uses_atomic_occupancy_and_presentation_discontinuity() {
    let ini = "[Locomotor:Warp]\nMode=Teleport\n[Entity:Unit]\nLocomotor=Warp\nComponents=Transform,CommandQueue\n";
    let compiled = compile_ini("teleport.ini", ini).unwrap();
    let unit_type = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(6, 1, &[(2, 0)]),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[Command::Spawn {
        template: unit_type,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    let before = sim.teleport_seq(unit);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(5, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(unit), Some(position(5, 0)));
    assert_ne!(sim.teleport_seq(unit), before);
    sim.step(&[Command::Spawn {
        template: unit_type,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    assert!(
        sim.entities()
            .any(|id| id != unit && sim.position(id) == Some(position(0, 0)))
    );
}

#[test]
fn frozen_teleport_waits_and_executes_once_after_the_status_is_removed() {
    let ini = "\
[Counter:Gate]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Status:Frozen]\nModifiers=MoveSpeed(0)\n\
[Locomotor:Warp]\nMode=Teleport\n\
[Event:Thaw]\nEvent=OnCounterChanged(Gate)\nEffect=Eff_RemoveStatus(Self,Frozen)\n\
[Entity:Unit]\nLocomotor=Warp\nComponents=Transform,CommandQueue,Counters,EcaHost\nCounters=Gate\nStatuses=Frozen\nEvents=Thaw\n";
    let compiled = compile_ini("frozen-teleport.ini", ini).unwrap();
    let unit_type = compiled.symbols.template("Unit").unwrap();
    let gate = compiled.symbols.counter("Gate").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(6, 1, &[]),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    sim.step(&[Command::Spawn {
        template: unit_type,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(5, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(unit), Some(position(0, 0)));
    assert_eq!(sim.teleport_seq(unit), Some(0));
    assert!(!sim.movement_status(unit).unwrap().ready);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(unit),
        counter: gate,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.position(unit), Some(position(5, 0)));
    assert_eq!(sim.teleport_seq(unit), Some(1));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.teleport_seq(unit), Some(1));
    assert!(sim.movement_status(unit).unwrap().ready);
}

#[test]
fn teleport_destination_never_overlaps_a_multi_cell_footprint() {
    let ini = "[Locomotor:Warp]\nMode=Teleport\n[Entity:Unit]\nLocomotor=Warp\nComponents=Transform,CommandQueue\n[Entity:Block]\nFootprint=Rect(2,2)\n";
    let compiled = compile_ini("teleport-footprint.ini", ini).unwrap();
    let unit_type = compiled.symbols.template("Unit").unwrap();
    let block_type = compiled.symbols.template("Block").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(7, 4, &[]),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: unit_type,
            house: HouseId(0),
            position: position(0, 1),
        },
        Command::Spawn {
            template: block_type,
            house: HouseId(0),
            position: position(3, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: coord(3, 1),
        append: false,
    }])
    .unwrap();
    assert!(sim.is_alive(ids[1]));
    assert!(
        ![coord(3, 1), coord(4, 1), coord(3, 2), coord(4, 2)]
            .contains(&sim.position(ids[0]).unwrap().cell_floor())
    );
}

fn mixed_teleport_walk_reservation(first_is_teleport: bool) {
    let ini = "[Locomotor:Warp]\nMode=Teleport\n[Locomotor:Walk]\nMode=Infantry\nSpeed=1\n\
        [Entity:Warp]\nLocomotor=Warp\nComponents=Transform,CommandQueue\n\
        [Entity:Walker]\nLocomotor=Walk\nComponents=Transform,CommandQueue\n";
    let compiled = compile_ini("teleport-walk-conflict.ini", ini).unwrap();
    let warp = compiled.symbols.template("Warp").unwrap();
    let walker = compiled.symbols.template("Walker").unwrap();
    let (first, second) = if first_is_teleport {
        (warp, walker)
    } else {
        (walker, warp)
    };
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world(4, 1, &[]),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: first,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: second,
            house: HouseId(0),
            position: position(2, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: coord(1, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![ids[1]],
            target: coord(1, 0),
            append: false,
        },
    ])
    .unwrap();
    assert_eq!(sim.position(ids[0]), Some(position(1, 0)));
    assert_eq!(sim.position(ids[1]), Some(position(2, 0)));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[1]],
        target: coord(3, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(ids[1]), Some(position(3, 0)));
    sim.step(&[Command::Spawn {
        template: walker,
        house: HouseId(0),
        position: position(2, 0),
    }])
    .unwrap();
    assert!(
        sim.entities()
            .any(|id| id != ids[0] && id != ids[1] && sim.position(id) == Some(position(2, 0)))
    );
}

#[test]
fn teleport_before_walk_wins_the_shared_destination() {
    mixed_teleport_walk_reservation(true);
}

#[test]
fn walk_before_teleport_wins_the_shared_destination() {
    mixed_teleport_walk_reservation(false);
}

const CONTACT: &str = "\
[Tag:Crushable]\n[Tag:Immune]\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crushable\nFILTER\n\
[Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\nComponents=Transform,CommandQueue,Counters\n\
[Entity:Victim]\nTags=Crushable\n\
[Event:Touch]\nEvent=OnContact\nEffect=ACTION\n";

fn contact_sim(
    action: &str,
    filter: &str,
    target_house: u32,
    immune: bool,
) -> (
    Sim,
    engine_sim::EntityId,
    engine_sim::EntityId,
    engine_schema::CounterId,
) {
    let mut ini = CONTACT.replace("ACTION", action).replace("FILTER", filter);
    if immune {
        ini = ini.replace(
            "[Entity:Victim]\nTags=Crushable",
            "[Entity:Victim]\nTags=Crushable,Immune",
        );
    }
    let compiled = compile_ini("contact.ini", &ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: target_house,
            },
        ],
        world(5, 1, &[]),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: mover,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: position(1, 0),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    (sim, entities[0], entities[1], hits)
}

fn move_through(sim: &mut Sim, unit: engine_sim::EntityId) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: coord(4, 0),
        append: false,
    }])
    .unwrap();
}

#[test]
fn enemy_contact_dispatches_rule_then_enters_only_after_release() {
    let (mut sim, mover, victim, hits) = contact_sim(
        "Eff_AddCounter(Self,Hits,1),Eff_DestroyEntity(Target)",
        "",
        1,
        false,
    );
    move_through(&mut sim, mover);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(victim));
    assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(1));
    assert!(sim.position(mover).unwrap().cell_floor().x >= 1);
}

#[test]
fn direct_move_to_eligible_enemy_preserves_the_occupied_destination() {
    let (mut sim, mover, victim, hits) = contact_sim(
        "Eff_AddCounter(Self,Hits,1),Eff_DestroyEntity(Target)",
        "",
        1,
        false,
    );
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: coord(1, 0),
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(victim));
    assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(1));
    assert_eq!(sim.position(mover).unwrap().cell_floor(), coord(1, 0));
}

#[test]
fn surviving_contact_is_not_repeated_and_ally_is_never_contacted() {
    for alliance in [0, 1] {
        let (mut sim, mover, victim, hits) =
            contact_sim("Eff_AddCounter(Self,Hits,1)", "", alliance, false);
        move_through(&mut sim, mover);
        for _ in 0..12 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_alive(victim));
        assert_eq!(sim.position(mover).unwrap().cell_floor(), coord(0, 0));
        assert_eq!(
            sim.counter(ScopeTarget::Entity(mover), hits),
            Some(i64::from(alliance == 1))
        );
        if alliance == 1 {
            move_through(&mut sim, mover);
            for _ in 0..3 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(2));
        }
    }
}

#[test]
fn contact_filter_immunity_preserves_target_and_occupancy() {
    let filter = "CrushFilter=Allowed\n[Filter:Allowed]\nForbidTags=Immune";
    let (mut sim, mover, victim, hits) = contact_sim(
        "Eff_AddCounter(Self,Hits,1),Eff_DestroyEntity(Target)",
        filter,
        1,
        true,
    );
    move_through(&mut sim, mover);
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(victim));
    assert_eq!(sim.position(mover).unwrap().cell_floor(), coord(0, 0));
    assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(0));
}

#[test]
fn damage_interception_status_keeps_the_occupied_cell_blocked() {
    let ini = CONTACT
        .replace("FILTER", "")
        .replace(
            "ACTION",
            "Eff_AddCounter(Self,Hits,1),Eff_DealDamage(Target,100)",
        )
        .replace(
            "[Entity:Victim]\nTags=Crushable",
            "[Entity:Victim]\nTags=Crushable\nVitality.MaxHP=10\nStatuses=Shield",
        )
        + "[Status:Shield]\nDamageResponse=Protect\n[Event:Protect]\nEvent=OnPreTakeDamage\nOrder=0\nEffect=Eff_SetDamage(0)\n";
    let compiled = compile_ini("contact-shield.ini", &ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        world(5, 1, &[]),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: mover,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: position(1, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    move_through(&mut sim, ids[0]);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((10, 10)));
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), coord(0, 0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), hits), Some(1));
}

#[test]
fn replacement_generation_in_the_same_cell_gets_one_new_contact() {
    let (mut sim, mover, victim, hits) = contact_sim("Eff_AddCounter(Self,Hits,1)", "", 1, false);
    let victim_type = sim.template(victim).unwrap();
    move_through(&mut sim, mover);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(1));
    sim.step(&[
        Command::Despawn { entity: victim },
        Command::Spawn {
            template: victim_type,
            house: HouseId(1),
            position: position(1, 0),
        },
    ])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(mover), hits), Some(2));
    assert_eq!(sim.position(mover).unwrap().cell_floor(), coord(0, 0));
}

#[test]
fn simultaneous_movers_dispatch_only_one_contact_for_a_target_per_frame() {
    let ini = CONTACT
        .replace("ACTION", "Eff_AddCounter(Self,Hits,1)")
        .replace("FILTER", "");
    let compiled = compile_ini("simultaneous-contact.ini", &ini).unwrap();
    let mover_type = compiled.symbols.template("Mover").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        world(5, 1, &[]),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: mover_type,
            house: HouseId(0),
            position: position(1, 0),
        },
        Command::Spawn {
            template: mover_type,
            house: HouseId(0),
            position: position(3, 0),
        },
        Command::Spawn {
            template: victim_type,
            house: HouseId(1),
            position: position(2, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![ids[0]],
            target: coord(4, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![ids[1]],
            target: coord(0, 0),
            append: false,
        },
    ])
    .unwrap();
    let sum: i64 = ids[..2]
        .iter()
        .map(|id| sim.counter(ScopeTarget::Entity(*id), hits).unwrap())
        .sum();
    assert_eq!(sum, 1);
    assert!(sim.is_alive(ids[2]));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let sum: i64 = ids[..2]
        .iter()
        .map(|id| sim.counter(ScopeTarget::Entity(*id), hits).unwrap())
        .sum();
    assert_eq!(sum, 1);
}
