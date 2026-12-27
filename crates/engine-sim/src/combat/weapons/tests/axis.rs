// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const AIM: &str = "
[Counter:Points]
Scope=House
Min=0
Max=10
Initial=0
[Entity:Tower]
Abilities=Fire
Aim.TurnRate=32
Aim.ReturnRate=16
Aim.HoldFrames=3
[Entity:Victim]
Vitality.MaxHP=100
[Entity:Worker]
[SearchArea:Range]
Radius=8
[Ability:Fire]
SearchArea=Range
TriggerMode=Auto
Cooldown=3
CostMode=PayOnCast
Cost=Points(1)
Effects=Eff_DealDamage(Target,20)
";

#[test]
fn axis_primitives_are_typed_and_require_an_acquisition_source() {
    for field in [
        "Aim.HoldFrames=1",
        "Aim.InitialFacing=160",
        "Aim.TurnRate=1\nAim.InitialFacing=256",
        "Aim.TurnRate=0",
        "Aim.TurnRate=129",
        "Aim.TurnRate=1\nAim.Tolerance=129",
        "Aim.TurnRate=2\nAim.HoldFrames=5\nAim.ReturnRate=0",
        "Aim.TurnRate=-1",
    ] {
        let input = RULES.replace("Abilities=Fire", &format!("Abilities=Fire\n{field}"));
        assert!(compile_ini("bad.ini", &input).is_err(), "{field}");
    }
    assert!(compile_ini("unmounted.ini", &AIM.replace("Abilities=Fire\n", "")).is_err());
}

#[test]
fn independent_heading_changes_first_shot_without_turning_the_body() {
    for (heading, delay) in [(0, 4), (160, 1), (255, 4)] {
        let input = AIM
            .replace("Aim.ReturnRate=16\nAim.HoldFrames=3", "Aim.ReturnRate=0")
            .replace(
                "Aim.TurnRate=32",
                &format!("Aim.TurnRate=32\nAim.InitialFacing={heading}"),
            );
        let (mut sim, ids) = setup_at(&input, false, 6);
        let turret = ids[0];
        assert_eq!(sim.aim_facing(turret), Some(heading << 8));
        for frame in 1..=delay {
            let credit = Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: engine_schema::CounterId(0),
                delta: 1,
            };
            sim.step(if frame == 1 {
                std::slice::from_ref(&credit)
            } else {
                &[]
            })
            .unwrap();
            assert_eq!(
                sim.health(ids[1]).unwrap().0,
                if frame == delay { 80 } else { 100 },
                "{heading}/{frame}"
            );
            assert_eq!(sim.facing(turret), Some(0));
        }
    }
}

#[test]
fn shared_turn_budget_precedes_payment_and_idle_return_uses_the_last_commit() {
    let (mut sim, ids) = setup_at(AIM, false, 6);
    let turret = ids[0];
    let other = ids[1];
    let target = ScopeTarget::House(HouseId(0));
    let counter = engine_schema::CounterId(0);
    assert_eq!(sim.aim_facing(turret), Some(0));
    sim.step(&[Command::AddCounter {
        target,
        counter,
        delta: 5,
    }])
    .unwrap();
    for (i, facing) in [57344, 49152, 40960, 32768].into_iter().enumerate() {
        if i != 0 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.aim_facing(turret), Some(facing));
        assert_eq!(
            sim.counter(target, counter),
            Some(if i == 3 { 4 } else { 5 })
        );
        assert_eq!(sim.health(other).unwrap().0, if i == 3 { 80 } else { 100 });
    }
    let hash = sim.state_hash();
    let slot = sim.registry.get(turret).unwrap().slot;
    *sim.entities
        .aim_axes
        .get_mut(slot)
        .unwrap()
        .facing
        .as_mut()
        .unwrap() += 1;
    assert_ne!(sim.state_hash(), hash);
    *sim.entities
        .aim_axes
        .get_mut(slot)
        .unwrap()
        .facing
        .as_mut()
        .unwrap() -= 1;
    assert_eq!(sim.state_hash(), hash);
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert_eq!(sim.aim_facing(turret), Some(32768));
    sim.step(&[]).unwrap();
    assert_eq!(sim.aim_facing(turret), Some(32768));
    sim.step(&[]).unwrap();
    assert_eq!(sim.aim_facing(turret), Some(28672));
    for _ in 0..7 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.aim_facing(turret), sim.facing(turret));
    assert_eq!(sim.counter(target, counter), Some(4));
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn a_charge_projects_work_and_a_single_exit_without_leaking_a_target() {
    use crate::{ChargePhase::*, PresentationEvent};
    let input = RULES.replace("Cooldown=3", "Cooldown=3\nChargeTime=28");
    for interrupted in [true, false] {
        let (mut observed, ids) = setup(&input, true);
        let (mut blind, _) = setup(&input, true);
        observed.set_presentation_enabled(true);
        let mut phases = Vec::new();
        for t in 0..=28 {
            let commands = match t {
                0 => vec![Command::SetAlliance {
                    house: HouseId(1),
                    alliance: 1,
                }],
                9 if interrupted => vec![Command::Despawn { entity: ids[1] }],
                _ => vec![],
            };
            observed.step(&commands).unwrap();
            blind.step(&commands).unwrap();
            assert_eq!(observed.state_hash(), blind.state_hash());
            let active = (!interrupted || t < 9) && t < 28;
            assert_eq!(
                observed.charge_elapsed(ids[0], AbilityId(0)),
                active.then_some(t),
                "tick {t}"
            );
            for event in observed.presentation_events() {
                match *event {
                    PresentationEvent::Charge { source, phase, .. } => {
                        assert_eq!(source, ids[0]);
                        phases.push((t, phase));
                    }
                    PresentationEvent::WeaponFired { .. } => assert!(!interrupted && t == 28),
                    _ => {}
                }
            }
        }
        assert_eq!(
            phases,
            vec![
                (0, Started),
                if interrupted {
                    (9, Interrupted)
                } else {
                    (28, Ready)
                }
            ]
        );
        if !interrupted {
            assert_eq!(observed.health(ids[1]).unwrap().0, 80);
        }
    }
}

#[test]
fn cooldown_tracks_only_the_committed_live_handle_and_never_pays_for_tracking() {
    let input = AIM.replace("Cooldown=3", "Cooldown=30");
    for ordered in [false, true] {
        let (mut sim, ids) = setup_at(&input, false, 6);
        let turret = sim.registry.get(ids[0]).unwrap();
        let old = sim.registry.get(ids[1]).unwrap();
        let victim = sim.template(ids[1]).unwrap();
        let payment = ScopeTarget::House(HouseId(0));
        let counter = engine_schema::CounterId(0);
        if ordered {
            sim.issue_attack_order(HouseId(0), &[turret], ids[1]);
        }
        sim.step(&[Command::AddCounter {
            target: payment,
            counter,
            delta: 3,
        }])
        .unwrap();
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.aim_facing(ids[0]), Some(32768));
        assert_eq!(sim.counter(payment, counter), Some(2));
        assert_eq!(sim.health(ids[1]), Some((80, 100)));

        let hash = sim.state_hash();
        let locked = sim
            .entities
            .aim_axes
            .get_mut(turret.slot)
            .unwrap()
            .tracking
            .take();
        assert!(locked.is_some());
        assert_ne!(sim.state_hash(), hash);
        sim.entities.aim_axes.get_mut(turret.slot).unwrap().tracking = locked;
        assert_eq!(sim.state_hash(), hash);

        sim.step(&[
            Command::Despawn { entity: ids[1] },
            Command::Spawn {
                template: victim,
                house: HouseId(1),
                position: Position::at_cell_center(CellCoord { x: 3, y: 0 }),
            },
        ])
        .unwrap();
        let next = sim
            .entities()
            .find(|&e| sim.owner(e) == Some(HouseId(1)))
            .unwrap();
        let handle = sim.registry.get(next).unwrap();
        assert_eq!(handle.slot, old.slot);
        assert_ne!(handle.generation, old.generation);
        assert!(
            sim.entities
                .aim_axes
                .get(turret.slot)
                .unwrap()
                .tracking
                .is_none()
        );
        assert_eq!(sim.aim_facing(ids[0]), Some(28672));
        assert_eq!(sim.health(next), Some((100, 100)));
        assert_eq!(sim.counter(payment, counter), Some(2));
    }
}

#[test]
fn cooldown_turns_toward_a_moving_contact_without_acquiring_a_new_one() {
    // Leave the only row of the fixture open all the way past the pivot.
    let input = AIM
        .replace("Cooldown=3", "Cooldown=40")
        .replace("[Entity:Tower]", "[Entity:Tower]\nOccupiesCell=no")
        .replace("[Entity:Worker]", "[Entity:Worker]\nOccupiesCell=no")
        .replace(
            "[Entity:Victim]",
            "[Locomotor:Run]\nMode=Ground\nSpeedPerTick=1\n[Entity:Victim]\nLocomotor=Run",
        );
    let (mut sim, ids) = setup_at(&input, false, 6);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: engine_schema::CounterId(0),
        delta: 2,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.aim_facing(ids[0]), Some(32768));
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![ids[1]],
        target: CellCoord { x: 7, y: 0 },
        append: false,
    }])
    .unwrap();
    let mut angles = vec![];
    for _ in 0..12 {
        sim.step(&[]).unwrap();
        angles.push(sim.aim_facing(ids[0]).unwrap());
    }
    assert_eq!(
        sim.position(ids[1]).unwrap().cell_floor().x,
        7,
        "{angles:?} {:?} {:?}",
        sim.movement_diagnostics(),
        sim.movement_status(ids[1])
    );
    // One attack turn per frame (32/256), not the idle return rate (16/256).
    assert!(
        angles.windows(4).any(|a| a == [24576, 16384, 8192, 0]),
        "{angles:?}"
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

const STEERING: &str = "
[Locomotor:Track]
Mode=Ground
SpeedPerTick=0.25
TurnSpeed=0.03125
[Entity:Tower]
Locomotor=Track
Targeting.TrackBody=Fire
Abilities=Fire,Launcher
[Entity:Victim]
Vitality.MaxHP=100
[Entity:Worker]
[SearchArea:Range]
Radius=8
[Ability:Fire]
SearchArea=Range
TriggerMode=Auto
Cooldown=30
Effects=Eff_DealDamage(Target,20)
[Ability:Launcher]
SearchArea=Range
TriggerMode=Auto
Cooldown=30
CooldownKey=Fire
Effects=Eff_DealDamage(Target,20)
";

#[test]
fn tracking_is_bounded_by_the_mount_and_does_not_add_an_independent_axis() {
    for (ability, rotates) in [("Launcher", false), ("Fire", true)] {
        let input = STEERING.replace("TrackBody=Fire", &format!("TrackBody={ability}"));
        for ordered in [true, false] {
            let (mut sim, ids) = setup_at(&input, true, 6);
            let chassis = ids[0];
            let target = ids[1];
            let mut commands = vec![Command::SetAlliance {
                house: HouseId(1),
                alliance: 1,
            }];
            if ordered {
                commands.push(Command::Attack {
                    house: HouseId(0),
                    entities: vec![chassis],
                    target,
                });
            }
            sim.step(&commands).unwrap();
            assert_eq!(sim.health(target), Some((80, 100)));
            let at = sim.position(chassis);
            assert_eq!(sim.facing(chassis), Some(0));
            sim.step(&[]).unwrap();
            assert_eq!(sim.aim_facing(chassis), None);
            assert_eq!(
                sim.facing(chassis),
                Some(if rotates { 0u16.wrapping_sub(2048) } else { 0 }),
                "{ability} ordered={ordered}"
            );
            assert_eq!(sim.position(chassis), at);
            assert_eq!(sim.health(target), Some((80, 100)));
        }
    }
}

#[test]
fn invalid_tracking_rejected_instead_of_silent_fallback() {
    for bad in [
        "Targeting.TrackBody=Fire,Fire",
        "Targeting.TrackBody=Launcher",
        "Targeting.TrackBody=Fire\\nAim.TurnRate=1",
        "Targeting.TrackBody=unknown",
        "Targeting.Acquire=unknown",
    ] {
        let input = STEERING
            .replace("Targeting.TrackBody=Fire", bad)
            .replace("Abilities=Fire,Launcher", "Abilities=Fire");
        assert!(compile_ini("wrong.ini", &input).is_err(), "{bad}");
    }
    for bad in [
        STEERING.replace("TurnSpeed=0.03125", "TurnSpeed=0"),
        STEERING.replace("Locomotor=Track", ""),
        STEERING.replace("Abilities=Fire,Launcher", "Abilities=Launcher"),
        RULES.replace("Abilities=Fire", "Abilities=Fire\\nAttackMove.Pursue=yes"),
    ] {
        assert!(compile_ini("stationary.ini", &bad).is_err(), "{bad}");
    }
}
