// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn setup_release(scope: &str, blocked: bool) -> (Case, EntityId, AbilityId) {
    setup_lane(scope, blocked, 4)
}

fn setup_lane(scope: &str, blocked: bool, capacity: u8) -> (Case, EntityId, AbilityId) {
    let ini = RULES
        .replace("Capacity=4", &format!("Capacity={capacity}"))
        .replace("SCOPE", scope)
        .replace("INITIAL", "100")
        .replace("[Entity:Unit]", "[Entity:Unit]\nProductionLimit=1")
        .replace("Abilities=Build", "Abilities=Build,Take")
        + "ProductPlacement=Exit(5,Transfer)\n[Ability:Take]\nTriggerMode=Active\nCastSteps=Capture\n[CastStep:Capture]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n";
    let take = compile_ini("capture.ini", &ini)
        .unwrap()
        .symbols
        .ability("Take")
        .unwrap();
    let mut s = setup_houses(&ini, 2);
    let mut commands = vec![
        request(&s),
        Command::Spawn {
            house: HouseId(1),
            template: s.factory_type,
            position: pos(10, 5),
        },
    ];
    if blocked {
        commands.extend([spawn(s.host_type, 5, 5), spawn(s.host_type, 4, 6)]);
    }
    s.sim.step(&commands).unwrap();
    let other = s
        .sim
        .entities()
        .find(|&entity| s.sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
    assert_eq!(money(&s), 60);
    (s, other, take)
}

fn capture(s: &mut Case, caster: EntityId, ability: AbilityId) {
    let house = HouseId(1);
    let balance = s.sim.counter(ScopeTarget::House(house), s.money);
    s.sim
        .step(&[Command::RequestAbility {
            house,
            caster: caster.into(),
            ability,
        }])
        .unwrap();
    let cast = s
        .sim
        .cast_sessions(caster)
        .into_iter()
        .find(|c| c.ability == ability)
        .unwrap()
        .id;
    s.sim
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house,
            caster: caster.into(),
            cast,
            target: engine_sim::AbilityTarget::Entity(s.factory),
        }])
        .unwrap();
    assert_eq!(s.sim.owner(s.factory), Some(house));
    assert_eq!(money(s), 60);
    assert_eq!(s.sim.counter(ScopeTarget::House(house), s.money), balance);
}

#[test]
fn acquisition_preserves_paid_release_identity_deadline_and_limit() {
    for scope in ["Entity", "House"] {
        let (mut s, caster, take) = setup_release(scope, false);
        let before = s.sim.production_queue(s.factory)[0];
        let capacity =
            |sim: &Sim| sim.observe_production_batch_capacity(HouseId(1), caster, s.ability);
        assert_eq!(capacity(&s.sim), Ok(1));
        capture(&mut s, caster, take);
        let after = s.sim.production_queue(s.factory)[0];
        assert_eq!(before.id, after.id);
        assert_eq!(before.due_frame, after.due_frame);
        assert_eq!(after.initiator_house, HouseId(1));
        assert!(
            s.sim
                .house_production_queue(HouseId(0), s.manager)
                .is_empty()
        );
        assert_eq!(
            s.sim
                .observe_production_batch_capacity(HouseId(1), caster, s.ability),
            Ok(0)
        );
        let due = before.due_frame.unwrap();
        while s.sim.frame() < due {
            assert_eq!(units(&s), 0);
            s.sim.step(&[]).unwrap();
        }
        let child = s
            .sim
            .entities()
            .find(|&entity| s.sim.template(entity) == Some(s.unit_type))
            .unwrap();
        assert_eq!(s.sim.owner(child), Some(HouseId(1)));
        assert!(s.sim.production_queue_is_empty(s.factory));
        assert_eq!(
            s.sim
                .observe_production_batch_capacity(HouseId(1), caster, s.ability),
            Ok(0)
        );
        s.sim.step(&[Command::Despawn { entity: child }]).unwrap();
        assert_eq!(
            s.sim
                .observe_production_batch_capacity(HouseId(1), caster, s.ability),
            Ok(1)
        );
        assert_eq!(money(&s), 60);
        assert_eq!(
            s.sim.counter(ScopeTarget::House(HouseId(1)), s.money),
            Some(100)
        );
    }
}

#[test]
fn blocked_acquired_release_cannot_be_duplicated_or_refunded_to_either_account() {
    for destroy in [false, true] {
        let (mut s, caster, take) = setup_release("House", true);
        let order = s.sim.production_queue(s.factory)[0].id;
        for _ in 0..7 {
            s.sim.step(&[]).unwrap();
        }
        capture(&mut s, caster, take);
        let cancel = |house| Command::CancelOperation {
            house,
            operation: OperationId::HouseProduction {
                manager: s.manager,
                order,
            },
        };
        s.sim.step(&[cancel(HouseId(0))]).unwrap();
        assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
        let remove = if destroy {
            Command::Despawn { entity: s.factory }
        } else {
            cancel(HouseId(1))
        };
        s.sim.step(&[remove]).unwrap();
        assert!(
            s.sim
                .house_production_queue(HouseId(1), s.manager)
                .is_empty()
        );
        assert_eq!(
            s.sim
                .observe_production_batch_capacity(HouseId(1), caster, s.ability),
            Ok(1)
        );
        assert_eq!(units(&s), 0);
        assert_eq!(money(&s), 60);
        assert_eq!(
            s.sim.counter(ScopeTarget::House(HouseId(1)), s.money),
            Some(100)
        );
    }
}

#[test]
fn release_cannot_transfer_unpaid_or_targeted_work() {
    let ini = RULES.replace("SCOPE", "Entity").replace("INITIAL", "100")
        + "ProductPlacement=Exit(3,Transfer)\n";
    for bad in ["Exit(0,Transfer)", "Exit(1,Take)", "Exit(5,Transfer,1)"] {
        assert!(compile_ini("invalid.ini", &ini.replace("Exit(3,Transfer)", bad)).is_err());
    }
    assert!(compile_ini("invalid.ini", &ini.replace("DuringCharge", "PayOnCast")).is_err());
    assert!(compile_ini("invalid.ini", &(ini.clone() + "Burst=2\nBurstDelay=1\n")).is_err());
    assert!(
        compile_ini(
            "invalid.ini",
            &(ini + "CastSteps=At\n[CastStep:At]\nInput=Cell\n")
        )
        .is_err()
    );
}

#[test]
fn release_is_not_charged_again_by_speed_changes_or_a_second_order() {
    for delay in [5, 39] {
        let ini = RULES.replace("SCOPE", "House").replace("INITIAL", "100")
            + &format!("ProductPlacement=Exit({delay},Transfer)\n");
        let mut s = setup_rules(&ini);
        s.sim.step(&[request(&s), request(&s)]).unwrap();
        for _ in 0..4 {
            s.sim.step(&[]).unwrap();
        }
        let due = s.sim.production_queue(s.factory)[0].due_frame.unwrap();
        let first = s.sim.production_queue(s.factory)[0].id;
        let speed = |counter| add(ScopeTarget::Entity(s.factory), counter, 1);
        s.sim.step(&[speed(s.stop)]).unwrap();
        while s.sim.frame() < due {
            assert_eq!(money(&s), 60);
            assert_eq!(units(&s), 0);
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(units(&s), 1);
        let queue = s.sim.production_queue(s.factory);
        assert_eq!(queue.len(), 1);
        assert_ne!(queue[0].id, first);
        for _ in 0..10 {
            s.sim.step(&[]).unwrap();
            assert_eq!(money(&s), 60);
            assert_eq!(units(&s), 1);
        }
        s.sim.step(&[speed(s.fast)]).unwrap();
        for _ in 0..delay + 10 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(money(&s), 20);
        assert_eq!(units(&s), 2);
        assert!(s.sim.production_queue_is_empty(s.factory));
    }
}

#[test]
fn old_owner_cannot_freeze_a_paid_product_and_slot_reuse_cannot_inherit_it() {
    let (mut s, caster, take) = setup_release("House", false);
    let order = s.sim.production_queue(s.factory)[0].id;
    s.sim
        .step(&[Command::SetOperationHold {
            house: HouseId(0),
            operation: OperationId::HouseProduction {
                manager: s.manager,
                order,
            },
            held: true,
        }])
        .unwrap();
    for _ in 0..9 {
        s.sim.step(&[]).unwrap();
    }
    capture(&mut s, caster, take);
    assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
    for _ in 0..6 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);

    let (mut s, _, _) = setup_release("Entity", false);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    s.sim.step(&[spawn(s.factory_type, 4, 5)]).unwrap();
    for _ in 0..9 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), 100);
    assert_eq!(units(&s), 0);
    for entity in s.sim.entities() {
        assert_eq!(s.sim.releasing_product(entity), None);
    }
}

#[test]
fn a_full_recipient_lane_keeps_both_paid_casts_and_their_original_exits() {
    let (mut s, other, take) = setup_lane("House", true, 1);
    let house = HouseId(1);
    s.sim
        .step(&[Command::RequestAbility {
            house,
            caster: other.into(),
            ability: s.ability,
        }])
        .unwrap();
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    let received = s.sim.production_queue(s.factory)[0].id;
    let owned = s.sim.production_queue(other)[0];
    let due = owned.due_frame.unwrap();
    assert_eq!(s.sim.releasing_product(other), Some(s.unit_type));
    assert_eq!(s.sim.counter(ScopeTarget::House(house), s.money), Some(60));
    capture(&mut s, other, take);
    let lane = s.sim.house_production_queue(house, s.manager);
    assert_eq!(lane.len(), 2);
    assert_eq!(lane[0].id, owned.id);
    assert_eq!(lane[1].id, received);
    // Lane order follows the transfer, not globally increasing order IDs.
    assert!(owned.id > received);
    for x in lane {
        let operation = OperationId::HouseProduction {
            manager: s.manager,
            order: x.id,
        };
        assert!(
            s.sim
                .house_production_order(house, s.manager, x.id)
                .is_some()
        );
        assert!(
            s.sim
                .observe_production_operation(house, operation)
                .is_some()
        );
    }
    assert_eq!(s.sim.releasing_product(other), Some(s.unit_type));
    assert_eq!(s.sim.releasing_product(s.factory), Some(s.unit_type));
    while s.sim.frame() < due {
        assert_eq!(units(&s), 0);
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(s.sim.releasing_product(other), None);
    let blocker = s
        .sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(s.host_type))
        .unwrap();
    s.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    assert_eq!(units(&s), 2);
    let mut exits = s
        .sim
        .entities()
        .filter(|&id| s.sim.template(id) == Some(s.unit_type))
        .map(|id| {
            assert_eq!(s.sim.owner(id), Some(house));
            s.sim.position(id).unwrap().cell_floor().x
        })
        .collect::<Vec<_>>();
    exits.sort_unstable();
    assert!(exits[0] <= 5 && exits[1] >= 10, "{exits:?}");
    assert!(s.sim.house_production_queue(house, s.manager).is_empty());
    assert_eq!(money(&s), 60);
    assert_eq!(s.sim.counter(ScopeTarget::House(house), s.money), Some(60));
    assert_eq!(
        s.sim
            .observe_production_batch_capacity(house, other, s.ability),
        Ok(0)
    );
}
