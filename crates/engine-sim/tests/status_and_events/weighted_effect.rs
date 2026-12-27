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

fn draw_score(draws: &str) -> (i64, Vec<engine_sim::DiagnosticKind>) {
    let ini = RULES
        .replace("19,Choice(0,Lose),Choice(5,Win)", draws)
        .replace("Set=Reward,Consume", "Op=Reward")
        .replace("Max=100", "Max=100000");
    let c = compile_ini("draws.ini", &ini).unwrap();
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
    (
        sim.counter(ScopeTarget::Global, c.symbols.counter("Score").unwrap())
            .unwrap(),
        sim.diagnostics().iter().map(|d| d.kind).collect(),
    )
}

#[test]
fn multiple_draws_are_distinct_replayable_and_share_the_budget() {
    let choice = "19,Draws(16,16),Choice(1,Lose),Choice(1,Win)";
    let (score, diagnostics) = draw_score(choice);
    assert!(diagnostics.is_empty());
    assert!((1..16).contains(&(score / 50)) && score / 50 + score % 50 == 16);
    assert_eq!(draw_score(choice).0, score);
    let outcomes: Vec<_> = (0..32)
        .map(|seed| draw_score(&format!("{seed},Draws(0,1),Choice(1,Win)")).0)
        .collect();
    assert!(outcomes.contains(&0) && outcomes.contains(&1));
    let (score, diagnostics) = draw_score(
        "19,Draws(256,256),Choice(1,Inner))\n[Effect:Inner]\nOp=Eff_ChooseWeighted(7,Draws(256,256),Choice(1,Win)",
    );
    assert_eq!(score, 0);
    assert_eq!(diagnostics, [engine_sim::DiagnosticKind::EffectWorkLimit]);
}
