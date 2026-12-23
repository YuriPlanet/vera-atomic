// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const BASE: &str = "\
[Tag:VictimTag]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
[Counter:Score]
Scope=Entity
Min=0
Max=100
Initial=0
[Counter:Hits]
Scope=Entity
Min=0
Max=100
Initial=0
[Entity:Caster]
Abilities=Cast
[Entity:Victim]
Tags=VictimTag
Vitality.MaxHP=100
Events=Report
[Event:Report]
Event=OnPostDealDamage
Effect=Eff_AddCounter(Self,Hits,1)
[Status:Slow]
Modifiers=MoveSpeed(0.5)
[SearchArea:Group]
Radius=1
MaxTargets=16
IndexTag=VictimTag
";

fn setup(extra: &str) -> (Sim, EntityId, Vec<EntityId>, AbilityId) {
    let compiled = compile_ini("cast-group.ini", &format!("{BASE}{extra}")).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let ability = compiled.symbols.ability("Cast").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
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
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[
        spawn(caster_type, 0),
        spawn(victim_type, 2),
        spawn(victim_type, 3),
        spawn(victim_type, 6),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids[0], ids[1..].to_vec(), ability)
}

fn request(sim: &mut Sim, caster: EntityId, ability: AbilityId) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
}

fn select(sim: &mut Sim, caster: EntityId, x: i32) {
    let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
    let cast = pending.id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: pending.stage,
        attempt: pending.attempt,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x, y: 0 }),
    }])
    .unwrap();
}

#[test]
fn capture_stage_applies_status_and_later_stage_removes_it_and_damages_same_group() {
    let extra = "\
[Ability:Cast]
TriggerMode=Active
CastSteps=Capture,Finish
[CastStep:Capture]
Input=Cell
CaptureArea=Group
Effects=Eff_ApplyStatus(TargetGroup,Slow)
[CastStep:Finish]
Input=Cell
Effects=Eff_RemoveStatus(TargetGroup,Slow),Eff_DealDamage(TargetGroup,20)
";
    let (mut sim, caster, victims, ability) = setup(extra);
    request(&mut sim, caster, ability);
    select(&mut sim, caster, 2);
    assert_eq!(
        sim.cast_sessions(caster).into_iter().next().unwrap().stage,
        1
    );
    assert_eq!(sim.status_count(victims[0]), Some(1));
    assert_eq!(sim.status_count(victims[1]), Some(1));
    assert_eq!(sim.status_count(victims[2]), Some(0));
    select(&mut sim, caster, 6);
    assert!(sim.cast_sessions(caster).into_iter().next().is_none());
    for &victim in &victims[..2] {
        assert_eq!(sim.status_count(victim), Some(0));
        assert_eq!(sim.health(victim), Some((80, 100)));
    }
    assert_eq!(sim.health(victims[2]), Some((100, 100)));
}

#[test]
fn terminal_capture_can_destroy_its_members_without_touching_other_entities() {
    let extra = "\
[Ability:Cast]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Cell
CaptureArea=Group
Effects=Eff_DestroyEntity(TargetGroup)
";
    let (mut sim, caster, victims, ability) = setup(extra);
    request(&mut sim, caster, ability);
    select(&mut sim, caster, 2);
    assert!(sim.cast_sessions(caster).into_iter().next().is_none());
    assert!(
        !sim.entities()
            .any(|id| id == victims[0] || id == victims[1])
    );
    assert!(sim.entities().any(|id| id == victims[2]));
}

#[test]
fn failed_pay_on_cast_recapture_restores_prior_group_and_preserves_fee() {
    let extra = "\
[Ability:Cast]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(10)
CastSteps=Capture,Again
[CastStep:Capture]
Input=Cell
CaptureArea=Group
Effects=Eff_ApplyStatus(TargetGroup,Slow)
[CastStep:Again]
Input=Cell
CaptureArea=Group
Effects=Eff_Heal(TargetGroup,1)
";
    let (mut sim, caster, victims, ability) = setup(extra);
    request(&mut sim, caster, ability);
    let money = compile_ini("symbols.ini", &format!("{BASE}{extra}"))
        .unwrap()
        .symbols
        .counter("Money")
        .unwrap();
    let balance = |sim: &Sim| sim.counter(ScopeTarget::House(HouseId(0)), money);
    assert_eq!(balance(&sim), Some(100));
    select(&mut sim, caster, 2);
    assert_eq!(sim.status_count(victims[0]), Some(1));
    assert_eq!(balance(&sim), Some(90));
    let previous = sim
        .cast_sessions(caster)
        .into_iter()
        .next()
        .unwrap()
        .captured;
    select(&mut sim, caster, 6);
    let session = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!(session.stage, 1);
    assert_eq!(session.captured, previous);
    assert_eq!(sim.health(victims[2]), Some((100, 100)));
    assert_eq!(balance(&sim), Some(90));
    // Without a gameplay result on either step no payment may be locked.
    let (mut sim, caster, _, ability) =
        setup(&extra.replace("Effects=Eff_ApplyStatus(TargetGroup,Slow)", ""));
    request(&mut sim, caster, ability);
    select(&mut sim, caster, 2);
    select(&mut sim, caster, 6);
    assert_eq!(balance(&sim), Some(100));
}

#[test]
fn named_sets_and_sequences_expand_group_against_each_stage() {
    let extra = "\
[Ability:Cast]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Cell
CaptureArea=Group
Effects=Start,Later
[Effect:Start]
Set=Apply,Hit
[Effect:Apply]
Op=Eff_ApplyStatus(TargetGroup,Slow)
[Effect:Hit]
Op=Eff_DealDamage(TargetGroup,20)
[Effect:Later]
Sequence=Remove,Mark
[Effect:Remove]
Op=Eff_RemoveStatus(TargetGroup,Slow)
[Effect:Mark]
Op=Eff_SetTag(TargetGroup,Marked,true)
[Tag:Marked]
";
    let marked = compile_ini("symbols.ini", &format!("{BASE}{extra}"))
        .unwrap()
        .symbols
        .tag("Marked")
        .unwrap();
    let (mut sim, caster, victims, ability) = setup(extra);
    request(&mut sim, caster, ability);
    select(&mut sim, caster, 2);
    assert!(sim.cast_sessions(caster).into_iter().next().is_none());
    for &victim in &victims[..2] {
        assert_eq!(sim.status_count(victim), Some(0));
        assert_eq!(sim.health(victim), Some((80, 100)));
        assert!(sim.has_tag(ScopeTarget::Entity(victim), marked));
    }
    assert!(!sim.has_tag(ScopeTarget::Entity(victims[2]), marked));
}

#[test]
fn group_destination_does_not_replace_selected_target_in_values_or_damage_source() {
    let extra = "\
[Ability:Cast]
TriggerMode=Active
CastSteps=Capture,Finish
[CastStep:Capture]
Input=Cell
CaptureArea=Group
[CastStep:Finish]
Input=Entity
Effects=Eff_AddCounter(TargetGroup,Score,Counter(Target,Score)),Eff_DealDamage(TargetGroup,10,Source=Target)
";
    let sequenced = extra.replace(
        "Effects=Eff_AddCounter(TargetGroup,Score,Counter(Target,Score)),Eff_DealDamage(TargetGroup,10,Source=Target)",
        "Effects=Combo\n[Effect:Combo]\nSequence=CounterLeaf,DamageLeaf\n[Effect:CounterLeaf]\nOp=Eff_AddCounter(TargetGroup,Score,Counter(Target,Score))\n[Effect:DamageLeaf]\nOp=Eff_DealDamage(TargetGroup,10,Source=Target)",
    );
    for input in [extra, sequenced.as_str()] {
        let symbols = compile_ini("symbols.ini", &format!("{BASE}{input}"))
            .unwrap()
            .symbols;
        let score = symbols.counter("Score").unwrap();
        let hits = symbols.counter("Hits").unwrap();
        let (mut sim, caster, victims, ability) = setup(input);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(victims[2]),
            counter: score,
            delta: 7,
        }])
        .unwrap();
        request(&mut sim, caster, ability);
        select(&mut sim, caster, 2);
        let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
        let cast = pending.id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: pending.stage,
            attempt: pending.attempt,
            house: HouseId(0),
            caster: caster.into(),
            cast,
            target: AbilityTarget::Entity(victims[2]),
        }])
        .unwrap();
        assert!(sim.cast_sessions(caster).into_iter().next().is_none());
        for &victim in &victims[..2] {
            assert_eq!(sim.counter(ScopeTarget::Entity(victim), score), Some(7));
            assert_eq!(sim.counter(ScopeTarget::Entity(victim), hits), Some(0));
            assert_eq!(sim.health(victim), Some((90, 100)));
        }
        assert_eq!(sim.counter(ScopeTarget::Entity(victims[2]), hits), Some(2));
        assert_eq!(sim.health(victims[2]), Some((100, 100)));
    }
}
