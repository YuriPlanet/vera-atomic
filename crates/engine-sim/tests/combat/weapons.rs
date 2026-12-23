// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const INPUT: &str = include_str!("../fixtures/auto-weapons.ini");

#[test]
fn earlier_weapon_can_invalidate_the_targets_of_later_intents() {
    let input = "\
[Entity:Carrier]
Container.Capacity=1
Abilities=BoardEnemy
[Entity:Launcher]
Abilities=LaunchBolt
[Entity:Victim]
Vitality.MaxHP=10
[Entity:Bolt]
Locomotor=Arc
Events=FlightArrived,FlightTimeout
[Locomotor:Arc]
Mode=Ballistic
Arc.Frames=4
Arc.Height=1
[Event:FlightArrived]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
[Event:FlightTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[SearchArea:Nearby]
Radius=5
TargetFilter=Enemies
[Filter:Enemies]
AllowRelation=Enemy
RequireTags=Victim
[Ability:BoardEnemy]
SearchArea=Nearby
TriggerMode=Auto
Cooldown=10
Effects=Eff_EnterContainer(Target,Self)
[Ability:LaunchBolt]
SearchArea=Nearby
TriggerMode=Auto
Cooldown=10
Effects=Eff_SpawnEntity(Bolt)";
    for (input, spatial, owner) in [
        (input.to_owned(), false, HouseId(1)),
        (
            input.replace(
                "Eff_EnterContainer(Target,Self)",
                "Eff_TransferOwner(Target,OwnerHouse)",
            ),
            true,
            HouseId(0),
        ),
    ] {
        let compiled = compile_ini("invalidated-intent.ini", &input).unwrap();
        let symbols = compiled.symbols;
        let houses = (0..2)
            .map(|i| HouseSetup {
                side: i,
                alliance: i,
            })
            .collect();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses, map()).unwrap();
        let spawn = |name, house, x| Command::Spawn {
            template: symbols.template(name).unwrap(),
            house: HouseId(house),
            position: pos(x, 2),
        };
        sim.step(&[
            spawn("Carrier", 0, 1),
            spawn("Launcher", 0, 2),
            spawn("Victim", 1, 3),
        ])
        .unwrap();
        let victim = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Victim"))
            .unwrap();
        assert_eq!(sim.health(victim), Some((10, 10)));
        assert_eq!(sim.spatial_pose(victim).is_some(), spatial);
        assert_eq!(sim.owner(victim), Some(owner));
        assert!(
            sim.entities()
                .all(|id| sim.template(id) != symbols.template("Bolt"))
        );
        assert!(sim.weapon_diagnostics().is_empty());
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup() -> (Sim, Vec<EntityId>) {
    let c = compile_ini("auto.ini", INPUT).unwrap();
    let names = [
        ("Shooter", 0, 2, 2),
        ("GroundUnit", 1, 6, 2),
        ("AirUnit", 1, 3, 2),
        ("Protected", 1, 4, 2),
        ("GroundUnit", 0, 2, 3),
    ];
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    let commands = names
        .into_iter()
        .map(|(name, house, x, y)| Command::Spawn {
            template: c.symbols.template(name).unwrap(),
            house: HouseId(house),
            position: pos(x, y),
        })
        .collect::<Vec<_>>();
    sim.step(&commands).unwrap();
    let entities = sim.entities().collect();
    (sim, entities)
}
#[test]
fn first_eligible_slot_respects_cooldown_enemy_and_target_filter() {
    let (mut sim, ids) = setup();
    assert_eq!(sim.health(ids[1]), Some((80, 100))); // Primary is chosen despite nearer air.
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
    assert_eq!(sim.health(ids[3]), Some((100, 100))); // explicit target filter excludes the closer unit
    assert_eq!(sim.health(ids[4]), Some((100, 100))); // allied
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100))); // Secondary has its own cooldown.
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((60, 100)));
}
#[test]
fn slot_reuse_starts_a_fresh_cooldown_and_hashes_match() {
    let (mut a, ids) = setup();
    let (mut b, ids2) = setup();
    let c = compile_ini("auto.ini", INPUT).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    for (sim, old) in [(&mut a, ids[0]), (&mut b, ids2[0])] {
        sim.step(&[
            Command::Despawn { entity: old },
            Command::Spawn {
                template: shooter,
                house: HouseId(0),
                position: pos(2, 2),
            },
        ])
        .unwrap();
    }
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.health(ids[1]), Some((60, 100)));
    assert!(!a.is_alive(ids[0]));
}
#[test]
fn runtime_rejects_unmapped_or_incomplete_weapons() {
    let c = compile_ini("auto.ini", INPUT).unwrap();
    assert!(Sim::try_new(c.rules, 2).is_err());
    assert!(compile_ini("invalid-range.ini", &INPUT.replace("Radius=8", "Radius=65")).is_err());
    let invalid = INPUT.replace(
        "Eff_DealDamage(Target,20,Warhead=Round)",
        "Eff_SpawnEntity(GroundUnit)",
    );
    let rules = compile_ini("invalid.ini", &invalid).unwrap().rules;
    assert!(
        Sim::try_new_on_map(
            rules,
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
fn nearest_tie_uses_entity_slot_and_all_shots_share_the_frame_snapshot() {
    let c = compile_ini("auto.ini", INPUT).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let ground = c.symbols.template("GroundUnit").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(2, 2),
        },
        Command::Spawn {
            template: ground,
            house: HouseId(1),
            position: pos(4, 2),
        },
        Command::Spawn {
            template: ground,
            house: HouseId(1),
            position: pos(2, 4),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
    let mutual = INPUT.replace("\r\n", "\n").replace(
        "Vitality.MaxHP=100\nAbilities",
        "Vitality.MaxHP=20\nTags=Ground\nAbilities",
    );
    let c = compile_ini("mutual.ini", &mutual).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(2, 2),
        },
        Command::Spawn {
            template: shooter,
            house: HouseId(1),
            position: pos(4, 2),
        },
    ])
    .unwrap();
    assert_eq!(sim.entities().count(), 0);
}

#[test]
fn crowded_acquisition_stops_at_the_work_budget_without_partial_choice() {
    use engine_sim::WeaponDiagnosticKind;
    let expanded = INPUT.replace("Radius=8", "Radius=64");
    let c = compile_ini("budget.ini", &expanded).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let target = c.symbols.template("GroundUnit").unwrap();
    let large = Arc::new(
        StaticMap::from_cells(
            (0..80)
                .flat_map(|y| {
                    (0..80).map(move |x| {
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
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        large,
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: shooter,
        house: HouseId(0),
        position: pos(40, 40),
    }];
    for y in 0..40 {
        for x in 0..60 {
            commands.push(Command::Spawn {
                template: target,
                house: HouseId(1),
                position: pos(x, y),
            });
        }
    }
    sim.step(&commands).unwrap();
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == WeaponDiagnosticKind::ShooterBudget)
    );
    assert!(sim.entities().all(|id| sim.health(id) == Some((100, 100))));
}

#[test]
fn moving_target_crosses_chunk_boundary_and_enters_range() {
    let input = INPUT
        .replace("\r\n", "\n")
        .replace("Radius=8", "Radius=2")
        .replace(
            "Vitality.MaxHP=100\nTags=Ground",
            "Vitality.MaxHP=100\nLocomotor=Run\nTags=Ground",
        )
        + "\n[Locomotor:Run]\nMode=Ground\nSpeedPerTick=1\n";
    let c = compile_ini("movement.ini", &input).unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: c.symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: pos(5, 2),
        },
        Command::Spawn {
            template: c.symbols.template("GroundUnit").unwrap(),
            house: HouseId(1),
            position: pos(9, 2),
        },
    ])
    .unwrap();
    let target = sim.entities().nth(1).unwrap();
    assert_eq!(sim.health(target), Some((100, 100)));
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![target],
        target: CellCoord { x: 7, y: 2 },
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        if sim.health(target) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target), Some((80, 100)));
    assert_eq!(
        sim.position(target).unwrap().cell_floor(),
        CellCoord { x: 7, y: 2 }
    );
}

#[test]
fn accepted_simultaneous_shots_keep_their_firepower_after_source_death() {
    let rules = compile_ini(
        "simultaneous.ini",
        "[Entity:Fragile]\nVitality.MaxHP=20\nAbilities=Fire\nEvents=Power\n\
[Entity:Armored]\nVitality.MaxHP=40\nAbilities=Fire\n\
[Event:Power]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,2)\n\
[SearchArea:Acquisition]\nRadius=2\n\
[Ability:Fire]\nSearchArea=Acquisition\nTriggerMode=Auto\nCooldown=2\nEffects=Eff_DealDamage(Target,20)\n",
    )
    .unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ];
    let mut commands = [
        Command::Spawn {
            template: rules.symbols.template("Fragile").unwrap(),
            house: HouseId(0),
            position: pos(1, 0),
        },
        Command::Spawn {
            template: rules.symbols.template("Armored").unwrap(),
            house: HouseId(1),
            position: pos(0, 0),
        },
    ];
    for _ in 0..2 {
        let mut sim = Sim::try_new_on_map(rules.rules.clone(), houses.clone(), map()).unwrap();
        sim.step(&commands).unwrap();
        assert_eq!(sim.entities().count(), 0);
        commands.reverse();
    }
}

#[test]
fn out_of_range_and_allied_units_do_not_spend_armor_lookup_budget() {
    let inheritance: String = (1..=240)
        .map(|id| format!("[Armor:Chain{id}]\nParent=Chain{}\n", id - 1))
        .collect();
    let input = format!(
        "{}\n[Armor:Chain0]\n{inheritance}\n[Entity:Bystander]\n\
         Vitality.MaxHP=100\nVitality.Armor=Chain240\nTags=Ground\n",
        INPUT.replace("Radius=8", "Radius=2")
    );
    let rules = compile_ini("armor-budget.ini", &input).unwrap();
    let spawn = |name, house, x, y| Command::Spawn {
        template: rules.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: pos(x, y),
    };
    let outside = [
        (0, 0),
        (1, 0),
        (2, 0),
        (0, 1),
        (1, 1),
        (0, 2),
        (6, 6),
        (6, 7),
        (7, 7),
    ];
    let nearby = [
        (1, 3),
        (2, 2),
        (2, 3),
        (2, 4),
        (3, 1),
        (3, 2),
        (3, 4),
        (3, 5),
        (4, 2),
    ];
    for (house, bystanders) in [(1, outside), (0, nearby)] {
        let mut commands = vec![spawn("Shooter", 0, 3, 3), spawn("GroundUnit", 1, 4, 3)];
        commands.extend(bystanders.map(|(x, y)| spawn("Bystander", house, x, y)));
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ];
        let mut sim = Sim::try_new_on_map(rules.rules.clone(), houses, map()).unwrap();
        sim.step(&commands).unwrap();
        assert!(sim.weapon_diagnostics().is_empty());
        let target = sim.entities().nth(1).unwrap();
        assert_eq!(sim.health(target), Some((80, 100)));
    }
}

#[test]
fn frame_budget_rotates_the_first_shooter_without_starving_later_slots() {
    use engine_sim::WeaponDiagnosticKind;
    let input = INPUT.replace("Radius=8", "Radius=64");
    let c = compile_ini("budget.ini", &input).unwrap();
    let shooter = c.symbols.template("Shooter").unwrap();
    let target = c.symbols.template("GroundUnit").unwrap();
    let large = Arc::new(
        StaticMap::from_cells(
            (0..80)
                .flat_map(|y| {
                    (0..80).map(move |x| {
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
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        large,
    )
    .unwrap();
    let mut commands = Vec::new();
    for x in 0..40 {
        commands.push(Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(x, 40),
        });
    }
    for y in 0..40 {
        for x in 0..60 {
            commands.push(Command::Spawn {
                template: target,
                house: HouseId(1),
                position: pos(x, y),
            });
        }
    }
    sim.step(&commands).unwrap();
    let first = sim
        .weapon_diagnostics()
        .iter()
        .find_map(|d| d.entity)
        .unwrap();
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == WeaponDiagnosticKind::FrameBudget)
    );
    sim.step(&[]).unwrap();
    let next = sim
        .weapon_diagnostics()
        .iter()
        .find_map(|d| d.entity)
        .unwrap();
    assert_ne!(first, next);
}

#[test]
fn passengers_fire_only_from_an_authorized_host_with_independent_clocks() {
    let base = "
[Entity:Carrier]
Container.Capacity=2
[Entity:Gunner]
Abilities=Primary,Enter
[Ability:Enter]
TriggerMode=Active
CastSteps=Choose
[CastStep:Choose]
Input=Entity
Effects=Eff_EnterContainer(Self,Target)
[Entity:Dummy]
Vitality.MaxHP=100
[SearchArea:Enemy]
Radius=2
[Ability:Primary]
SearchArea=Enemy
TriggerMode=Auto
Cooldown=50
Effects=Eff_DealDamage(Target,12)
";
    for (extra, hp) in [
        ("", 100),
        ("Container.FireFromHost=yes", 100),
        ("Container.FireFromHost=yes\nContainer.RangeBonus=2", 72),
    ] {
        let compiled = compile_ini(
            "fire.ini",
            &base.replace("Capacity=2", &format!("Capacity=2\n{extra}")),
        )
        .unwrap();
        let symbols = compiled.symbols;
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            (0..2)
                .map(|i| HouseSetup {
                    side: i,
                    alliance: i,
                })
                .collect(),
            map(),
        )
        .unwrap();
        let spawn = |name, x, house| Command::Spawn {
            template: symbols.template(name).unwrap(),
            house: HouseId(house),
            position: pos(x, 5),
        };
        sim.step(&[
            spawn("Carrier", 5, 0),
            spawn("Gunner", 2, 0),
            spawn("Gunner", 3, 0),
            spawn("Dummy", 9, 1),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let house = HouseId(0);
        for &caster in &ids[1..3] {
            sim.step(&[Command::RequestAbility {
                house,
                caster: caster.into(),
                ability: symbols.ability("Enter").unwrap(),
            }])
            .unwrap();
            let cast = sim.cast_sessions(caster)[0].id;
            sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house,
                caster: caster.into(),
                cast,
                target: engine_sim::AbilityTarget::Entity(ids[0]),
            }])
            .unwrap();
            assert!(sim.spatial_pose(caster).is_none());
        }
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.health(ids[3]),
            Some((hp, 100)),
            "{extra} {:?}",
            sim.weapon_diagnostics()
        );
    }
    for key in [
        "Container.FireFromHost=yes",
        "Container.RangeBonus=3",
        "Container.Capacity=2\nContainer.FireFromHost=yes\nContainer.RangeBonus=65",
    ] {
        assert!(compile_ini("bad.ini", &base.replace("Container.Capacity=2", key)).is_err());
    }
}
