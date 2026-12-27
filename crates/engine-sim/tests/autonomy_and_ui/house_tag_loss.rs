// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseOutcome, Position, ScopeTarget, Sim};

fn spawn(template: TemplateId, house: u32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits(0),
            y: SimFixed::from_bits(0),
        },
    }
}

#[test]
fn configurable_elimination_and_short_game_follow_final_house_tag_counts() {
    for (tag, short_game) in [("Base", true), ("Survival", false)] {
        let ini = format!(
            "\
[Tag:Base]\n[Tag:Survival]\n\
[Counter:Notices]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Building]\nTags=Base,Survival\n\
[Entity:Unit]\nTags=Survival\n\
[Event:Missing]\nGlobal=yes\nEvent=OnHouseTagChanged({tag},Lost)\nEffect=Eff_DefeatHouse(OwnerHouse)\n\
[Event:Defeated]\nGlobal=yes\nEvent=OnHouseDefeated\nEffect=Eff_AddCounter(OwnerHouse,Notices,1)\n"
        );
        let compiled = compile_ini("elimination.ini", &ini).unwrap();
        let building = compiled.symbols.template("Building").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let notices = compiled.symbols.counter("Notices").unwrap();
        let mut sim = Sim::new(compiled.rules, 2);
        sim.step(&[
            spawn(building, 0),
            spawn(unit, 0),
            spawn(building, 1),
            spawn(unit, 1),
        ])
        .unwrap();
        let select = |sim: &Sim, template, house| {
            sim.entities()
                .find(|&id| {
                    sim.template(id) == Some(template) && sim.owner(id) == Some(HouseId(house))
                })
                .unwrap()
        };
        let old_building = select(&sim, building, 0);
        sim.step(&[
            Command::Despawn {
                entity: old_building,
            },
            spawn(building, 0),
        ])
        .unwrap();
        assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Active));
        let replacement = select(&sim, building, 0);
        sim.step(&[Command::Despawn {
            entity: replacement,
        }])
        .unwrap();
        assert_eq!(
            sim.house_outcome(HouseId(0)),
            Some(if short_game {
                HouseOutcome::Defeated
            } else {
                HouseOutcome::Active
            })
        );
        assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Active));
        let survivor = select(&sim, unit, 0);
        sim.step(&[Command::Despawn { entity: survivor }]).unwrap();
        assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
        assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Active));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), notices),
            Some(1)
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(1)), notices),
            Some(0)
        );
    }
}

#[test]
fn lost_notification_runs_post_defeat_effects_in_the_same_frame() {
    let ini = "\
[Tag:Base]\n[Entity:Building]\nTags=Base\n\
[Event:Missing]\nGlobal=yes\nEvent=OnHouseTagChanged(Base,Lost)\nEffect=Eff_DefeatHouse(OwnerHouse)\n\
[Event:Defeated]\nGlobal=yes\nEvent=OnHouseDefeated\nEffect=Eff_AddCounter(OwnerHouse,Notice,1)\n\
[Counter:Notice]\nScope=House\nMin=0\nMax=10\nInitial=0\n";
    let compiled = compile_ini("loss-effects.ini", ini).unwrap();
    let building = compiled.symbols.template("Building").unwrap();
    let notice = compiled.symbols.counter("Notice").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    sim.step(&[spawn(building, 0)]).unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: id }]).unwrap();
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), notice), Some(1));
}

#[test]
fn owner_transfer_emits_only_for_the_house_losing_its_last_tag() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_sim::{AbilityTarget, HouseSetup};
    use std::sync::Arc;

    let ini = "\
[Tag:Anchor]\n[Counter:Lost]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Base]\nTags=Anchor\n[Entity:Captor]\nAbilities=Capture\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n\
[Event:Missing]\nGlobal=yes\nEvent=OnHouseTagChanged(Anchor,Lost)\nEffect=Eff_AddCounter(OwnerHouse,Lost,1)\n";
    let compiled = compile_ini("transfer-loss.ini", ini).unwrap();
    let base = compiled.symbols.template("Base").unwrap();
    let captor = compiled.symbols.template("Captor").unwrap();
    let ability = compiled.symbols.ability("Capture").unwrap();
    let lost = compiled.symbols.counter("Lost").unwrap();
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
        map,
    )
    .unwrap();
    let at = |x| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: base,
            house: HouseId(0),
            position: at(0),
        },
        Command::Spawn {
            template: captor,
            house: HouseId(1),
            position: at(2),
        },
    ])
    .unwrap();
    let base_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(base))
        .unwrap();
    let captor_id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(captor))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(1),
        caster: captor_id.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(captor_id).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(1),
        caster: captor_id.into(),
        cast,
        target: AbilityTarget::Entity(base_id),
    }])
    .unwrap();
    assert_eq!(sim.owner(base_id), Some(HouseId(1)));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), lost), Some(1));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), lost), Some(0));
}

#[test]
fn two_house_rules_choose_a_winner_after_defeat_without_startup_false_positive() {
    let ini = "\
[Tag:Base]\n[Tag:Lost]\n\
[Counter:Living]\nScope=Global\nMin=0\nMax=32\nInitial=0\n\
[Entity:Building]\nTags=Base\n\
[Entity:Controller]\nEvents=Join,Check\n\
[Event:Join]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Global,Living,1)\n\
[Event:Check]\nEvent=OnPeriodicTick(2)\n\
Condition=Cond_ValueLT(Counter(Global,Living),2),Cond_HasTag(OwnerHouse,Lost,false)\n\
Effect=Eff_VictoryHouse(OwnerHouse)\n\
[Event:Missing]\nGlobal=yes\nEvent=OnHouseTagChanged(Base,Lost)\nEffect=Eff_DefeatHouse(OwnerHouse)\n\
[Event:Defeated]\nGlobal=yes\nEvent=OnHouseDefeated\n\
Effect=Eff_AddCounter(Global,Living,-1),Eff_SetTag(OwnerHouse,Lost,true)\n";
    let compiled = compile_ini("two-house-winner.ini", ini).unwrap();
    let building = compiled.symbols.template("Building").unwrap();
    let controller = compiled.symbols.template("Controller").unwrap();
    let living = compiled.symbols.counter("Living").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        spawn(controller, 0),
        spawn(building, 0),
        spawn(controller, 1),
        spawn(building, 1),
    ])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Global, living), Some(2));
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Active));
    assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Active));
    let loser_base = sim
        .entities()
        .find(|&id| sim.template(id) == Some(building) && sim.owner(id) == Some(HouseId(0)))
        .unwrap();
    sim.step(&[Command::Despawn { entity: loser_base }])
        .unwrap();
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    assert_eq!(sim.counter(ScopeTarget::Global, living), Some(1));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    assert_eq!(
        sim.house_outcome(HouseId(1)),
        Some(HouseOutcome::Victorious)
    );
}

#[test]
fn optional_ini_cleanup_targets_only_the_defeated_house() {
    let ini = "\
[Tag:Base]\n[Tag:Lost]\n\
[Entity:Building]\nTags=Base\n\
[Entity:Unit]\nEvents=Cleanup\n\
[Event:Missing]\nGlobal=yes\nEvent=OnHouseTagChanged(Base,Lost)\nEffect=Eff_DefeatHouse(OwnerHouse)\n\
[Event:Defeated]\nGlobal=yes\nEvent=OnHouseDefeated\nEffect=Eff_SetTag(OwnerHouse,Lost,true)\n\
[Event:Cleanup]\nEvent=OnPeriodicTick(4)\nCondition=Cond_HasTag(OwnerHouse,Lost)\nEffect=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("optional-cleanup.ini", ini).unwrap();
    let building = compiled.symbols.template("Building").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        spawn(building, 0),
        spawn(unit, 0),
        spawn(building, 1),
        spawn(unit, 1),
    ])
    .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == Some(building) && sim.owner(id) == Some(HouseId(0)))
        .unwrap();
    sim.step(&[Command::Despawn { entity: victim }]).unwrap();
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Defeated));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(
        !sim.entities()
            .any(|id| sim.template(id) == Some(unit) && sim.owner(id) == Some(HouseId(0)))
    );
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == Some(unit) && sim.owner(id) == Some(HouseId(1)))
    );
}

#[test]
fn diplomacy_requires_a_house_predicate_and_respects_the_live_group_floor() {
    use engine_schema::HouseGroup;
    use engine_sim::RuntimeUnsupported;
    let invalid = compile_ini(
        "entity-gate.ini",
        "[Tag:T]\n[Condition:C]\nOp=Cond_HasTag(Self,T)\n[Diplomacy]\nChangeCondition=C\n",
    )
    .unwrap();
    let error = Sim::try_new(invalid.rules, 3).err().unwrap();
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Diplomacy)
    );
    let c=compile_ini("split.ini","[Diplomacy]\nMinimumAlliances=3\nChangeCondition=C\n[Condition:C]\nOp=Cond_ValueGT(Counter(OwnerHouse,Permit),0)\n[Counter:Permit]\nScope=House\nMin=0\nMax=1\nInitial=0\n").unwrap();
    let mut sim = Sim::new(c.rules, 4);
    let change = |h, alliance| Command::SetAlliance {
        house: HouseId(h),
        alliance,
    };
    let allow = |h| Command::AddCounter {
        target: ScopeTarget::House(HouseId(h)),
        counter: c.symbols.counter("Permit").unwrap(),
        delta: 1,
    };
    assert!(!sim.can_change_alliance(HouseId(1), 0));
    sim.step(&[change(1, 0), allow(1), allow(2)]).unwrap();
    assert_eq!(sim.active_count(HouseGroup::Alliance), 4);
    assert!(sim.can_change_alliance(HouseId(1), 0));
    sim.step(&[change(1, 0), change(2, 0)]).unwrap();
    assert_eq!(sim.active_count(HouseGroup::Alliance), 3);
    assert_eq!(sim.houses_are_allied(HouseId(2), HouseId(0)), Some(false));
    sim.step(&[change(1, u32::MAX), change(2, 0)]).unwrap();
    assert_eq!(sim.houses_are_allied(HouseId(2), HouseId(0)), Some(true));
    assert_eq!(sim.active_count(HouseGroup::Side), 1);
}
