// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_sim::{AbilityTarget, CastPhase, Command, HouseId, OperationId, ScopeTarget};

use super::common::{cell, setup_with, spawn};

const LIFE: &str = include_str!("lifecycle.ini");

#[test]
fn temporary_locomotor_override_does_not_change_the_authored_subcell_layout() {
    let (mut sim, symbols) = setup_with(LIFE, false);
    let group: Vec<_> = (0..5)
        .map(|_| spawn(&mut sim, &symbols, "LifeUnit", 0, cell(6, 5)).unwrap())
        .collect();
    let saved: Vec<_> = group
        .iter()
        .map(|&id| {
            (
                id,
                sim.ground_subcell(id).unwrap(),
                sim.position(id).unwrap(),
            )
        })
        .collect();
    let status = engine_schema::StatusId(
        symbols
            .iter()
            .find(|entry| {
                entry.kind == engine_schema::RuleKind::Status && entry.name == "LifeForceSingle"
            })
            .unwrap()
            .id,
    );
    let counter = symbols.counter("LifeOverride").unwrap();
    for (delta, active) in [(1, true), (-1, false)] {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(group[2]),
            counter,
            delta,
        }])
        .unwrap();
        assert_eq!(sim.active_statuses(group[2]).any(|id| id == status), active);
        for &(id, slot, position) in &saved {
            assert_eq!(sim.ground_subcell(id), Some(slot));
            assert_eq!(sim.position(id), Some(position));
        }
    }
}

#[test]
fn death_transform_and_container_entry_release_only_the_affected_subcell() {
    for action in [1, 2, 3] {
        let (mut sim, symbols) = setup_with(LIFE, false);
        let at = cell(6, 5);
        if action == 3 {
            spawn(&mut sim, &symbols, "LifeCarrier", 0, cell(6, 7)).unwrap();
        }
        let mut group = Vec::new();
        for _ in 0..5 {
            group.push(spawn(&mut sim, &symbols, "LifeUnit", 0, at).unwrap());
        }
        let saved: Vec<_> = group
            .iter()
            .map(|&id| {
                (
                    id,
                    sim.ground_subcell(id).unwrap(),
                    sim.position(id).unwrap(),
                )
            })
            .collect();
        let affected = group[2];
        let released = saved[2].1.1;
        let counter = symbols.counter("LifeAction").unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(affected),
            counter,
            delta: action,
        }])
        .unwrap();
        for &(id, slot, position) in saved.iter().filter(|(id, _, _)| *id != affected) {
            assert_eq!(sim.ground_subcell(id), Some(slot), "action {action}");
            assert_eq!(sim.position(id), Some(position), "action {action}");
        }
        match action {
            1 => {
                assert!(!sim.is_alive(affected), "damage did not cause death");
                let replacement = spawn(&mut sim, &symbols, "Five", 0, at).unwrap();
                assert_eq!(sim.ground_subcell(replacement).unwrap().1, released);
            }
            2 => {
                assert!(
                    !sim.is_alive(affected),
                    "transform did not retire its input"
                );
                let output = sim
                    .entities()
                    .find(|&id| sim.template(id) == symbols.template("LifeTransformed"))
                    .unwrap();
                assert_eq!(sim.ground_subcell(output).unwrap().0, at);
                assert_eq!(sim.ground_subcell(output).unwrap().1, released);
            }
            3 => {
                assert!(sim.is_alive(affected));
                assert!(
                    sim.ground_subcell(affected).is_none(),
                    "passenger still claims ground"
                );
                let replacement = spawn(&mut sim, &symbols, "Five", 0, at).unwrap();
                assert_eq!(sim.ground_subcell(replacement).unwrap().1, released);
                sim.step(&[Command::AddCounter {
                    target: ScopeTarget::Entity(affected),
                    counter,
                    delta: 1,
                }])
                .unwrap();
                assert!(sim.is_alive(affected));
                assert!(
                    sim.ground_subcell(affected).is_some(),
                    "passenger failed to exit"
                );
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn changing_one_owner_is_rejected_and_refunded_but_same_bucket_group_change_succeeds() {
    for all in [false, true] {
        let (mut sim, symbols) = setup_with(LIFE, false);
        let caster = spawn(&mut sim, &symbols, "LifeCaster", 2, cell(2, 5)).unwrap();
        let mut group = Vec::new();
        for _ in 0..5 {
            group.push(spawn(&mut sim, &symbols, "LifeUnit", 0, cell(6, 5)).unwrap());
        }
        let saved: Vec<_> = group
            .iter()
            .map(|&id| {
                (
                    id,
                    sim.ground_subcell(id).unwrap(),
                    sim.position(id).unwrap(),
                )
            })
            .collect();
        let ability = symbols
            .ability(if all {
                "LifeCaptureAll"
            } else {
                "LifeCaptureOne"
            })
            .unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(2),
            caster: caster.into(),
            ability,
        }])
        .unwrap();
        if !all {
            let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
            let cast = pending.id;
            sim.step(&[Command::SelectAbilityTarget {
                stage: pending.stage,
                attempt: pending.attempt,
                house: HouseId(2),
                caster: caster.into(),
                cast,
                target: AbilityTarget::Entity(group[2]),
            }])
            .unwrap();
        }
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        for &(id, slot, position) in &saved {
            assert_eq!(
                sim.owner(id),
                Some(if all { HouseId(2) } else { HouseId(0) })
            );
            assert_eq!(sim.ground_subcell(id), Some(slot));
            assert_eq!(sim.position(id), Some(position));
        }
        if !all && let Some(pending) = sim.cast_sessions(caster).into_iter().next() {
            assert_eq!(pending.phase, CastPhase::WaitingForTarget);
            assert_eq!(pending.paid, 10);
            sim.step(&[Command::CancelOperation {
                house: HouseId(2),
                operation: OperationId::Cast {
                    caster: caster.into(),
                    cast: pending.id,
                },
            }])
            .unwrap();
            assert!(sim.cast_sessions(caster).is_empty());
        }
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(2)),
                symbols.counter("LifeMoney").unwrap()
            ),
            Some(if all { 90 } else { 100 }),
            "the failed transfer must not retain the prepaid cost"
        );
    }
}

#[test]
fn relocating_a_group_preserves_bystanders_and_fills_distinct_destination_slots() {
    let (mut sim, symbols) = setup_with(LIFE, false);
    let caster = spawn(&mut sim, &symbols, "LifeCaster", 0, cell(2, 5)).unwrap();
    let source = cell(6, 5);
    let destination = cell(10, 5);
    let mut movers = Vec::new();
    let mut bystanders = Vec::new();
    for _ in 0..3 {
        movers.push(spawn(&mut sim, &symbols, "LifeMove", 0, source).unwrap());
    }
    for _ in 0..2 {
        bystanders.push(spawn(&mut sim, &symbols, "LifeUnit", 0, source).unwrap());
    }
    for _ in 0..2 {
        bystanders.push(spawn(&mut sim, &symbols, "Five", 0, destination).unwrap());
    }
    let saved: Vec<_> = bystanders
        .iter()
        .map(|&id| {
            (
                id,
                sim.ground_subcell(id).unwrap(),
                sim.position(id).unwrap(),
            )
        })
        .collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability("LifeRelocate").unwrap(),
    }])
    .unwrap();
    for (stage, at) in [source, destination].into_iter().enumerate() {
        let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: stage as u16,
            attempt: 0,
            house: HouseId(0),
            caster: caster.into(),
            cast,
            target: AbilityTarget::Cell(at),
        }])
        .unwrap();
        if stage == 0 {
            let mut captured: Vec<_> = sim
                .cast_sessions(caster)
                .into_iter()
                .next()
                .unwrap()
                .captured
                .into_iter()
                .map(|(id, _, _)| id.to_wire())
                .collect();
            let mut expected: Vec<_> = movers.iter().map(|id| id.to_wire()).collect();
            captured.sort_unstable();
            expected.sort_unstable();
            assert_eq!(
                captured, expected,
                "the cast did not capture all three subcell members"
            );
        }
    }
    for &(id, slot, position) in &saved {
        assert_eq!(
            sim.ground_subcell(id),
            Some(slot),
            "relocation displaced a bystander"
        );
        assert_eq!(sim.position(id), Some(position));
    }
    let mut used = Vec::new();
    for id in movers.into_iter().chain(bystanders.into_iter().skip(2)) {
        let (at, slot, _) = sim.ground_subcell(id).unwrap();
        assert_eq!(at, destination);
        assert!(
            !used.contains(&slot),
            "relocation duplicated a destination slot"
        );
        used.push(slot);
    }
    assert_eq!(used.len(), 5);
}

#[test]
fn a_same_bucket_exit_and_incompatible_owner_transfer_are_rejected_atomically() {
    for conflicting in [false, true] {
        let (mut sim, symbols) = setup_with(LIFE, false);
        let host = spawn(&mut sim, &symbols, "LifeCollisionHost", 1, cell(6, 7)).unwrap();
        let occupied = spawn(&mut sim, &symbols, "LifeMove", 0, cell(6, 6)).unwrap();
        let passenger = spawn(
            &mut sim,
            &symbols,
            if conflicting {
                "LifeCollisionPassenger"
            } else {
                "LifeControlPassenger"
            },
            0,
            cell(5, 7),
        )
        .unwrap();
        let before = (sim.ground_subcell(occupied), sim.position(occupied));
        sim.step(&[Command::RequestAbility {
            house: HouseId(1),
            caster: host.into(),
            ability: symbols.ability("LifeLoadPassenger").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(host).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(1),
            caster: host.into(),
            cast,
            target: AbilityTarget::Entity(passenger),
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_alive(passenger));
        assert_eq!(sim.owner(passenger), Some(HouseId(0)));
        assert_eq!(sim.owner(occupied), Some(HouseId(0)));
        assert_eq!(
            (sim.ground_subcell(occupied), sim.position(occupied)),
            before
        );
        let money = sim.counter(
            ScopeTarget::House(HouseId(1)),
            symbols.counter("LifeMoney").unwrap(),
        );
        if conflicting {
            assert!(
                sim.ground_subcell(passenger).is_none(),
                "the conflicting exit must remain in the container"
            );
            assert_eq!(money, Some(100), "the rejected bucket charged the house");
        } else {
            let (at, slot, _) = sim
                .ground_subcell(passenger)
                .expect("control exit did not commit");
            assert_eq!(
                at,
                cell(6, 6),
                "the control did not exercise the shared destination"
            );
            assert_ne!(slot, before.0.unwrap().1);
            assert_eq!(
                money,
                Some(90),
                "the control event did not commit its effects"
            );
        }
    }
}
