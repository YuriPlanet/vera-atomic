// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end checks of the shipped INI, without test-authored gameplay rules.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{RuleKind, RuleSources, Symbols, TileResourceId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, FogCell, HouseId, HouseSetup, InitialScene,
    InitialTileResource, Position, ScopeTarget, Sim,
};

struct Scenario {
    sim: Sim,
    symbols: Symbols,
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

impl Scenario {
    fn new(side: u32) -> Self {
        Self::new_with_resource(side, "TileResource_OreField")
    }

    fn new_with_resource(side: u32, resource_name: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../engine-client/scenarios/skirmish-pack/rules.ini");
        let sources = RuleSources::read(&path).unwrap();
        let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
        let terrain = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..64)
                    .flat_map(|y| (0..64).map(move |x| (cell(x, y), terrain)))
                    .collect(),
            )
            .unwrap(),
        );
        let ore = TileResourceId(
            compiled
                .symbols
                .iter()
                .find(|symbol| {
                    symbol.kind == RuleKind::TileResource && symbol.name == resource_name
                })
                .unwrap()
                .id,
        );
        let scene = InitialScene {
            resources: (20..24)
                .map(|x| InitialTileResource {
                    cell: cell(x, 9),
                    resource: ore,
                    amount: 12,
                })
                .collect(),
            ..InitialScene::default()
        };
        let sim = Sim::try_start_on_map(
            compiled.rules,
            vec![
                // The fixture indexes factions, while the protocol indexes countries.
                HouseSetup {
                    side: [0, 5][side as usize],
                    alliance: 0,
                },
                HouseSetup {
                    side: [5, 0][side as usize],
                    alliance: 1,
                },
            ],
            map,
            &scene,
            &[],
        )
        .unwrap();
        Self {
            sim,
            symbols: compiled.symbols,
        }
    }

    fn spawn(&mut self, name: &str, house: u32, at: CellCoord) -> EntityId {
        let before: Vec<_> = self.sim.entities().collect();
        self.sim
            .step(&[Command::Spawn {
                template: self.symbols.template(name).unwrap(),
                house: HouseId(house),
                position: center(at),
            }])
            .unwrap();
        self.sim.entities().find(|id| !before.contains(id)).unwrap()
    }

    fn find(&self, name: &str, house: u32) -> Option<EntityId> {
        let template = self.symbols.template(name).unwrap();
        self.sim.entities().find(|&id| {
            self.sim.template(id) == Some(template) && self.sim.owner(id) == Some(HouseId(house))
        })
    }

    fn request(&mut self, caster: EntityId, name: &str) {
        self.sim
            .step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: caster.into(),
                ability: self.symbols.ability(name).unwrap(),
            }])
            .unwrap();
    }

    fn target(&mut self, caster: EntityId, target: AbilityTarget) {
        let cast = self
            .sim
            .cast_sessions(caster)
            .first()
            .expect("targeting cast")
            .id;
        self.sim
            .step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: caster.into(),
                cast,
                target,
            }])
            .unwrap();
    }

    fn wait_for(&mut self, name: &str, frames: usize) -> EntityId {
        for _ in 0..frames {
            if let Some(entity) = self.find(name, 0) {
                return entity;
            }
            self.sim.step(&[]).unwrap();
        }
        panic!(
            "{name} not produced; ability={:?} production={:?} sim={:?}",
            self.sim.ability_diagnostics(),
            self.sim.production_diagnostics(),
            self.sim.diagnostics()
        );
    }

    fn build(&mut self, yard: EntityId, name: &str, at: CellCoord) -> EntityId {
        assert!(self.find(name, 0).is_none());
        self.request(yard, &format!("{name}_Build"));
        let blueprint = self.wait_for(name, 2500);
        self.request(blueprint, "Ability_PlaceBuilding");
        self.target(blueprint, AbilityTarget::Cell(at));
        assert_eq!(
            self.sim.position(blueprint).unwrap().cell_floor(),
            at,
            "{name}"
        );
        blueprint
    }

    fn money(&self, house: u32) -> i64 {
        self.sim
            .counter(
                ScopeTarget::House(HouseId(house)),
                self.symbols.counter("Economy_Credits").unwrap(),
            )
            .unwrap()
    }
}

#[test]
fn deploying_gi_preserves_its_cell_and_neighboring_infantry_subcell() {
    let mut s = Scenario::new(0);
    let at = cell(8, 8);
    let first = s.spawn("E1", 0, at);
    let neighbor = s.spawn("E1", 0, at);
    let first_slot = s.sim.ground_subcell(first).unwrap();
    let neighbor_slot = s.sim.ground_subcell(neighbor).unwrap();
    let neighbor_position = s.sim.position(neighbor).unwrap();
    let neighbor_health = s.sim.health(neighbor);
    assert_eq!(first_slot.0, at);
    assert_eq!(neighbor_slot.0, at);
    assert_ne!(first_slot.1, neighbor_slot.1);

    s.request(first, "E1_Deploy");
    assert!(!s.sim.is_alive(first), "GI deployment did not transform");
    let deployed = s.find("E1_FormDeployed", 0).expect("deployed GI");
    let deployed_slot = s
        .sim
        .ground_subcell(deployed)
        .expect("deployed GI occupies a subcell");
    assert_eq!(deployed_slot.0, at);
    assert_ne!(deployed_slot.1, neighbor_slot.1);
    assert!(s.sim.is_alive(neighbor));
    assert_eq!(s.sim.ground_subcell(neighbor), Some(neighbor_slot));
    assert_eq!(s.sim.position(neighbor), Some(neighbor_position));
    assert_eq!(s.sim.health(neighbor), neighbor_health);

    let third = s.spawn("E1", 0, at);
    let third_slot = s.sim.ground_subcell(third).unwrap();
    assert_eq!(third_slot.0, at);
    assert_ne!(third_slot.1, deployed_slot.1);
    assert_ne!(third_slot.1, neighbor_slot.1);

    s.request(deployed, "E1_Undeploy");
    assert!(
        !s.sim.is_alive(deployed),
        "GI undeployment did not transform"
    );
    let restored = s
        .sim
        .entities()
        .find(|&id| id != neighbor && id != third && s.sim.template(id) == s.symbols.template("E1"))
        .expect("restored GI");
    let restored_slot = s.sim.ground_subcell(restored).unwrap();
    assert_eq!(restored_slot.0, at);
    assert_ne!(restored_slot.1, neighbor_slot.1);
    assert_ne!(restored_slot.1, third_slot.1);
    assert_eq!(s.sim.ground_subcell(neighbor), Some(neighbor_slot));
    assert_eq!(s.sim.ground_subcell(third), Some(third_slot));
}

#[test]
fn both_sides_deploy_and_produce_from_their_actual_factories() {
    for (
        side,
        mcv,
        deploy,
        yard,
        power,
        refinery,
        miner,
        cargo,
        barracks,
        infantry,
        factory,
        tank,
        radar,
    ) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "CMIN",
            "Counter_ChronoOre",
            "GAPILE",
            "E1",
            "GAWEAP",
            "MTNK",
            "AMRADR",
        ),
        (
            1,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "HARV",
            "Counter_WarOre",
            "NAHAND",
            "E2",
            "NAWEAP",
            "HTNK",
            "NARADR",
        ),
    ] {
        let mut s = Scenario::new(side);
        let money = s.symbols.counter("Economy_Credits").unwrap();
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: 50_000,
            }])
            .unwrap();
        let mcv = s.spawn(mcv, 0, cell(7, 4));
        s.request(mcv, deploy);
        assert!(!s.sim.is_alive(mcv));
        let yard = s.wait_for(yard, 5);
        let plant = s.build(yard, power, cell(12, 4));
        assert_eq!(s.money(0), if side == 0 { 49_200 } else { 49_400 });
        s.build(yard, refinery, cell(16, 4));
        let worker = s.wait_for(miner, 50);
        let before_income = s.money(0);
        let cargo = s.symbols.counter(cargo).unwrap();
        let mut gathered = false;
        for _ in 0..3000 {
            s.sim.step(&[]).unwrap();
            gathered |= s.sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0;
            if gathered && s.money(0) > before_income {
                break;
            }
        }
        assert!(gathered, "{miner} never gathered the scene's ore");
        assert!(
            s.money(0) > before_income,
            "{miner} never delivered ore for credits"
        );
        assert_eq!(s.money(1), 0);
        let barracks = s.build(yard, barracks, cell(21, 4));
        s.request(barracks, &format!("{infantry}_Train"));
        let soldier = s.wait_for(infantry, 2500);
        if infantry == "E1" {
            s.request(soldier, "E1_Deploy");
            assert!(!s.sim.is_alive(soldier));
            let deployed = s.wait_for("E1_FormDeployed", 5);
            s.request(deployed, "E1_Undeploy");
            assert!(!s.sim.is_alive(deployed));
            s.wait_for("E1", 5);
        }
        let service = if side == 0 { "ENGINEER" } else { "SENGINEER" };
        s.request(barracks, &format!("{service}_Train"));
        let engineer = s.wait_for(service, 2500);
        let engineer_cell = s.sim.position(engineer).unwrap().cell_floor();
        s.sim
            .step(&[Command::Spawn {
                template: s.symbols.template("Terrain_NeutralMarker").unwrap(),
                house: HouseId(1),
                position: center(cell(50, 50)),
            }])
            .unwrap();
        let oil = s.spawn("CAOILD", 1, cell(engineer_cell.x + 2, engineer_cell.y));
        s.sim.set_presentation_enabled(true);
        s.request(engineer, "Engineer_Capture");
        s.target(engineer, AbilityTarget::Entity(oil));
        assert_eq!(s.sim.owner(oil), Some(HouseId(1)));
        let before_capture = s.money(0);
        // The miner continues working while the engineer walks into the building.
        // Attribute both commits rather than treating all income as a capture.
        let mut deliveries = 0;
        let mut payments = Vec::new();
        let mut advance =
            |s: &mut Scenario, frames: usize, wait_for_entry: bool, expected: &[i64]| {
                for _ in 0..frames {
                    s.sim.step(&[]).unwrap();
                    for receipt in s.sim.counter_receipts() {
                        if receipt.house == HouseId(0) && receipt.counter == money {
                            if receipt.source == worker {
                                deliveries += receipt.delta;
                            } else {
                                assert_eq!(receipt.source, oil);
                                payments.push(receipt.delta);
                            }
                        }
                    }
                    assert_eq!(
                        s.money(0),
                        before_capture + deliveries + payments.iter().sum::<i64>()
                    );
                    if wait_for_entry && !s.sim.is_alive(engineer) {
                        break;
                    }
                }
                assert_eq!(payments, expected);
            };
        advance(&mut s, 90, true, &[1000]);
        assert!(!s.sim.is_alive(engineer));
        assert_eq!(s.sim.owner(oil), Some(HouseId(0)));
        advance(&mut s, 110, false, &[1000, 20]);
        s.sim.set_presentation_enabled(false);
        assert_eq!(s.money(1), 0);
        let factory = s.build(yard, factory, cell(25, 2));
        s.request(factory, &format!("{tank}_Train"));
        s.wait_for(tank, 2500);
        assert!(!s.sim.radar_enabled(HouseId(0)));
        s.build(yard, radar, cell(12, 8));
        assert!(
            s.sim.radar_enabled(HouseId(0)),
            "{radar} should operate with sufficient power"
        );
        let before_sale = s.money(0);
        s.request(plant, "Structure_Sell");
        assert!(!s.sim.is_alive(plant));
        assert!(s.money(0) >= before_sale + if side == 0 { 400 } else { 300 });
        assert!(
            !s.sim.radar_enabled(HouseId(0)),
            "{radar} should lose power"
        );
        assert_eq!(s.money(1), 0);
    }
}

#[test]
fn both_tanks_explore_and_fire_using_pack_sight_and_weapons() {
    for (side, tank, target) in [(0, "MTNK", "HTNK"), (1, "HTNK", "MTNK")] {
        let mut s = Scenario::new(side);
        let attacker = s.spawn(tank, 0, cell(5, 25));
        let enemy = s.spawn(target, 1, cell(25, 25));
        let hp = s.sim.health(enemy).unwrap().0;
        assert_eq!(
            s.sim.fog_at(HouseId(0), cell(25, 25)),
            Some(FogCell::Unexplored)
        );
        s.sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![attacker],
                target: cell(22, 25),
                append: false,
            }])
            .unwrap();
        let mut seen = false;
        let mut damaged = false;
        for _ in 0..1000 {
            s.sim.step(&[]).unwrap();
            seen |= s.sim.fog_at(HouseId(0), cell(25, 25)) == Some(FogCell::Visible);
            damaged |= s.sim.health(enemy).is_none_or(|(current, _)| current < hp);
            if seen && damaged {
                break;
            }
        }
        assert!(seen, "{tank} never explored the enemy cell");
        assert!(damaged, "{tank} never damaged the visible enemy");
    }
}

#[test]
fn powered_beam_defenses_are_built_and_obey_the_power_gate() {
    use engine_sim::PresentationEvent;

    for (side, yard, plant, refinery, radar, defense, weapon) in [
        (
            0,
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "AMRADR",
            "ATESLA",
            "PrismShot",
        ),
        (
            1,
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "NARADR",
            "TESLA",
            "Ability_TeslaDefenseFire",
        ),
    ] {
        let mut s = Scenario::new(side);
        let money = s.symbols.counter("Economy_Credits").unwrap();
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: 20_000,
            }])
            .unwrap();
        let factory = s.spawn(yard, 0, cell(7, 4));
        s.build(factory, plant, cell(12, 4));
        s.build(factory, refinery, cell(16, 4));
        s.build(factory, radar, cell(21, 4));
        let gun = s.build(factory, defense, cell(14, 9));
        assert_eq!(
            s.sim.counter(
                ScopeTarget::Entity(gun),
                s.symbols.counter("Power_Consumption").unwrap()
            ),
            Some(75)
        );
        let supply = s.symbols.counter("Power_Supply").unwrap();
        let available = s
            .sim
            .counter(ScopeTarget::House(HouseId(0)), supply)
            .unwrap();
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: supply,
                delta: -available,
            }])
            .unwrap();
        // Keep the target away from the refinery's active ore-hauling route.
        let target = s.spawn("E1", 1, cell(14, 15));
        let hp = s.sim.health(target).unwrap().0;
        s.sim.set_presentation_enabled(true);
        for _ in 0..100 {
            s.sim.step(&[]).unwrap();
            assert!(!s.sim.presentation_events().iter().any(|event| matches!(event, PresentationEvent::WeaponFired { source, .. } if *source == gun)), "{defense} fired without power");
        }
        assert_eq!(
            s.sim.health(target).unwrap().0,
            hp,
            "{defense} damaged without power"
        );
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: supply,
                delta: 500,
            }])
            .unwrap();
        let expected = s.symbols.ability(weapon).unwrap();
        let mut fired = s.sim.presentation_events().iter().any(|event| matches!(event, PresentationEvent::WeaponFired { source, ability, .. } if *source == gun && *ability == expected));
        for _ in 0..120 {
            if fired {
                break;
            }
            s.sim.step(&[]).unwrap();
            fired |= s.sim.presentation_events().iter().any(|event| matches!(event, PresentationEvent::WeaponFired { source, ability, .. } if *source == gun && *ability == expected));
            if fired {
                break;
            }
        }
        assert!(fired, "{defense} did not produce the configured weapon cue");
        assert!(
            s.sim.health(target).is_none_or(|(current, _)| current < hp),
            "{defense} hit had no observable damage"
        );
    }
}

#[test]
fn defenses_require_placement_and_sentry_requires_power() {
    for (side, mcv, deploy, yard, power, barracks, defense) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAPILE",
            "GAPILL",
        ),
        (
            1,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAHAND",
            "NALASR",
        ),
    ] {
        let mut s = Scenario::new(side);
        let money = s.symbols.counter("Economy_Credits").unwrap();
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: 20_000,
            }])
            .unwrap();
        let mcv = s.spawn(mcv, 0, cell(7, 4));
        s.request(mcv, deploy);
        let yard = s.wait_for(yard, 5);
        let plant = s.build(yard, power, cell(12, 4));
        s.build(yard, barracks, cell(16, 4));
        s.request(yard, &format!("{defense}_Build"));
        let blueprint = s.wait_for(defense, 2500);
        let enemy = s.spawn("AMCV", 1, cell(10, 8));
        let initial = s.sim.health(enemy).unwrap().0;
        for _ in 0..80 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(
            s.sim.health(enemy).unwrap().0,
            initial,
            "unplaced {defense} fired"
        );
        s.request(blueprint, "Ability_PlaceBuilding");
        s.target(blueprint, AbilityTarget::Cell(cell(12, 9)));
        for _ in 0..80 {
            s.sim.step(&[]).unwrap();
        }
        let powered = s.sim.health(enemy).unwrap().0;
        assert!(powered < initial, "powered {defense} failed to fire");
        s.request(plant, "Structure_Sell");
        let low_start = s.sim.health(enemy).unwrap().0;
        for _ in 0..100 {
            s.sim.step(&[]).unwrap();
        }
        let low_end = s.sim.health(enemy).unwrap().0;
        if side == 0 {
            assert!(low_end < low_start, "unpowered pillbox should still fire");
        } else {
            assert_eq!(low_end, low_start, "unpowered sentry fired");
            s.build(yard, power, cell(12, 4));
            for _ in 0..80 {
                s.sim.step(&[]).unwrap();
            }
            assert!(
                s.sim.health(enemy).unwrap().0 < low_end,
                "sentry did not resume after power returned"
            );
        }
    }
}

#[test]
fn low_power_slows_and_restoring_power_resumes_real_infantry_production() {
    for (side, mcv, deploy, yard, power, barracks, infantry) in [
        (0, "AMCV", "AMCV_Deploy", "GACNST", "GAPOWR", "GAPILE", "E1"),
        (1, "SMCV", "SMCV_Deploy", "NACNST", "NAPOWR", "NAHAND", "E2"),
    ] {
        let mut durations = Vec::new();
        for low_power in [false, true] {
            let mut s = Scenario::new(side);
            let money = s.symbols.counter("Economy_Credits").unwrap();
            s.sim
                .step(&[Command::AddCounter {
                    target: ScopeTarget::House(HouseId(0)),
                    counter: money,
                    delta: 20_000,
                }])
                .unwrap();
            let mcv = s.spawn(mcv, 0, cell(7, 4));
            s.request(mcv, deploy);
            let yard = s.wait_for(yard, 5);
            let plant = s.build(yard, power, cell(12, 4));
            let barracks = s.build(yard, barracks, cell(16, 4));
            if low_power {
                s.request(plant, "Structure_Sell");
                for _ in 0..16 {
                    s.sim.step(&[]).unwrap();
                }
            }
            let start = s.sim.frame();
            s.request(barracks, &format!("{infantry}_Train"));
            let soldier = s.wait_for(infantry, 1000);
            durations.push(s.sim.frame() - start);
            if low_power {
                s.sim.step(&[Command::Despawn { entity: soldier }]).unwrap();
                s.build(yard, power, cell(12, 4));
                for _ in 0..16 {
                    s.sim.step(&[]).unwrap();
                }
                let start = s.sim.frame();
                s.request(barracks, &format!("{infantry}_Train"));
                s.wait_for(infantry, 1000);
                let restored = s.sim.frame() - start;
                assert!(
                    restored < durations[1],
                    "{infantry} did not speed up after restoring power: {durations:?}, restored={restored}"
                );
            }
        }
        assert!(
            durations[1] > durations[0],
            "{infantry} low power did not slow production: {durations:?}"
        );
    }
}

#[test]
fn manual_gem_order_delivers_value_for_both_refinery_miners() {
    for (side, mcv, deploy, yard, power, refinery, miner, cargo) in [
        (
            0,
            "AMCV",
            "AMCV_Deploy",
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "CMIN",
            "Counter_ChronoGem",
        ),
        (
            1,
            "SMCV",
            "SMCV_Deploy",
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "HARV",
            "Counter_WarGem",
        ),
    ] {
        let mut s = Scenario::new_with_resource(side, "TileResource_GemField");
        let money = s.symbols.counter("Economy_Credits").unwrap();
        s.sim
            .step(&[Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: 20_000,
            }])
            .unwrap();
        let mcv = s.spawn(mcv, 0, cell(7, 4));
        s.request(mcv, deploy);
        let yard = s.wait_for(yard, 5);
        s.build(yard, power, cell(12, 4));
        s.build(yard, refinery, cell(16, 4));
        let worker = s.wait_for(miner, 50);
        let gem = TileResourceId(
            s.symbols
                .iter()
                .find(|entry| {
                    entry.kind == RuleKind::TileResource && entry.name == "TileResource_GemField"
                })
                .unwrap()
                .id,
        );
        let before = s.money(0);
        s.sim
            .step(&[Command::Gather {
                house: HouseId(0),
                entities: vec![worker],
                resource: gem,
                target: Some(cell(20, 9)),
            }])
            .unwrap();
        assert_eq!(s.sim.gather_resource(worker), Some(gem));
        let cargo = s.symbols.counter(cargo).unwrap();
        let mut gathered = false;
        for _ in 0..3000 {
            s.sim.step(&[]).unwrap();
            gathered |= s.sim.counter(ScopeTarget::Entity(worker), cargo).unwrap() > 0;
            if gathered && s.money(0) > before {
                break;
            }
        }
        assert!(
            gathered && s.money(0) > before,
            "{miner} did not gather and deliver gems"
        );
        assert_eq!(s.money(1), 0);
    }
}
