// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support::{setup, spawn};
use engine_sim::{AbilityTarget, Command, HouseId, OperationId, ScopeTarget};

const RULES: &str = "[Tag:Anchor]\n\
[Tag:Goal]\n\
[Tag:MarkedAnchor]\n\
[Tag:MarkedGoal]\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=Shared\n\
[Entity:Shooter]\nAbilities=Shared\n\
[Entity:AnchorEntity]\nTags=Anchor\n\
[Entity:GoalEntity]\nTags=Goal\n\
[Entity:Invalid]\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:FindAnchor]\nRadius=8\nIndexTag=Anchor\n\
[SearchArea:FindGoal]\nRadius=2\nIndexTag=Goal\n\
[SearchArea:Aim]\nRadius=8\n\
[QueueManager:Q]\nScope=Entity\nCapacity=1\n\
[Ability:Shared]\nSearchArea=Aim\nTriggerMode=Active,Auto\nQueueManager=Q\nChargeTime=4\nCooldown=100\nStartCondition=Cond_ValueLT(Counter(OwnerHouse,Done),1)\nCastSteps=First,Second\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[CastStep:First]\nInput=Entity\nAutoSearchArea=FindAnchor\nEffects=Eff_SetTag(Target,MarkedAnchor,true)\n\
[CastStep:Second]\nInput=Entity\nAutoSearchArea=FindGoal\nAutoSearchOrigin=Previous\nEffects=Eff_SetTag(Target,MarkedGoal,true)\n";

#[test]
fn same_ability_runs_as_button_auto_queue_and_weapon_with_two_stages() {
    for entry in ["button", "auto", "weapon"] {
        let rules = if entry == "weapon" {
            RULES.to_owned()
        } else {
            RULES.replace("SearchArea=Aim\n", "")
        };
        let (mut sim, symbols) = setup(&rules);
        let actor = symbols
            .template(if entry == "weapon" { "Shooter" } else { "Lab" })
            .unwrap();
        let anchor = symbols.template("AnchorEntity").unwrap();
        let goal = symbols.template("GoalEntity").unwrap();
        let invalid = symbols.template("Invalid").unwrap();
        let victim = symbols.template("Victim").unwrap();
        let ability = symbols.ability("Shared").unwrap();
        let done = symbols.counter("Done").unwrap();
        let marked_anchor = symbols.tag("MarkedAnchor").unwrap();
        let marked_goal = symbols.tag("MarkedGoal").unwrap();
        let mut commands = vec![
            spawn(actor, 0, 1, 1),
            spawn(anchor, 0, 4, 1),
            spawn(goal, 0, 5, 1),
            spawn(goal, 0, 1, 2),
        ];
        if entry == "button" {
            commands.push(spawn(invalid, 0, 8, 3));
        }
        if entry == "weapon" {
            commands.push(spawn(victim, 1, 6, 1));
        }
        sim.step(&commands).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        if entry == "button" {
            let order = sim.production_queue(ids[0])[0].id;
            let automatic = OperationId::EntityProduction {
                entity: ids[0],
                order,
            };
            sim.step(&[
                Command::CancelOperation {
                    house: HouseId(0),
                    operation: automatic,
                },
                Command::RequestAbility {
                    house: HouseId(0),
                    caster: ids[0].into(),
                    ability,
                },
            ])
            .unwrap();
            let queue = sim.production_queue(ids[0]);
            assert_eq!(queue.len(), 1, "manual request admitted after cancellation");
            assert_ne!(queue[0].id, order);
            let manual = OperationId::EntityProduction {
                entity: ids[0],
                order: queue[0].id,
            };
            let mut selected_cast = None;
            for _ in 0..12 {
                selected_cast = sim
                    .observe_production_operation(HouseId(0), manual)
                    .and_then(|view| view.cast);
                if selected_cast.is_some() {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            let (caster, cast) = selected_cast.expect("manual operation waits for input");
            sim.step(&[
                Command::Despawn { entity: ids[4] },
                Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: HouseId(0),
                    caster: caster.into(),
                    cast,
                    target: AbilityTarget::Entity(ids[4]),
                },
            ])
            .unwrap();
            let state = sim
                .cast_session(caster, cast)
                .expect("invalid target can be reselected");
            assert_eq!(state.stage, 0);
            assert!(state.selected.is_none());
            sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(0),
                caster: caster.into(),
                cast,
                target: AbilityTarget::Entity(ids[1]),
            }])
            .unwrap();
            assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
            sim.step(&[Command::SelectAbilityTarget {
                stage: 1,
                attempt: 0,
                house: HouseId(0),
                caster: caster.into(),
                cast,
                target: AbilityTarget::Entity(ids[3]),
            }])
            .unwrap();
        } else {
            for _ in 0..20 {
                if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
                    break;
                }
                sim.step(&[]).unwrap();
            }
        }
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), done),
            Some(1),
            "{entry}"
        );
        assert!(
            sim.has_tag(ScopeTarget::Entity(ids[1]), marked_anchor),
            "{entry}"
        );
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(ids[2]), marked_goal),
            entry != "button",
            "{entry}"
        );
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(ids[3]), marked_goal),
            entry == "button",
            "{entry}"
        );
    }
}
