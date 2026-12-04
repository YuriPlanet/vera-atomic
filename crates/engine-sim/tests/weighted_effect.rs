// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, Position, ScopeTarget, Sim};

const RULES: &str = r"
[Counter:Score]
Scope=Global
Min=0
Max=100
Initial=0
[Entity:Actor]
Events=Choose
[Event:Choose]
Event=OnSpawn
Effect=Eff_ChooseWeighted(19,Choice(0,Lose),Choice(5,Win))
[Effect:Lose]
Op=Eff_AddCounter(Global,Score,50)
[Effect:Win]
Set=Reward,Consume
[Effect:Reward]
Op=Eff_AddCounter(Global,Score,1)
[Effect:Consume]
Op=Eff_DestroyEntity(Self)
";

#[test]
fn zero_weight_is_skipped_and_selected_set_is_one_bucket() {
    let c = compile_ini("weighted.ini", RULES).unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    sim.step(&[Command::Spawn {
        template: c.symbols.template("Actor").unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    }])
    .unwrap();
    assert_eq!(sim.entities().count(), 0);
    assert_eq!(
        sim.counter(ScopeTarget::Global, c.symbols.counter("Score").unwrap()),
        Some(1)
    );
}

#[test]
fn a_staged_sequence_inside_an_atomic_choice_is_rejected_at_initialization() {
    let ini = RULES.replace("Set=Reward,Consume", "Sequence=Reward,Consume");
    let c = compile_ini("weighted-sequence.ini", &ini).unwrap();
    assert!(Sim::try_new(c.rules, 1).is_err());
}
