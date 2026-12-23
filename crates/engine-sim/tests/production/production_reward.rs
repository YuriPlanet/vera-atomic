// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Position, ProductionDiagnosticKind, ScopeTarget, Sim,
};
use std::sync::Arc;

// The same original is compiled by the schema fixture test and exercised here.
const INI: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini");

struct Case {
    sim: Sim,
    factory: TemplateId,
    radar: TemplateId,
    infantry: TemplateId,
    reward: TemplateId,
    build: AbilityId,
    progress: CounterId,
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn setup() -> Case {
    setup_with_ini(INI)
}
fn setup_with_ini(input: &str) -> Case {
    let c = compile_ini("06_production_reward.ini", input).unwrap();
    let factory = c.symbols.template("NAWEAP").unwrap();
    let radar = c.symbols.template("NARADR").unwrap();
    let infantry = c.symbols.template("E2").unwrap();
    let reward = c.symbols.template("HTNK").unwrap();
    let build = *c.rules.templates()[factory.0 as usize]
        .abilities
        .iter()
        .find(|id| c.rules.abilities[id.0 as usize].produce_entity == Some(infantry))
        .unwrap();
    let progress = c.symbols.counter("NARADR_ProducedCount").unwrap();
    let cells = (0..16)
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
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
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
    Case {
        sim: Sim::try_new_on_map(c.rules, houses, map).unwrap(),
        factory,
        radar,
        infantry,
        reward,
        build,
        progress,
    }
}

#[test]
fn prepayment_respects_a_nonzero_house_minimum() {
    let input = INI.replace("\r\n", "\n").replace(
        "Min=0\nMax=2147483647\nInitial=0",
        "Min=5\nMax=2147483647\nInitial=5",
    );
    let mut s = setup_with_ini(&input);
    let progress = add_progress(&s, 0, 14);
    s.sim
        .step(&[progress, spawn(s.factory, 0, 2, 2), spawn(s.radar, 0, 8, 8)])
        .unwrap();
    assert_eq!(count(&s, 0), 9);
    let factory = children(&s, s.factory, 0)[0];
    assert_eq!(s.sim.production_queue(factory).len(), 1);
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(count(&s, 0), 9);
    assert!(s.sim.production_queue(factory).is_empty());
    let progress = add_progress(&s, 0, 6);
    s.sim.step(&[progress]).unwrap();
    assert_eq!(count(&s, 0), 5);
    assert_eq!(s.sim.production_queue(factory).len(), 1);
}
fn spawn(template: TemplateId, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: pos(x, y),
    }
}
fn request(factory: EntityId, house: u32, ability: AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(house),
        caster: factory.into(),
        ability,
    }
}
fn count(s: &Case, house: u32) -> i64 {
    s.sim
        .counter(ScopeTarget::House(HouseId(house)), s.progress)
        .unwrap()
}
fn children(s: &Case, template: TemplateId, house: u32) -> Vec<EntityId> {
    s.sim
        .entities()
        .filter(|&e| s.sim.template(e) == Some(template) && s.sim.owner(e) == Some(HouseId(house)))
        .collect()
}
fn add_progress(s: &Case, house: u32, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(HouseId(house)),
        counter: s.progress,
        delta,
    }
}

#[test]
fn real_ejections_count_only_for_the_radars_house_and_tenth_pays_once() {
    let mut s = setup();
    s.sim
        .step(&[
            spawn(s.factory, 0, 2, 2),
            spawn(s.radar, 0, 8, 8),
            spawn(s.factory, 1, 11, 11),
        ])
        .unwrap();
    let f0 = children(&s, s.factory, 0)[0];
    let f1 = children(&s, s.factory, 1)[0];
    s.sim.step(&[request(f1, 1, s.build)]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(count(&s, 1), 0);
    for expected in 1..=10 {
        s.sim.step(&[request(f0, 0, s.build)]).unwrap();
        s.sim.step(&[]).unwrap();
        let infantry = children(&s, s.infantry, 0);
        assert_eq!(infantry.len(), 1);
        if expected < 10 {
            assert_eq!(count(&s, 0), expected);
        }
        s.sim
            .step(&[Command::Despawn {
                entity: infantry[0],
            }])
            .unwrap();
    }
    assert_eq!(count(&s, 0), 0);
    // The reward either has already ejected or remains in the paid queue.
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(children(&s, s.reward, 0).len(), 1);
    assert_eq!(children(&s, s.reward, 1).len(), 0);
    assert_eq!(count(&s, 1), 0);
}

#[test]
fn blocked_exit_does_not_count_and_resumes_after_unblocking() {
    let mut s = setup();
    s.sim
        .step(&[
            spawn(s.factory, 0, 2, 2),
            spawn(s.radar, 0, 8, 8),
            spawn(s.radar, 0, 3, 2),
            spawn(s.radar, 0, 2, 3),
        ])
        .unwrap();
    let f = children(&s, s.factory, 0)[0];
    let blockers = children(&s, s.radar, 0);
    s.sim.step(&[request(f, 0, s.build)]).unwrap();
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(count(&s, 0), 0);
    assert!(children(&s, s.infantry, 0).is_empty());
    s.sim
        .step(&[Command::Despawn {
            entity: blockers[1],
        }])
        .unwrap();
    assert_eq!(count(&s, 0), 1);
    assert_eq!(children(&s, s.infantry, 0).len(), 1);
}

#[test]
fn threshold_remainder_waits_for_a_factory_and_paid_order_refunds_on_loss() {
    let mut s = setup();
    let progress = add_progress(&s, 0, 25);
    s.sim.step(&[progress]).unwrap();
    assert_eq!(count(&s, 0), 25);
    s.sim
        .step(&[spawn(s.factory, 0, 2, 2), spawn(s.factory, 0, 6, 2)])
        .unwrap();
    let factories = children(&s, s.factory, 0);
    assert_eq!(count(&s, 0), 25);
    s.sim.step(&[spawn(s.radar, 0, 8, 8)]).unwrap();
    assert_eq!(count(&s, 0), 5);
    assert_eq!(s.sim.production_queue(factories[0]).len(), 1);
    assert_eq!(s.sim.production_queue(factories[1]).len(), 1);
    s.sim
        .step(&[Command::Despawn {
            entity: factories[0],
        }])
        .unwrap();
    // Refund is consumed only if another factory can accept it.
    assert_eq!(count(&s, 0), 15);
    s.sim.step(&[]).unwrap();
    assert_eq!(count(&s, 0), 5);
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(children(&s, s.reward, 0).len(), 2);
}

#[test]
fn losing_the_last_radar_pauses_progress_and_two_ejections_cross_one_threshold() {
    let mut s = setup();
    s.sim
        .step(&[
            spawn(s.factory, 0, 2, 2),
            spawn(s.factory, 0, 6, 2),
            spawn(s.radar, 0, 8, 8),
        ])
        .unwrap();
    let factories = children(&s, s.factory, 0);
    let finish_pair = |s: &mut Case| {
        let requests: Vec<_> = factories.iter().map(|&f| request(f, 0, s.build)).collect();
        s.sim.step(&requests).unwrap();
        s.sim.step(&[]).unwrap();
        let infantry = children(s, s.infantry, 0);
        assert_eq!(infantry.len(), 2);
        let despawns: Vec<_> = infantry
            .into_iter()
            .map(|entity| Command::Despawn { entity })
            .collect();
        s.sim.step(&despawns).unwrap();
    };
    for expected in [2, 4, 6, 8] {
        finish_pair(&mut s);
        assert_eq!(count(&s, 0), expected);
    }
    let last_radar = children(&s, s.radar, 0)[0];
    s.sim
        .step(&[Command::Despawn { entity: last_radar }])
        .unwrap();
    finish_pair(&mut s);
    assert_eq!(count(&s, 0), 8);
    assert!(
        factories
            .iter()
            .all(|&f| s.sim.production_queue(f).is_empty())
    );
    s.sim.step(&[spawn(s.radar, 0, 8, 8)]).unwrap();
    finish_pair(&mut s);
    assert_eq!(count(&s, 0), 0);
    assert_eq!(s.sim.production_queue(factories[0]).len(), 1);
    assert!(s.sim.production_queue(factories[1]).is_empty());
    s.sim.step(&[]).unwrap();
    assert_eq!(children(&s, s.reward, 0).len(), 1);
}

#[test]
fn rejected_requests_cannot_spend_the_produced_event_budget() {
    let guards = vec!["Cond_Always()"; 4095].join(",");
    let input = INI.replace("\r\n", "\n").replace(
        "[Ability:NARADR_ProduceE2]\nTriggerMode=Active",
        &format!("[Ability:NARADR_ProduceE2]\nTriggerMode=Active\nStartCondition={guards},Cond_OwnerHasEntityWithTag(Tech_Radar)"),
    );
    let mut s = setup_with_ini(&input);
    s.sim
        .step(&[
            spawn(s.factory, 0, 2, 2),
            spawn(s.factory, 1, 6, 2),
            spawn(s.radar, 1, 8, 8),
        ])
        .unwrap();
    let first = children(&s, s.factory, 0)[0];
    let second = children(&s, s.factory, 1)[0];
    s.sim.step(&[request(second, 1, s.build)]).unwrap();
    let requests = vec![request(first, 0, s.build); 24];
    s.sim.step(&requests).unwrap();
    assert!(
        s.sim
            .production_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == ProductionDiagnosticKind::AdmissionWorkLimit)
    );
    assert!(s.sim.diagnostics().is_empty());
    assert_eq!(count(&s, 1), 1);
    assert_eq!(children(&s, s.infantry, 1).len(), 1);
}

#[test]
fn a_continuously_woken_house_cannot_starve_another_houses_reward() {
    let guards = vec!["Cond_Always()"; 4095].join(",");
    let input = INI.replace("\r\n", "\n").replace(
        "StartCondition=Cond_OwnerHasEntityWithTag(Tech_Radar),Cond_OwnerHasEntityWithTag(Factory_War)",
        &format!("StartCondition={guards},Cond_OwnerHasEntityWithTag(Tech_Radar)"),
    );
    let mut s = setup_with_ini(&input);
    let mut commands: Vec<_> = (0..17).map(|i| spawn(s.factory, 0, i % 8, i / 8)).collect();
    commands.extend([
        spawn(s.factory, 1, 10, 10),
        spawn(s.radar, 1, 8, 8),
        add_progress(&s, 0, 10),
        add_progress(&s, 1, 10),
    ]);
    s.sim.step(&commands).unwrap();
    assert_eq!(count(&s, 1), 10);
    for _ in 0..3 {
        let wake = add_progress(&s, 0, 1);
        s.sim.step(&[wake]).unwrap();
    }
    assert_eq!(count(&s, 0), 13);
    assert_eq!(count(&s, 1), 0);
    assert_eq!(children(&s, s.reward, 1).len(), 1);
}

#[test]
fn income_during_a_partial_pass_cannot_starve_the_last_factory() {
    let guards = vec!["Cond_Always()"; 4095].join(",");
    let input = INI.replace("\r\n", "\n").replace(
        "StartCondition=Cond_OwnerHasEntityWithTag(Tech_Radar),Cond_OwnerHasEntityWithTag(Factory_War)",
        &format!("StartCondition={guards},Cond_OwnerHasEntityWithTag(Tech_Radar)"),
    );
    let input = format!(
        "{input}\n[Entity:Last]\nAbilities=Earn\n[Ability:Earn]\nTriggerMode=Auto\nQueueManager=NARADR_ProductionQueue\nChargeTime=500\nCostMode=Prepay\nCost=NARADR_ProducedCount(10)\nProduceEntity=HTNK\n"
    );
    let last = compile_ini("tail.ini", &input)
        .unwrap()
        .symbols
        .template("Last")
        .unwrap();
    for income in [0, 1] {
        let mut s = setup_with_ini(&input);
        let mut commands: Vec<_> = (0..17).map(|i| spawn(s.factory, 0, i % 8, i / 8)).collect();
        commands.extend([spawn(last, 0, 10, 10), add_progress(&s, 0, 10000)]);
        s.sim.step(&commands).unwrap();
        let tail = children(&s, last, 0)[0];
        assert!(s.sim.production_queue(tail).is_empty());
        for frame in 2..=300 {
            let orders = (income != 0)
                .then(|| add_progress(&s, 0, income))
                .into_iter()
                .collect::<Vec<_>>();
            s.sim.step(&orders).unwrap();
            assert_eq!(s.sim.production_queue(tail).len(), 1, "frame {frame}");
            assert_eq!(count(&s, 0), 9990 + (frame - 1) * income);
            if income == 0 {
                break;
            }
        }
    }
}
