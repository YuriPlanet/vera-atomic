// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const ENEMY: HouseId = HouseId(1);
const LAND: CellCoord = CellCoord { x: 12, y: 25 };
const SEA: CellCoord = CellCoord { x: 28, y: 25 };

fn charged(input: Compilation) -> (Sim, Symbols, EntityId) {
    let (mut sim, s) = naval::coast_input(0, input);
    sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mcv = unit(&sim, &s, "AMCV");
    request(&mut sim, &s, mcv, "AMCV_Deploy");
    sim.step(&[
        spawn(&s, PLAYER, "GACSPH", 2, 2),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Power_Supply").unwrap(),
            delta: 500,
        },
    ])
    .unwrap();
    let device = unit(&sim, &s, "GACSPH");
    place(&mut sim, &s, device, 15, 10);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(device),
        counter: s.counter("GACSPH_Charge").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(unit_charge(&sim, &s, device, "GACSPH_Charge"), 2);
    sim.set_presentation_enabled(true);
    (sim, s, device)
}

fn confirm(sim: &mut Sim, s: &Symbols, device: EntityId, from: CellCoord, to: AbilityTarget) {
    let name = "ChronoSphereSpecial";
    dispatch_at(sim, s, device, name, from);
    assert_eq!(unit_charge(sim, s, device, "GACSPH_Charge"), 2);
    assert!(sim.broadcast_activations(ENEMY).next().is_none());
    let caster = engine_sim::AbilityCaster::Entity(device);
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster,
        cast,
        attempt: 0,
        stage: 1,
        target: to,
    }])
    .unwrap();
    assert_eq!(
        unit_charge(sim, s, device, "GACSPH_Charge"),
        1,
        "{:?}",
        sim.diagnostics()
    );
    assert!(
        sim.broadcast_activations(ENEMY)
            .eq([s.ability(name).unwrap()])
    );
}

#[test]
fn tank_on_open_water_and_ship_on_dry_ground_receive_one_hostile_lethal_hit() {
    for input in inputs() {
        for (kind, from, to) in [("HTNK", LAND, SEA), ("DEST", SEA, LAND)] {
            let (mut sim, s, device) = charged(input.clone());
            // The source group is observer-filtered. A nearby scout grants
            // sight from outside the captured square on either surface.
            sim.step(&[
                spawn(&s, PLAYER, "LCRF", from.x, from.y + 3),
                spawn(&s, ENEMY, kind, from.x, from.y),
            ])
            .unwrap();
            let victim = sim
                .entities()
                .find(|&id| sim.template(id) == s.template(kind))
                .unwrap();
            confirm(&mut sim, &s, device, from, AbilityTarget::Cell(to));
            assert!(
                !sim.is_alive(victim),
                "{kind} survived an empty incompatible landing"
            );
            let hits = sim.presentation_events().iter().filter(|event| {
                matches!(event, engine_sim::PresentationEvent::DamageApplied {
                    entity, alert_owner: Some(ENEMY), current: 0, pose: Some(pose), ..
                } if *entity == victim && pose.position.cell_floor() == to)
            });
            assert_eq!(hits.count(), 1, "{kind}");
            sim.step(&[]).unwrap();
            assert!(sim.broadcast_activations(ENEMY).next().is_none());
            assert_eq!(unit_charge(&sim, &s, device, "GACSPH_Charge"), 1);
        }
    }
}

#[test]
fn incompatible_landing_never_triggers_a_blast_or_debris_at_departure() {
    for kind in ["DTRUCK", "HTNK"] {
        let (mut sim, s, device) = charged(PLAIN.clone());
        sim.step(&[
            spawn(&s, PLAYER, "LCRF", LAND.x, LAND.y + 3),
            spawn(&s, ENEMY, kind, LAND.x, LAND.y),
        ])
        .unwrap();
        let observer = unit(&sim, &s, "LCRF");
        let before = sim.health(observer);
        let victim = sim
            .entities()
            .find(|&id| sim.template(id) == s.template(kind))
            .unwrap();
        confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
        assert!(!sim.is_alive(victim));
        assert_eq!(sim.active_field_sites(), 0, "{kind}");
        assert_eq!(sim.health(observer), before, "{kind}");
        assert!(
            !sim.presentation_events().iter().any(|e| matches!(e,
                engine_sim::PresentationEvent::Emitted{pose,..} if pose.position.cell_floor()==LAND
            )),
            "{kind}"
        );
    }
}

#[test]
fn wrong_surface_death_exposes_the_issuing_device_and_house_to_the_death_event() {
    let rules = compile_plain(Some(IniLayer {
        name: "transit-credit.ini",
        text: r#"
[Counter:TransitCredit]
Scope=House
Min=0
Max=10
Initial=0
[Event:TransitCredit]
Global=yes
Event=OnDeath
Condition=Cond_HitBy(Super),Cond_HasTag(Source,GACSPH)
Effect=Eff_AddCounter(SourceHouse,TransitCredit,1)
"#,
    }));
    let (mut sim, s, device) = charged(rules);
    sim.step(&[
        spawn(&s, PLAYER, "LCRF", LAND.x, LAND.y + 3),
        spawn(&s, ENEMY, "HTNK", LAND.x, LAND.y),
    ])
    .unwrap();
    confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
    let id = s.counter("TransitCredit").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), id), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(ENEMY), id), Some(0));
}

#[test]
fn available_without_a_mismatch_policy_leaves_the_same_visible_tank_in_place() {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let token = "Available,OnTerrainMismatch=Superweapon_FailedTransit";
    let layer = source
        .layers()
        .find(|layer| layer.text.contains(token))
        .unwrap();
    let plain = layer.text.replace(token, "Available");
    let layers = source
        .layers()
        .map(|item| {
            if item.name == layer.name {
                IniLayer {
                    name: item.name,
                    text: &plain,
                }
            } else {
                item
            }
        })
        .collect::<Vec<_>>();
    let (mut sim, s, device) = charged(compile_layers(&layers).unwrap());
    sim.step(&[
        spawn(&s, PLAYER, "LCRF", LAND.x, LAND.y + 3),
        spawn(&s, ENEMY, "HTNK", LAND.x, LAND.y),
    ])
    .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("HTNK"))
        .unwrap();
    assert!(
        sim.visibility_access(PLAYER, victim, &mut 8192)
            .unwrap()
            .visible
    );
    confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
    assert_eq!(sim.health(victim), Some((400, 400)));
    assert_eq!(sim.position(victim).unwrap().cell_floor(), LAND);
}

#[test]
fn unseen_target_is_not_exposed_or_damaged_by_the_mismatch_callback() {
    let (mut sim, s, device) = charged(PLAIN.clone());
    sim.step(&[spawn(&s, ENEMY, "HTNK", LAND.x, LAND.y)])
        .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("HTNK"))
        .unwrap();
    assert!(
        !sim.visibility_access(PLAYER, victim, &mut 8192)
            .unwrap()
            .visible
    );
    confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
    assert_eq!(sim.health(victim), Some((400, 400)));
    assert_eq!(sim.position(victim).unwrap().cell_floor(), LAND);
}

#[test]
fn occupied_water_precedes_terrain_mismatch_and_free_hover_preserves_offset() {
    for input in inputs() {
        let (mut sim, s, device) = charged(input);
        sim.step(&[
            spawn(&s, PLAYER, "HTNK", LAND.x, LAND.y),
            spawn(&s, PLAYER, "LCRF", LAND.x + 1, LAND.y),
            spawn(&s, PLAYER, "MTNK", LAND.x - 1, LAND.y),
            spawn(&s, PLAYER, "DEST", SEA.x, SEA.y),
        ])
        .unwrap();
        let fatal = unit(&sim, &s, "MTNK");
        confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
        assert!(!sim.is_alive(fatal));
        for (kind, cell) in [
            ("HTNK", LAND),
            (
                "LCRF",
                CellCoord {
                    x: SEA.x + 1,
                    ..SEA
                },
            ),
            ("DEST", SEA),
        ] {
            assert_eq!(
                sim.position(unit(&sim, &s, kind)).unwrap().cell_floor(),
                cell,
                "{kind}"
            );
        }
    }
}

#[test]
fn transported_crew_stays_embarked_on_a_valid_landing() {
    for input in inputs() {
        let (mut sim, s, device) = charged(input);
        sim.step(&[
            spawn(&s, PLAYER, "LCRF", LAND.x, LAND.y),
            spawn(&s, PLAYER, "MTNK", LAND.x - 1, LAND.y),
        ])
        .unwrap();
        let host = unit(&sim, &s, "LCRF");
        let tank = unit(&sim, &s, "MTNK");
        naval::embark(&mut sim, &s, tank, host);
        assert_eq!(sim.container_slots(host).count(), 3);
        confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
        assert_eq!(sim.position(host).unwrap().cell_floor(), SEA);
        assert_eq!(sim.container_slots(host).count(), 3);
        assert!(sim.is_alive(tank) && sim.spatial_pose(tank).is_none());
    }
}

#[test]
fn powered_hover_operates_on_water_and_loss_of_control_sinks_it() {
    for active in [true, false] {
        let (mut sim, s, device) = charged(PLAIN.clone());
        if active {
            sim.step(&[spawn(&s, PLAYER, "GAROBO", 3, 3)]).unwrap();
            let center = unit(&sim, &s, "GAROBO");
            place(&mut sim, &s, center, 11, 15);
        }
        sim.step(&[spawn(&s, PLAYER, "ROBO", LAND.x, LAND.y)])
            .unwrap();
        let robot = unit(&sim, &s, "ROBO");
        confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
        tick(&mut sim, 3);
        assert_eq!(sim.is_alive(robot), active);
        if active {
            assert_eq!(sim.position(robot).unwrap().cell_floor(), SEA);
        }
    }
}

#[test]
fn a_closed_deck_exposes_the_lethal_water_surface() {
    let cell = CellCoord { x: 24, y: 6 };
    let base = compile_plain(Some(IniLayer {
        name: "closed-deck.ini",
        text: concat!(
            include_str!("../../../scenarios/skirmish-pack/testing/bridge-watch.ini"),
            "\n[Entity:SeverDeck]\nOccupiesCell=no\nEvents=SeverDeck\n",
            "[Event:SeverDeck]\nEvent=OnSpawn\nEffect=Eff_SetSurfaceSpan(Path_WatchBridge,false,Destroy)\n"
        ),
    }));
    let (mut sim, s, device) = charged(base);
    sim.step(&[
        spawn(&s, PLAYER, "SeverDeck", 1, 1),
        spawn(&s, PLAYER, "HTNK", LAND.x, LAND.y),
    ])
    .unwrap();
    let victim = unit(&sim, &s, "HTNK");
    let node = engine_map::SurfaceNode {
        cell,
        surface: engine_map::SurfaceId(7),
    };
    assert!(!sim.surface_enabled(node));
    confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(cell));
    assert!(!sim.is_alive(victim));
}

#[test]
fn a_sinking_transport_does_not_leave_its_passenger_at_the_origin() {
    let (mut sim, s, device) = charged(PLAIN.clone());
    sim.step(&[
        spawn(&s, PLAYER, "FV", LAND.x, LAND.y),
        spawn(&s, PLAYER, "E1", LAND.x - 1, LAND.y),
    ])
    .unwrap();
    let host = unit(&sim, &s, "FV");
    let rider = unit(&sim, &s, "E1");
    naval::embark(&mut sim, &s, rider, host);
    assert!(sim.is_alive(rider) && sim.spatial_pose(rider).is_none());
    confirm(&mut sim, &s, device, LAND, AbilityTarget::Cell(SEA));
    assert!(!sim.is_alive(host) && !sim.is_alive(rider));
    assert!(sim.presentation_events().iter().any(|e| matches!(e,
        engine_sim::PresentationEvent::EntityDestroyed{entity,pose:Some(pose),..}
        if *entity==host && pose.position.cell_floor()==SEA && pose.surface_id==0)));
}

#[test]
fn empty_deck_above_water_is_a_valid_landing() {
    let paths = overlays::compile_scenario(IniLayer {
        name: "testing/bridge-watch.ini",
        text: include_str!("../../../scenarios/skirmish-pack/testing/bridge-watch.ini"),
    });
    let cell = CellCoord { x: 24, y: 6 };
    for input in paths {
        let (mut sim, s, device) = charged(input);
        sim.step(&[
            spawn(&s, PLAYER, "HTNK", LAND.x, LAND.y),
            spawn(&s, PLAYER, "DEST", cell.x, cell.y),
        ])
        .unwrap();
        let tank = unit(&sim, &s, "HTNK");
        let ship = unit(&sim, &s, "DEST");
        let Command::Spawn { position, .. } = spawn(&s, PLAYER, "HTNK", cell.x, cell.y) else {
            unreachable!()
        };
        let target = engine_sim::SurfaceTarget {
            position,
            node: engine_map::SurfaceNode {
                cell,
                surface: engine_map::SurfaceId(7),
            },
        };
        confirm(&mut sim, &s, device, LAND, AbilityTarget::Surface(target));
        for (member, layer) in [(ship, 0), (tank, 7)] {
            let pose = sim.spatial_pose(member).unwrap();
            assert_eq!(pose.surface_id, layer);
            assert_eq!(pose.position.cell_floor(), cell);
        }
    }
}
