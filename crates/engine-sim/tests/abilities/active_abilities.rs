// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime acceptance built from the checked-in two-stage INI source.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, TemplateId, compile_ini};
use engine_sim::{
    AbilityTarget, CastPhase, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const SOURCE: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini");
const ENTITIES: &str = "\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Vehicle]\nLocomotor=Track\nTags=VehicleTypes\n[Entity:Immune]\nTags=VehicleTypes,ChronoImmune\n[Entity:Building]\nTags=VehicleTypes,BuildingTypes\n[Entity:Blocker]\n";
fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
                        (
                            cell(x, y),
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
struct Fixture {
    sim: Sim,
    caster: EntityId,
    ally: EntityId,
    enemy: EntityId,
    immune: EntityId,
    building: EntityId,
    blocker: EntityId,
    ability: AbilityId,
    sick: engine_schema::TagId,
    money: engine_schema::CounterId,
    vehicle: TemplateId,
}
fn fixture(ability_fields: &str) -> Fixture {
    compile_ini("04-original.ini", SOURCE).unwrap();
    let normalized = SOURCE.replace("\r\n", "\n");
    let input = normalized.replace(
        "TriggerMode=Active\n",
        &format!("TriggerMode=Active\n{ability_fields}"),
    );
    let input =
        format!("{input}{ENTITIES}\n[Counter:Money]\nScope=House\nMin=0\nMax=300\nInitial=200\n");
    let c = compile_ini("04-runtime.ini", &input).unwrap();
    let caster_type = c.symbols.template("GAWEAP_CHRONO").unwrap();
    let vehicle = c.symbols.template("Vehicle").unwrap();
    let immune_type = c.symbols.template("Immune").unwrap();
    let building_type = c.symbols.template("Building").unwrap();
    let blocker_type = c.symbols.template("Blocker").unwrap();
    let ability = c.rules.templates()[caster_type.0 as usize].abilities[0];
    let sick = c.symbols.tag("Tag_ChronoSick").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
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
        map(),
    )
    .unwrap();
    let spawn = |template: TemplateId, house, x, y| Command::Spawn {
        template,
        house: HouseId(house),
        position: pos(x, y),
    };
    sim.step(&[
        spawn(caster_type, 0, 1, 1),
        spawn(vehicle, 0, 4, 4),
        spawn(vehicle, 1, 5, 4),
        spawn(immune_type, 0, 4, 5),
        spawn(building_type, 1, 3, 4),
        spawn(blocker_type, 1, 9, 9),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    Fixture {
        sim,
        caster: ids[0],
        ally: ids[1],
        enemy: ids[2],
        immune: ids[3],
        building: ids[4],
        blocker: ids[5],
        ability,
        sick,
        money,
        vehicle,
    }
}
fn request(f: &mut Fixture) {
    f.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: f.caster.into(),
            ability: f.ability,
        }])
        .unwrap();
}
fn select(f: &mut Fixture, x: i32, y: i32) {
    let pending = f.sim.cast_sessions(f.caster).into_iter().next().unwrap();
    let cast = pending.id;
    f.sim
        .step(&[Command::SelectAbilityTarget {
            stage: pending.stage,
            attempt: pending.attempt,
            house: HouseId(0),
            caster: f.caster.into(),
            cast,
            target: AbilityTarget::Cell(cell(x, y)),
        }])
        .unwrap();
}

#[test]
fn original_chronosphere_captures_filters_and_retries_blocked_destination_on_selection() {
    let mut f = fixture("");
    request(&mut f);
    select(&mut f, 4, 4);
    let cast = f.sim.cast_sessions(f.caster).into_iter().next().unwrap();
    assert_eq!(cast.stage, 1);
    assert_eq!(
        cast.captured
            .iter()
            .map(|&(id, _, _)| id)
            .collect::<Vec<_>>(),
        vec![f.ally, f.enemy]
    );
    select(&mut f, 9, 9);
    let blocked = f.sim.cast_sessions(f.caster).into_iter().next().unwrap();
    assert_eq!(blocked.phase, CastPhase::WaitingForTarget);
    assert_eq!(blocked.attempt, cast.attempt + 1);
    assert!(blocked.selected.is_none());
    assert_eq!(f.sim.position(f.ally), Some(pos(4, 4)));
    assert_eq!(f.sim.position(f.enemy), Some(pos(5, 4)));
    f.sim
        .step(&[Command::Despawn { entity: f.blocker }])
        .unwrap();
    assert!(f.sim.cast_sessions(f.caster).into_iter().next().is_some());
    assert_eq!(f.sim.position(f.ally), Some(pos(4, 4)));
    // A duplicate of the first blocked packet cannot take effect just because
    // the blocker has moved. The player must choose the destination again.
    f.sim
        .step(&[Command::SelectAbilityTarget {
            stage: cast.stage,
            attempt: cast.attempt,
            house: HouseId(0),
            caster: f.caster.into(),
            cast: cast.id,
            target: AbilityTarget::Cell(cell(9, 9)),
        }])
        .unwrap();
    assert_eq!(f.sim.position(f.ally), Some(pos(4, 4)));
    assert_eq!(f.sim.cast_sessions(f.caster), vec![blocked]);
    select(&mut f, 9, 9);
    assert!(f.sim.cast_sessions(f.caster).into_iter().next().is_none());
    assert_eq!(f.sim.position(f.ally), Some(pos(9, 9)));
    assert_eq!(f.sim.position(f.enemy), Some(pos(10, 9)));
    assert_eq!(f.sim.position(f.immune), Some(pos(4, 5)));
    assert_eq!(f.sim.position(f.building), Some(pos(3, 4)));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.ally), f.sick));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.enemy), f.sick));
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.immune), f.sick));
}

#[test]
fn destroyed_captured_member_cancels_and_reused_slot_does_not_restore_session() {
    let mut f = fixture("");
    request(&mut f);
    select(&mut f, 4, 4);
    let before = f.sim.state_hash();
    f.sim.step(&[Command::Despawn { entity: f.enemy }]).unwrap();
    assert!(f.sim.cast_sessions(f.caster).into_iter().next().is_none());
    assert_ne!(f.sim.state_hash(), before);
    let old = f.enemy;
    f.sim
        .step(&[Command::Spawn {
            template: f.vehicle,
            house: HouseId(1),
            position: pos(5, 4),
        }])
        .unwrap();
    let replacement = f
        .sim
        .entities()
        .find(|&id| f.sim.position(id) == Some(pos(5, 4)))
        .unwrap();
    assert_ne!(replacement, old);
    assert!(!f.sim.is_alive(old));
    assert!(f.sim.cast_sessions(f.caster).into_iter().next().is_none());
}

#[test]
fn prepay_and_installments_refund_on_cancel() {
    for (mode, expected_at_request, expected_after_one) in
        [("Prepay", 110, 110), ("DuringCharge", 200, 170)]
    {
        let fields = format!("ChargeTime=3\nCostMode={mode}\nCost=Money(90)\n");
        let mut f = fixture(&fields);
        let counter = f.money;
        request(&mut f);
        assert_eq!(
            f.sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(expected_at_request)
        );
        f.sim.step(&[]).unwrap();
        assert_eq!(
            f.sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(expected_after_one)
        );
        let cast = f.sim.cast_sessions(f.caster).into_iter().next().unwrap().id;
        f.sim
            .step(&[Command::CancelOperation {
                house: HouseId(0),
                operation: engine_sim::OperationId::Cast {
                    caster: f.caster.into(),
                    cast,
                },
            }])
            .unwrap();
        assert_eq!(
            f.sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(200)
        );
    }
}

#[test]
fn pay_on_cast_is_atomic_and_cooldown_blocks_new_request() {
    let mut f = fixture("CostMode=PayOnCast\nCost=Money(90)\nCooldown=3\n");
    request(&mut f);
    select(&mut f, 4, 4);
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(200)
    );
    select(&mut f, 9, 9);
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(200)
    );
    f.sim
        .step(&[Command::Despawn { entity: f.blocker }])
        .unwrap();
    select(&mut f, 9, 9);
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(110)
    );
    assert!(f.sim.ability_cooldown_until(f.caster, f.ability).is_some());
    request(&mut f);
    assert!(f.sim.cast_sessions(f.caster).into_iter().next().is_none());
    assert!(
        f.sim
            .ability_diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::AbilityDiagnosticKind::Cooldown)
    );
}

#[test]
fn installment_waits_when_house_funds_are_short_then_continues() {
    let mut f = fixture("ChargeTime=3\nCostMode=DuringCharge\nCost=Money(90)\n");
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: f.money,
            delta: -190,
        }])
        .unwrap();
    request(&mut f);
    f.sim.step(&[]).unwrap();
    assert_eq!(
        f.sim
            .cast_sessions(f.caster)
            .into_iter()
            .next()
            .unwrap()
            .charged_frames,
        0
    );
    let hash = f.sim.state_hash();
    let view = f
        .sim
        .observe_ability(HouseId(0), f.caster, f.ability)
        .unwrap();
    assert_eq!(view.phase, engine_sim::UiAbilityPhase::Charging);
    assert!(view.waiting_for_funds);
    assert_eq!(view.progress.unwrap().whole, 0);
    assert_eq!(
        f.sim.observe_ability(HouseId(1), f.caster, f.ability),
        Err(engine_sim::UiObservationError::NotOwner)
    );
    assert_eq!(hash, f.sim.state_hash());
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(10)
    );
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: f.money,
            delta: 40,
        }])
        .unwrap();
    assert_eq!(
        f.sim
            .cast_sessions(f.caster)
            .into_iter()
            .next()
            .unwrap()
            .charged_frames,
        1
    );
    assert!(
        !f.sim
            .observe_ability(HouseId(0), f.caster, f.ability)
            .unwrap()
            .waiting_for_funds
    );
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(20)
    );
    let cast = f.sim.cast_sessions(f.caster).into_iter().next().unwrap().id;
    f.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: engine_sim::OperationId::Cast {
                caster: f.caster.into(),
                cast,
            },
        }])
        .unwrap();
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(50)
    );
}

#[test]
fn stale_and_unauthorized_inputs_are_diagnostic_and_do_not_halt() {
    let mut f = fixture("");
    request(&mut f);
    let id = f.sim.cast_sessions(f.caster).into_iter().next().unwrap().id;
    f.sim
        .step(&[
            Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(1),
                caster: f.caster.into(),
                cast: id,
                target: AbilityTarget::Cell(cell(4, 4)),
            },
            Command::CancelOperation {
                house: HouseId(0),
                operation: engine_sim::OperationId::Cast {
                    caster: f.caster.into(),
                    cast: engine_sim::CastId(id.0 + 1),
                },
            },
        ])
        .unwrap();
    let state = f.sim.cast_sessions(f.caster).into_iter().next().unwrap();
    assert_eq!(state.id, id);
    assert_eq!(state.stage, 0);
    assert!(
        f.sim
            .ability_diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::AbilityDiagnosticKind::NotOwner)
    );
    assert!(
        f.sim
            .ability_diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::AbilityDiagnosticKind::InvalidCast)
    );
    select(&mut f, 4, 4);
    assert_eq!(
        f.sim
            .cast_sessions(f.caster)
            .into_iter()
            .next()
            .unwrap()
            .stage,
        1
    );
}

#[test]
fn active_map_casts_are_rejected_by_no_map_initialization() {
    let normalized = SOURCE.replace("\r\n", "\n");
    let compilation = compile_ini("04-no-map.ini", &normalized).unwrap();
    assert!(Sim::try_new(compilation.rules, 2).is_err());
}

#[test]
fn empty_capture_requires_another_first_selection() {
    let mut f = fixture("CostMode=PayOnCast\nCost=Money(30)\n");
    request(&mut f);
    select(&mut f, 15, 15);
    let cast = f.sim.cast_sessions(f.caster).into_iter().next().unwrap();
    assert_eq!(cast.stage, 0);
    assert!(cast.captured.is_empty());
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(200)
    );
    select(&mut f, 4, 4);
    assert_eq!(
        f.sim
            .cast_sessions(f.caster)
            .into_iter()
            .next()
            .unwrap()
            .stage,
        1
    );
}

#[test]
fn stale_first_cell_cannot_advance_the_second_target_or_replace_pending_input() {
    let mut f = fixture("CostMode=PayOnCast\nCost=Money(10)\n");
    request(&mut f);
    let initial = f.sim.cast_sessions(f.caster).remove(0);
    let choose = |point| Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: f.caster.into(),
        cast: initial.id,
        target: AbilityTarget::Cell(point),
    };
    let pick = choose(cell(4, 4));
    f.sim.step(&[pick.clone(), choose(cell(15, 15))]).unwrap();
    let after_first = f.sim.cast_sessions(f.caster).remove(0);
    assert_eq!(after_first.captured.len(), 2);
    assert_eq!(after_first.stage, 1);
    for late in [pick, choose(cell(8, 7))] {
        f.sim.step(&[late]).unwrap();
        assert_eq!(f.sim.cast_sessions(f.caster), vec![after_first.clone()]);
        assert!(
            f.sim
                .ability_diagnostics()
                .iter()
                .any(|d| d.kind == engine_sim::AbilityDiagnosticKind::InvalidTarget)
        );
        assert_eq!(f.sim.position(f.ally), Some(pos(4, 4)));
        assert_eq!(
            f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
            Some(200)
        );
    }
    select(&mut f, 8, 7);
    assert_eq!(f.sim.position(f.ally), Some(pos(8, 7)));
    assert_eq!(
        f.sim.counter(ScopeTarget::House(HouseId(0)), f.money),
        Some(190)
    );
}
