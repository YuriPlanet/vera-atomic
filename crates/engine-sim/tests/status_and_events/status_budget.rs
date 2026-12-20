// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{ModifierKind, compile_ini};
use engine_sim::{Command, HouseId, MAX_FRAME_STATUS_WORK, Position, ScopeTarget, Sim};

#[test]
fn deferred_validations_keep_due_order_and_replay() {
    let ini = "[Counter:Off]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Shield]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n\
[Entity:Unit]\nStatuses=One,Two\n\
[Entity:Receiver]\nVitality.MaxHP=100\nEvents=Apply\n\
[Status:One]\nModifiers=MoveSpeed(0.5)\nDisableValidator=Yes\n\
[Status:Two]\nModifiers=MoveSpeed(0.5)\nDisableValidator=Yes\n\
[Status:Guard]\nDamageResponse=Response\n\
[Condition:Yes]\nOp=Cond_ValueLT(Counter(Self,Off),1)\n\
[Event:Apply]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Guard),Eff_DealDamage(Self,10)\n\
[Event:Response]\nEvent=OnPreTakeDamage\nOrder=0\nEffect=Eff_SetDamage(Sub(DamageContext.Final,Min(DamageContext.Final,Counter(Self,Shield)))),Eff_AddCounter(Self,Shield,Sub(0,Min(DamageContext.Final,Counter(Self,Shield))))\n";
    let compiled = compile_ini("status-budget.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let receiver_template = compiled.symbols.template("Receiver").unwrap();
    let off = compiled.symbols.counter("Off").unwrap();
    let mut first = Sim::new(compiled.rules.clone(), 1);
    let mut replay = Sim::new(compiled.rules, 1);
    let mut commands: Vec<_> = (0..11_000)
        .map(|_| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(0),
                y: SimFixed::from_bits(0),
            },
        })
        .collect();
    commands.push(Command::Spawn {
        template: receiver_template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    });
    first.step(&commands).unwrap();
    replay.step(&commands).unwrap();
    assert_eq!(first.status_validation_work(), MAX_FRAME_STATUS_WORK);
    assert!(first.status_validation_diagnostic());
    assert!(first.status_validation_pending() > 0);
    assert_eq!(first.state_hash(), replay.state_hash());
    let last = first.entities().nth(10_999).unwrap();
    let receiver = first.entities().last().unwrap();
    // The OnSpawn bucket runs after the frame validation budget is exhausted.
    // Its no-validator status must protect the receiver from that bucket's hit.
    assert_eq!(first.health(receiver), Some((100, 100)));
    assert_eq!(
        first.modifier_factor(last, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
    let previously_active = first.entities().nth(10_900).unwrap();
    let replay_active = replay.entities().nth(10_900).unwrap();
    assert_eq!(
        first.modifier_factor(previously_active, ModifierKind::MoveSpeed),
        Some(1_i64 << 30)
    );
    let disable = |entity| Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: off,
        delta: 1,
    };
    first.step(&[disable(previously_active)]).unwrap();
    replay.step(&[disable(replay_active)]).unwrap();
    assert_eq!(
        first.modifier_factor(last, ModifierKind::MoveSpeed),
        Some(1_i64 << 30)
    );
    assert_eq!(first.state_hash(), replay.state_hash());
    assert!(first.status_validation_work() <= MAX_FRAME_STATUS_WORK);
    assert!(first.status_validation_diagnostic());
    // Older overdue records have priority, so this already active status has
    // not yet re-evaluated the changed counter and retains its last result.
    assert_eq!(
        first.modifier_factor(previously_active, ModifierKind::MoveSpeed),
        Some(1_i64 << 30)
    );
    first.step(&[]).unwrap();
    replay.step(&[]).unwrap();
    assert_eq!(
        first.modifier_factor(previously_active, ModifierKind::MoveSpeed),
        Some(1_i64 << 32)
    );
    assert_eq!(first.state_hash(), replay.state_hash());
}

#[test]
fn newly_applied_response_is_active_for_following_hit() {
    let ini = "[Counter:Shield]\nScope=Entity\nMin=0\nMax=10\nInitial=10\n\
[Entity:Unit]\nVitality.MaxHP=100\nEvents=Apply\n\
[Status:Guard]\nDamageResponse=Response\n\
[Event:Apply]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Guard),Eff_DealDamage(Self,10)\n\
[Event:Response]\nEvent=OnPreTakeDamage\nOrder=0\nEffect=Eff_SetDamage(Sub(DamageContext.Final,Min(DamageContext.Final,Counter(Self,Shield)))),Eff_AddCounter(Self,Shield,Sub(0,Min(DamageContext.Final,Counter(Self,Shield))))\n";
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
