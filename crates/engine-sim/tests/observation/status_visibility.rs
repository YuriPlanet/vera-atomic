// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{StatusId, Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str =
    include_str!("../../../engine-client/scenarios/skirmish-pack/testing/status-visibility.ini");
const MARK: StatusId = StatusId(0);

pub(super) fn setup(ini: &str) -> (Sim, Symbols) {
    let c = compile_ini("observation.ini", ini).unwrap();
    let houses = [0, 1, 1, 3].map(|alliance| HouseSetup { side: 0, alliance });
    let map = StaticMap::from_cells(
        (0..12)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        height: if x == 7 { 8 } else { 0 },
                        ramp: 0,
                        land_type: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let sim = Sim::try_new_on_map(c.rules, houses.to_vec(), Arc::new(map)).unwrap();
    (sim, c.symbols)
}

pub(super) fn spawn(sim: &mut Sim, s: &Symbols, house: u32, name: &str, x: i32) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        house: HouseId(house),
        template: s.template(name).unwrap(),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

pub(super) fn cast(sim: &mut Sim, s: &Symbols, actor: EntityId, target: EntityId, name: &str) {
    let house = sim.owner(actor).unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: actor.into(),
        ability: s.ability(name).unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(actor)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster: actor.into(),
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
}

#[test]
fn status_detection_uses_an_open_world_sphere_and_observers_own_sensors() {
    let (mut sim, s) = setup(RULES);
    let host = spawn(&mut sim, &s, 1, "Test_Carrier", 4);
    let source = spawn(&mut sim, &s, 0, "Test_Source", 3);
    let tech = spawn(&mut sim, &s, 1, "Test_Technician", 10);
    cast(&mut sim, &s, source, host, "Ability_MarkTarget");
    let authorized =
        |sim: &Sim, observer| sim.status_visible_to(Some(HouseId(observer)), host, MARK);
    assert!(authorized(&sim, 0));
    assert!(!authorized(&sim, 1));
    assert!(!authorized(&sim, u32::MAX));
    assert!(!sim.status_visible_to(None, host, MARK));
    let ally = spawn(&mut sim, &s, 2, "Test_Sensor", 5);
    let third = spawn(&mut sim, &s, 3, "Test_Sensor", 6);
    assert!(authorized(&sim, 2) && authorized(&sim, 3));
    assert!(
        !authorized(&sim, 1),
        "allied sensors do not grant private status data"
    );
    spawn(&mut sim, &s, 1, "Test_Sensor", 8);
    assert!(!authorized(&sim, 1), "exactly four cells is outside");
    spawn(&mut sim, &s, 1, "Test_Sensor", 7);
    assert!(
        !authorized(&sim, 1),
        "three horizontal cells plus eight height levels is outside"
    );
    assert_eq!(sim.context_cast(HouseId(1), tech, host), None);
    sim.step(&[
        Command::Despawn { entity: source },
        Command::Despawn { entity: ally },
        Command::Despawn { entity: third },
    ])
    .unwrap();
    assert!(authorized(&sim, 0), "grant survives source removal");
    assert!(!authorized(&sim, 2) && !authorized(&sim, 3));
    let local = spawn(&mut sim, &s, 1, "Test_Sensor", 2);
    let before = sim.state_hash();
    assert!(authorized(&sim, 1));
    assert_eq!(
        sim.context_cast(HouseId(1), tech, host),
        s.ability("Ability_ClearMark")
    );
    assert_eq!(before, sim.state_hash(), "reads must not mutate the world");
    sim.step(&[Command::Despawn { entity: local }]).unwrap();
    assert_eq!(sim.context_cast(HouseId(1), tech, host), None);
    spawn(&mut sim, &s, 1, "Test_Sensor", 5);
    cast(&mut sim, &s, tech, host, "Ability_ClearMark");
    assert!(!authorized(&sim, 1) && !authorized(&sim, 0));
}

#[test]
fn revealer_grant_cannot_defeat_fog_or_follow_a_reused_entity_slot() {
    for reveal in [true, false] {
        let ini = format!(
            "[FogOfWar]\nEnabled=yes\nMode=ShroudAndFog\n{}",
            RULES.replace(
                "RevealToCaster=yes",
                if reveal {
                    "RevealToCaster=yes"
                } else {
                    "RevealToCaster=no"
                }
            )
        );
        let (mut sim, s) = setup(&ini);
        let host = spawn(&mut sim, &s, 1, "Test_Carrier", 4);
        let source = spawn(&mut sim, &s, 0, "Test_Source", 3);
        cast(&mut sim, &s, source, host, "Ability_MarkTarget");
        let observed = |sim: &Sim, id| sim.status_visible_to(Some(HouseId(0)), id, MARK);
        assert_eq!(observed(&sim, host), reveal);
        sim.step(&[Command::Despawn { entity: source }]).unwrap();
        assert!(!observed(&sim, host));
        spawn(&mut sim, &s, 0, "Test_Technician", 3);
        assert_eq!(observed(&sim, host), reveal);
        sim.step(&[Command::Despawn { entity: host }]).unwrap();
        let replacement = spawn(&mut sim, &s, 1, "Test_Carrier", 4);
        assert!(!observed(&sim, host) && !observed(&sim, replacement));
    }
}

#[test]
fn only_a_private_caster_grant_changes_the_simulation_hash_after_the_source_is_gone() {
    for retain in [false, true] {
        let ini = if retain {
            RULES.to_owned()
        } else {
            RULES.replace("RevealToCaster=yes", "RevealToCaster=no")
        };
        let run = |first: bool| {
            let (mut sim, s) = setup(&ini);
            let host = spawn(&mut sim, &s, 1, "Test_Carrier", 4);
            let a = spawn(&mut sim, &s, 0, "Test_Source", 3);
            let b = spawn(&mut sim, &s, 3, "Test_Source", 5);
            cast(
                &mut sim,
                &s,
                if first { a } else { b },
                host,
                "Ability_MarkTarget",
            );
            sim.step(&[
                Command::Despawn { entity: a },
                Command::Despawn { entity: b },
            ])
            .unwrap();
            assert_eq!(
                sim.status_visible_to(Some(HouseId(0)), host, MARK),
                retain && first
            );
            assert_eq!(
                sim.status_visible_to(Some(HouseId(3)), host, MARK),
                retain && !first
            );
            sim.state_hash()
        };
        assert_eq!(run(true) != run(false), retain);
    }
}

#[test]
fn private_status_requires_spatial_storage() {
    let rules = compile_ini("observation.ini", RULES).unwrap().rules;
    assert!(Sim::try_new(rules, 2).is_err());
}
