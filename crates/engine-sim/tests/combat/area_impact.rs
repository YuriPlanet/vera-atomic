// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support::{setup, spawn};
use engine_map::CellCoord;
use engine_sim::{AbilityTarget, Command, HouseId, ScopeTarget};

#[test]
fn empty_cell_area_binds_tagged_non_vitality_targets_and_distance() {
    let ini = "\
[Tag:Candidate]\n[Tag:Marked]\n\
[Counter:DistanceSeen]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Entity:Caster]\nAbilities=Pulse\n\
[Entity:Victim]\nCounters=DistanceSeen\nTags=Candidate\n\
[SearchArea:PulseArea]\nRadius=2\nIndexTag=Candidate\nMaxTargets=8\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(TargetCell,PulseArea,Leaves)\n\
[Effect:Leaves]\nSet=Mark,Measure\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n\
[Effect:Measure]\nOp=Eff_AddCounter(Target,DistanceSeen,Distance(AreaCenter,Target))\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Caster").unwrap(), 0, 0, 0),
        spawn(symbols.template("Victim").unwrap(), 0, 4, 1),
        spawn(symbols.template("Victim").unwrap(), 0, 6, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: symbols.ability("Pulse").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 1 }),
    }])
    .unwrap();
    let marked = symbols.tag("Marked").unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(ids[1]), marked));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[2]), marked));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(ids[1]),
            symbols.counter("DistanceSeen").unwrap()
        ),
        Some(1)
    );
}

#[test]
fn empty_cell_damage_uses_area_distance_falloff() {
    let ini = "\
[Entity:Caster]\nAbilities=Pulse\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Warhead:Blast]\n\
[SearchArea:PulseArea]\nRadius=2\nMaxTargets=8\n\
[ValueExpr:Falloff]\nExpr=Mul(40,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n\
[Effect:Damage]\nOp=Eff_DealDamage(Target,Falloff,Warhead=Blast)\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(TargetCell,PulseArea,Damage)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Caster").unwrap(), 0, 0, 0),
        spawn(symbols.template("Victim").unwrap(), 0, 4, 1),
        spawn(symbols.template("Victim").unwrap(), 0, 5, 1),
        spawn(symbols.template("Victim").unwrap(), 0, 6, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: symbols.ability("Pulse").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 1 }),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((70, 100)));
    assert_eq!(sim.health(ids[2]), Some((80, 100)));
    assert_eq!(sim.health(ids[3]), Some((100, 100)));
}

#[test]
fn area_uses_nearest_occupied_footprint_cell_for_distance() {
    let ini = "\
[Entity:Caster]\nAbilities=Pulse\n\
[Entity:Building]\nVitality.MaxHP=200\nFootprint=Rect(2,2)\n\
[SearchArea:PulseArea]\nRadius=2\nLayer=Ground\nSurfaceId=0\nMaxTargets=8\nSampleFootprints=yes\n\
[ValueExpr:Falloff]\nExpr=Mul(100,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n\
[Effect:Damage]\nOp=Eff_DealDamage(Target,Falloff)\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(TargetCell,PulseArea,Damage)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Caster").unwrap(), 0, 0, 0),
        spawn(symbols.template("Building").unwrap(), 0, 4, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: symbols.ability("Pulse").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 7, y: 2 }),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((150, 200)));
}

#[test]
fn nested_target_cell_keeps_the_selected_cell_when_target_is_bound() {
    let ini = "\
[Tag:Anchor]\n[Tag:Candidate]\n[Tag:Marked]\n\
[Entity:Caster]\nAbilities=Pulse\n\
[Entity:Marker]\nTags=Anchor\n\
[Entity:Victim]\nTags=Candidate\n\
[SearchArea:FindAnchor]\nRadius=2\nIndexTag=Anchor\nMaxTargets=1\n\
[SearchArea:FindVictim]\nRadius=1\nIndexTag=Candidate\nMaxTargets=1\n\
[Effect:Inner]\nOp=Eff_SearchArea(TargetCell,FindVictim,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(Self,FindAnchor,Inner)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(symbols.template("Caster").unwrap(), 0, 0, 0),
        spawn(symbols.template("Marker").unwrap(), 0, 1, 0),
        spawn(symbols.template("Victim").unwrap(), 0, 6, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability: symbols.ability("Pulse").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0])[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 6, y: 1 }),
    }])
    .unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(ids[2]), symbols.tag("Marked").unwrap()));
}

#[test]
fn non_weapon_empty_or_zero_area_does_not_charge_direct_or_sequence() {
    for sequence in [false, true] {
        for victim in [false, true] {
            let effect = if sequence { "Sequence" } else { "Query" };
            let ini = format!(
                "\
[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=50\n\
[Entity:Caster]\nAbilities=Pulse\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:PulseArea]\nRadius=1\nMaxTargets=8\n\
[Effect:Zero]\nOp=Eff_DealDamage(Target,0)\n\
[Effect:Query]\nOp=Eff_SearchArea(TargetCell,PulseArea,Zero)\n\
[Effect:Sequence]\nSequence=Query\n\
[Ability:Pulse]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Money(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects={effect}\n"
            );
            let (mut sim, symbols) = setup(&ini);
            let mut spawns = vec![spawn(symbols.template("Caster").unwrap(), 0, 0, 0)];
            if victim {
                spawns.push(spawn(symbols.template("Victim").unwrap(), 0, 4, 1));
            }
            sim.step(&spawns).unwrap();
            let caster = sim.entities().next().unwrap();
            sim.step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: caster.into(),
                ability: symbols.ability("Pulse").unwrap(),
            }])
            .unwrap();
            let cast = sim.cast_sessions(caster)[0].id;
            sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: engine_sim::AbilityCaster::Entity(caster),
                cast,
                target: AbilityTarget::Cell(CellCoord { x: 3, y: 1 }),
            }])
            .unwrap();
            assert_eq!(
                sim.counter(
                    ScopeTarget::House(HouseId(0)),
                    symbols.counter("Money").unwrap()
                ),
                Some(50),
                "sequence={sequence}, victim={victim}"
            );
        }
    }
}
