// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{CounterId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim};
use std::sync::Arc;

const OWNER: HouseId = HouseId(0);
struct Batch {
    sim: Sim,
    factory: EntityId,
    money: CounterId,
    hits: CounterId,
    ability: engine_schema::AbilityId,
}

impl Batch {
    fn start(scope: &str, product: bool, mode: &str, time: u32, extra: &str, cash: i64) -> Self {
        let commit = if product {
            "ProduceEntity=Child"
        } else {
            "Effects=Eff_AddCounter(OwnerHouse,Hits,1)"
        };
        let ini = format!(
            "[Counter:Money]
Scope=House
Min=0
Max=100
Initial={cash}
[Counter:Hits]
Scope=House
Min=0
Max=100
Initial=0
[Entity:Factory]
Abilities=Build
[Entity:Child]
Events=Born
[Event:Born]
Event=OnProducedFromFactory
Effect=Eff_AddCounter(OwnerHouse,Hits,1)
[QueueManager:Q]
Scope={scope}
Concurrency=2
Capacity=2
ExitOffsets=Offset(1,0),Offset(2,0),Offset(3,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeModifier=BuildSpeed
{commit}
Burst=3
BurstDelay=2
ChargeTime={time}
CostMode={mode}
Cost=Money(10)
{extra}
"
        );
        let c = compile_ini("batch.ini", &ini).unwrap();
        let map = StaticMap::from_cells(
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
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            house: OWNER,
            template: c.symbols.template("Factory").unwrap(),
            position: Position {
                x: engine_math::SimFixed::from_bits(1 << 31),
                y: engine_math::SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let factory = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: OWNER,
            caster: factory.into(),
            ability: c.symbols.ability("Build").unwrap(),
        }])
        .unwrap();
        Self {
            sim,
            factory,
            ability: c.symbols.ability("Build").unwrap(),
            money: c.symbols.counter("Money").unwrap(),
            hits: c.symbols.counter("Hits").unwrap(),
        }
    }
    fn value(&self, id: CounterId) -> i64 {
        self.sim.counter(ScopeTarget::House(OWNER), id).unwrap()
    }
    fn until(&mut self, frame: u64) {
        while self.sim.frame() < frame {
            self.sim.step(&[]).unwrap();
        }
    }
    fn command(&mut self, c: Command) {
        self.sim.step(&[c]).unwrap();
    }
    fn order(&self) -> OperationId {
        OperationId::EntityProduction {
            entity: self.factory,
            order: self.sim.production_queue(self.factory)[0].id,
        }
    }
}

#[test]
fn queue_commit_is_orthogonal_to_product_payment_and_optional_cooldown() {
    for scope in ["Entity", "House"] {
        for product in [true, false] {
            for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
                for time in [0, 2] {
                    for cooldown in ["", "Cooldown=0", "Cooldown=1"] {
                        let mut b = Batch::start(scope, product, mode, time, cooldown, 100);
                        let mut hits = vec![];
                        let mut produced = 0;
                        for frame in 2..=24 {
                            b.until(frame);
                            produced += b.sim.production_work().produced;
                            if b.value(b.hits) > hits.len() as i64 {
                                hits.push(frame);
                            }
                        }
                        let interval = u64::from(time) + 2;
                        assert_eq!(
                            hits,
                            [interval, 2 * interval, 3 * interval],
                            "{scope} {product} {mode} {time} {cooldown}"
                        );
                        assert_eq!(b.sim.entities().count(), if product { 4 } else { 1 });
                        assert_eq!(produced, if product { 3 } else { 0 });
                        assert_eq!(
                            b.value(b.money),
                            70,
                            "{scope} {product} {mode} {time} {cooldown}"
                        );
                        assert_eq!(b.sim.production_work().pending_orders, 0);
                    }
                }
            }
        }
    }
}
#[test]
fn queued_followup_waits_for_credit_and_honors_hold_and_cancellation() {
    for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
        let mut b = Batch::start("Entity", false, mode, 2, "", 10);
        b.until(14);
        assert_eq!((b.value(b.hits), b.value(b.money)), (1, 0));
        let operation = b.order();
        b.command(Command::SetOperationHold {
            house: OWNER,
            operation,
            held: true,
        });
        b.command(Command::AddCounter {
            target: ScopeTarget::House(OWNER),
            counter: b.money,
            delta: 20,
        });
        b.until(20);
        assert_eq!((b.value(b.hits), b.value(b.money)), (1, 20));
        b.command(Command::SetOperationHold {
            house: OWNER,
            operation,
            held: false,
        });
        b.until(32);
        assert_eq!((b.value(b.hits), b.value(b.money)), (3, 0));
        let mut b = Batch::start("Entity", true, mode, 4, "Cooldown=0", 100);
        b.until(10);
        assert_eq!(b.value(b.hits), 1);
        b.command(Command::CancelOperation {
            house: OWNER,
            operation: b.order(),
        });
        b.until(32);
        assert_eq!((b.value(b.hits), b.value(b.money)), (1, 90));
        assert!(b.sim.production_queue_is_empty(b.factory));
    }
}

#[test]
fn concurrent_workstations_share_one_executor_and_settle_each_shot_once() {
    for scope in ["Entity", "House"] {
        let mut b = Batch::start(scope, false, "DuringCharge", 2, "", 100);
        b.until(4);
        assert_eq!(b.value(b.hits), 1);
        // The same factory has two independent workstations in one lane.
        let ability = b.ability;
        b.command(Command::RequestAbility {
            house: OWNER,
            caster: b.factory.into(),
            ability,
        });
        b.until(7);
        assert_eq!(b.value(b.hits), 2, "{scope}");
        b.until(15);
        assert_eq!((b.value(b.hits), b.value(b.money)), (6, 40));
        assert_eq!(b.sim.production_work().pending_orders, 0);
    }
}

#[test]
fn pay_on_cast_does_not_charge_for_saturated_counter_or_start_cooldown() {
    for scope in ["Entity", "House"] {
        let mut b = Batch::start(scope, false, "PayOnCast", 2, "Cooldown=8", 100);
        b.command(Command::AddCounter {
            target: ScopeTarget::House(OWNER),
            counter: b.hits,
            delta: 100,
        });
        b.until(5);
        assert_eq!((b.value(b.money), b.value(b.hits)), (100, 100));
        assert_eq!(b.sim.ability_cooldown_until(b.factory, b.ability), None);
        assert_eq!(b.sim.production_work().pending_orders, 0);
    }
}

#[test]
fn product_and_effects_share_one_debit_and_followup_build_clock() {
    let extra = "Effects=Eff_AddCounter(OwnerHouse,Hits,1),Eff_SetModifier(Self,Self,BuildSpeed,0.5),Eff_SetModifier(Self,Self,RechargeSpeed,2)";
    for scope in ["Entity", "House"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mut b = Batch::start(scope, true, mode, 2, extra, 100);
            // One product event and one effect per shot. After the initial charge
            // each shot needs a delay of two frames and four frames of work.
            for frame in 2..=20 {
                b.until(frame);
                let shots = [4, 10, 16].into_iter().filter(|&f| f <= frame).count();
                assert_eq!(
                    b.sim.entities().count(),
                    1 + shots,
                    "{scope} {mode} {frame}"
                );
                assert_eq!(b.value(b.hits), 2 * shots as i64, "{scope} {mode} {frame}");
            }
            assert_eq!(b.value(b.money), 70);
            assert_eq!(b.sim.production_work().pending_orders, 0);
        }
    }
}
