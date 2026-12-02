// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{ModifierKind, compile_ini};
use engine_sim::{Command, HouseId, MAX_FRAME_STATUS_WORK, Position, Sim};

#[test]
fn deferred_validations_keep_due_order_and_replay() {
    let ini = "[Entity:Unit]\nStatuses=One,Two\n\
[Status:One]\nModifiers=MoveSpeed(0.5)\nDisableValidator=Yes\n\
[Status:Two]\nModifiers=MoveSpeed(0.5)\nDisableValidator=Yes\n\
[Condition:Yes]\nOp=Cond_Always\n";
    let compiled = compile_ini("status-budget.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let mut first = Sim::new(compiled.rules.clone(), 1);
    let mut replay = Sim::new(compiled.rules, 1);
    let commands: Vec<_> = (0..11_000)
        .map(|_| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(0),
                y: SimFixed::from_bits(0),
            },
        })
        .collect();
    first.step(&commands).unwrap();
    replay.step(&commands).unwrap();
    assert_eq!(first.status_validation_work(), MAX_FRAME_STATUS_WORK);
    assert!(first.status_validation_diagnostic());
    assert!(first.status_validation_pending() > 0);
    assert_eq!(first.state_hash(), replay.state_hash());
    let last = first.entities().last().unwrap();
    assert_eq!(
        first.modifier_factor(last, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
    first.step(&[]).unwrap();
    replay.step(&[]).unwrap();
    assert_eq!(
        first.modifier_factor(last, ModifierKind::MoveSpeed),
        Some(1_i64 << 30)
    );
    assert_eq!(first.state_hash(), replay.state_hash());
    assert!(first.status_validation_work() <= MAX_FRAME_STATUS_WORK);
}

#[test]
fn newly_applied_response_is_active_for_following_hit() {
    let ini = "[Counter:Shield]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Apply\n\
[Status:Guard]\nDamageResponse=Response\n\
[Event:Apply]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Guard),Eff_DealDamage(Self,10)\n\
[Event:Response]\nEvent=OnPreTakeDamage\nEffect=Eff_InterceptDamageToCounter(Self,Shield)\n";
    let compiled = compile_ini("status-commit.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    assert_eq!(sim.health(entity), Some((100, 100)));
}
