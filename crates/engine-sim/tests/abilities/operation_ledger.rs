// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure-INI operation lifecycle regressions through public commands and views.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, QueueManagerId, TemplateId, compile_ini};
use engine_sim::{
    AbilityTarget, CastPhase, Command, EntityId, HouseId, HouseSetup, OperationId, Position,
    ScopeTarget, Sim, UiAbilityPhase, UiProductionPhase, UiQueueRef,
};
use std::sync::Arc;

struct Case {
    sim: Sim,
    factory: TemplateId,
    queued: AbilityId,
    direct: AbilityId,
    money: CounterId,
    result: CounterId,
    manager: QueueManagerId,
    entities: Vec<EntityId>,
}

fn case(scope: &str, mode: &str, initial: i64, amount: i64) -> Case {
    let ini = format!(
        "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial={initial}\n\
[Counter:Result]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Factory]\nAbilities=Queued,Direct\n\
[QueueManager:Queue]\nScope={scope}\nCapacity=4\n\
[Ability:Queued]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=4\n\
CostMode={mode}\nCost=Money({amount})\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_AddCounter(OwnerHouse,Result,1)\n\
[Ability:Direct]\nTriggerMode=Active\nChargeTime=100\nCostMode=Prepay\nCost=Money({amount})\n\
Effects=Eff_AddCounter(OwnerHouse,Result,1)\n"
    );
    let c = compile_ini("operation-ledger.ini", &ini).unwrap();
    let factory = c.symbols.template("Factory").unwrap();
    let queued = c.symbols.ability("Queued").unwrap();
    let direct = c.symbols.ability("Direct").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let result = c.symbols.counter("Result").unwrap();
    let manager = c.rules.abilities[queued.0 as usize].queue_manager.unwrap();
    let cells = (0..6)
        .flat_map(|y| {
            (0..6).map(move |x| {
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
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let spawn = |house, x| Command::Spawn {
        template: factory,
        house: HouseId(house),
        position: position(x, 0),
    };
    sim.step(&[spawn(0, 0), spawn(0, 2), spawn(1, 4)]).unwrap();
    let entities = sim.entities().collect();
    Case {
        sim,
        factory,
        queued,
        direct,
        money,
        result,
        manager,
        entities,
    }
}

fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}
fn request(caster: EntityId, ability: AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }
}
fn balance(c: &Case) -> i64 {
    c.sim
        .counter(ScopeTarget::House(HouseId(0)), c.money)
        .unwrap()
}
fn submit(c: &mut Case, command: Command) -> OperationId {
    c.sim
        .step_with_ability_receipts(&[command])
        .unwrap()
        .1
        .single(0)
        .expect("request admitted")
}
fn wait_cast(c: &mut Case, operation: OperationId) -> (EntityId, engine_sim::CastId) {
    for _ in 0..12 {
        if let Some(cast) = c
            .sim
            .observe_production_operation(HouseId(0), operation)
            .and_then(|view| view.cast)
        {
            return cast;
        }
        c.sim.step(&[]).unwrap();
    }
    panic!("queued operation did not enter targeting");
}
fn choose(caster: EntityId, cast: engine_sim::CastId) -> Command {
    Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    }
}
fn cancel(operation: OperationId) -> Command {
    Command::CancelOperation {
        house: HouseId(0),
        operation,
    }
}

#[test]
fn transformed_factory_new_lane_survives_old_generation_receipt() {
    let ini = "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Spawned]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:OldFactory]\nAbilities=Morph\n\
[Entity:NewFactory]\nAbilities=Train\nEvents=AutoQueue\n\
[Entity:Soldier]\n\
[QueueManager:Queue]\nScope=Entity\nCapacity=4\nExitOffsets=Offset(1,0)\n\
[Ability:Morph]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\nEffects=Eff_TransformEntity(Self,NewFactory)\n\
[Ability:Train]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=2\nProduceEntity=Soldier\nCostMode=Prepay\nCost=Money(30)\n\
[Event:AutoQueue]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Train),Eff_AddCounter(OwnerHouse,Spawned,1)\n";
    let compiled = compile_ini("transform-queued-lane.ini", ini).unwrap();
    let old_type = compiled.symbols.template("OldFactory").unwrap();
    let new_type = compiled.symbols.template("NewFactory").unwrap();
    let soldier = compiled.symbols.template("Soldier").unwrap();
    let morph = compiled.symbols.ability("Morph").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let spawned = compiled.symbols.counter("Spawned").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: old_type,
        house: HouseId(0),
        position: position(0, 0),
    }])
    .unwrap();
    let old = sim.entities().next().unwrap();
    let operation = sim
        .step_with_ability_receipts(&[request(old, morph)])
        .unwrap()
        .1
        .single(0);
    let operation = operation.expect("morph request admitted");
    for _ in 0..8 {
        if !sim.is_alive(old) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(old));
    let new = sim
        .entities()
        .find(|&id| sim.template(id) == Some(new_type))
        .unwrap();
    assert_ne!(new, old);
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), spawned),
        Some(1)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    assert_eq!(
        sim.production_queue(new).len(),
        1,
        "OnSpawn enqueues on the replacement lane"
    );
    assert!(
        sim.observe_production_operation(HouseId(0), operation)
            .is_none()
    );
    assert!(!sim.entities().any(|id| sim.template(id) == Some(soldier)));

    sim.step(&[cancel(operation)]).unwrap();
    assert_eq!(
        sim.production_queue(new).len(),
        1,
        "old generation cannot cancel the new order"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    for _ in 0..8 {
        if sim.entities().any(|id| sim.template(id) == Some(soldier)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(soldier))
            .count(),
        1
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    assert!(sim.production_queue(new).is_empty());
}

#[test]
fn queued_targeting_preserves_public_projection_and_paid_order() {
    for scope in ["Entity", "House"] {
        let mut c = case(scope, "Prepay", 100, 30);
        let command = request(c.entities[0], c.queued);
        let operation = submit(&mut c, command);
        let (caster, cast) = wait_cast(&mut c, operation);
        assert_eq!(balance(&c), 70, "{scope}: prepaid once");

        let key = if scope == "Entity" {
            UiQueueRef::Entity {
                entity: caster,
                manager: c.manager,
            }
        } else {
            UiQueueRef::House { manager: c.manager }
        };
        let queue = c.sim.observe_production(HouseId(0), key).unwrap();
        let [order] = queue.orders.as_slice() else {
            panic!("{scope}: expected one live order");
        };
        let order_id = match operation {
            OperationId::EntityProduction { order, .. }
            | OperationId::HouseProduction { order, .. } => order,
            _ => panic!("expected production operation"),
        };
        assert_eq!((order.id, order.ability), (order_id, c.queued));
        assert_eq!(order.phase, UiProductionPhase::Ready);
        let progress = order.progress.expect("completed order clock");
        assert_eq!(
            (progress.whole, progress.fraction_q32, progress.total),
            (4, 0, 4)
        );

        let snapshot = c.sim.cast_sessions(caster).into_iter().next().unwrap();
        assert_eq!(
            (snapshot.id, snapshot.ability, snapshot.phase),
            (cast, c.queued, CastPhase::WaitingForTarget)
        );
        assert_eq!(
            (
                snapshot.charged_frames,
                snapshot.charge_frames,
                snapshot.paid
            ),
            (4, 4, 30)
        );
        let ability = c.sim.observe_ability(HouseId(0), caster, c.queued).unwrap();
        assert_eq!(
            (ability.cast, ability.phase),
            (Some(cast), UiAbilityPhase::WaitingTarget)
        );
        let progress = ability.progress.expect("queued cast projection");
        assert_eq!(
            (progress.whole, progress.fraction_q32, progress.total),
            (4, 0, 4)
        );
    }

    let mut direct = case("Entity", "Prepay", 100, 30);
    let command = request(direct.entities[0], direct.direct);
    submit(&mut direct, command);
    let snapshot = direct
        .sim
        .cast_sessions(direct.entities[0])
        .into_iter()
        .next()
        .unwrap();
    let ability = direct
        .sim
        .observe_ability(HouseId(0), direct.entities[0], direct.direct)
        .unwrap();
    assert_eq!(balance(&direct), 70);
    assert_eq!((snapshot.paid, snapshot.charge_frames), (30, 100));
    let progress = ability.progress.expect("direct cast clock");
    assert_eq!(progress.total, 100);
    assert_eq!(progress.whole, snapshot.charged_frames);
}

#[test]
fn cast_alias_and_queue_identity_cancel_only_once_across_cost_modes() {
    for scope in ["Entity", "House"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mut c = case(scope, mode, 100, 30);
            let command = request(c.entities[0], c.queued);
            let operation = submit(&mut c, command);
            let (caster, cast) = wait_cast(&mut c, operation);
            let cast_alias = OperationId::Cast {
                caster: caster.into(),
                cast,
            };
            assert_eq!(
                balance(&c),
                if mode == "PayOnCast" { 100 } else { 70 },
                "{scope} {mode}"
            );
            c.sim
                .step(&[cancel(cast_alias), cancel(operation), cancel(cast_alias)])
                .unwrap();
            assert_eq!(balance(&c), 100, "{scope} {mode}");
            assert!(
                c.sim
                    .observe_production_operation(HouseId(0), operation)
                    .is_none()
            );
            assert!(c.sim.cast_sessions(caster).into_iter().next().is_none());
            c.sim.step(&[]).unwrap();
            assert_eq!(balance(&c), 100);
        }
    }
}

#[test]
fn same_frame_requests_compete_for_shared_funds_in_command_order() {
    for scope in ["Entity", "House"] {
        for direct_first in [true, false] {
            let mut c = case(scope, "Prepay", 100, 70);
            let direct = request(c.entities[0], c.direct);
            let queued = request(c.entities[1], c.queued);
            let commands = if direct_first {
                [direct, queued]
            } else {
                [queued, direct]
            };
            let receipt = c
                .sim
                .step_with_ability_receipts(&commands)
                .unwrap()
                .1
                .single(0);
            assert_eq!(balance(&c), 30);
            let admitted = receipt.expect("first request admitted");
            assert_eq!(matches!(admitted, OperationId::Cast { .. }), direct_first);
            assert_eq!(
                c.sim
                    .cast_sessions(c.entities[0])
                    .into_iter()
                    .next()
                    .is_some(),
                direct_first
            );
            let queued_len = if scope == "House" {
                c.sim.house_production_queue(HouseId(0), c.manager).len()
            } else {
                c.sim.production_queue(c.entities[1]).len()
            };
            assert_eq!(queued_len, usize::from(!direct_first));
            c.sim.step(&[cancel(admitted)]).unwrap();
            assert_eq!(balance(&c), 100);
        }
    }
}

#[test]
fn pay_on_cast_keeps_order_and_selection_until_other_operation_refunds() {
    for scope in ["Entity", "House"] {
        let mut c = case(scope, "PayOnCast", 60, 60);
        let command = request(c.entities[0], c.direct);
        let direct = submit(&mut c, command);
        assert_eq!(balance(&c), 0);
        let command = request(c.entities[1], c.queued);
        let queued = submit(&mut c, command);
        let (caster, cast) = wait_cast(&mut c, queued);
        c.sim.step(&[choose(caster, cast)]).unwrap();
        assert_eq!(balance(&c), 0);
        assert!(
            c.sim
                .observe_production_operation(HouseId(0), queued)
                .is_some()
        );
        assert_eq!(
            c.sim.counter(ScopeTarget::House(HouseId(0)), c.result),
            Some(0)
        );
        c.sim.step(&[cancel(direct)]).unwrap();
        for _ in 0..6 {
            if c.sim
                .observe_production_operation(HouseId(0), queued)
                .is_none()
            {
                break;
            }
            c.sim.step(&[]).unwrap();
        }
        assert!(
            c.sim
                .observe_production_operation(HouseId(0), queued)
                .is_none()
        );
        assert_eq!(balance(&c), 0, "refunded funds pay exactly once");
        assert_eq!(
            c.sim.counter(ScopeTarget::House(HouseId(0)), c.result),
            Some(1)
        );
        c.sim.step(&[cancel(queued)]).unwrap();
        assert_eq!(balance(&c), 0, "completed order cannot refund");
    }
}

#[test]
fn house_reassignment_keeps_order_and_old_cast_cannot_cancel_replacement() {
    let mut c = case("House", "Prepay", 100, 30);
    let first_factory = c.entities[0];
    let second_factory = c.entities[1];
    let command = request(first_factory, c.queued);
    let operation = submit(&mut c, command);
    c.sim
        .step(&[Command::Despawn {
            entity: first_factory,
        }])
        .unwrap();
    assert!(
        c.sim
            .observe_production_operation(HouseId(0), operation)
            .is_some()
    );
    assert!(
        c.sim
            .observe_production_operation(HouseId(1), operation)
            .is_none()
    );
    let (caster, cast) = wait_cast(&mut c, operation);
    assert_eq!(caster, second_factory);
    c.sim.step(&[cancel(operation)]).unwrap();
    assert_eq!(balance(&c), 100);
    c.sim
        .step(&[Command::Spawn {
            template: c.factory,
            house: HouseId(0),
            position: position(0, 0),
        }])
        .unwrap();
    let replacement = c
        .sim
        .entities()
        .find(|&id| c.sim.position(id) == Some(position(0, 0)))
        .unwrap();
    assert_ne!(first_factory, replacement);
    let command = request(replacement, c.queued);
    let next = submit(&mut c, command);
    let (new_caster, new_cast) = wait_cast(&mut c, next);
    assert_ne!(cast, new_cast);
    c.sim
        .step(&[cancel(OperationId::Cast {
            caster: caster.into(),
            cast,
        })])
        .unwrap();
    assert_eq!(
        c.sim
            .observe_production_operation(HouseId(0), next)
            .unwrap()
            .cast,
        Some((new_caster, new_cast))
    );
    c.sim.step(&[choose(new_caster, new_cast)]).unwrap();
    assert_eq!(
        c.sim.counter(ScopeTarget::House(HouseId(0)), c.result),
        Some(1)
    );
    assert_eq!(balance(&c), 70);
}
