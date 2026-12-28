// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::FogMode;
use engine_sim::FogCell;

const FAR: CellCoord = CellCoord { x: 40, y: 36 };
const HOME: CellCoord = CellCoord { x: 11, y: 11 };

#[derive(Clone, Copy, Debug)]
enum Exit {
    Sell,
    Destroy,
    Capture,
}

fn capture(sim: &mut Sim, s: &Symbols, target: EntityId) {
    sim.step(&[spawn(s, AGENT, "ENGINEER", 19, 15)]).unwrap();
    let engineer = sim
        .entities()
        .find(|&id| sim.template(id) == s.template("ENGINEER"))
        .unwrap();
    assert_eq!(
        sim.context_cast(AGENT, engineer, target),
        s.ability("Engineer_Capture")
    );
    sim.step(&[issue(s, engineer, "Engineer_Capture")]).unwrap();
    sim.step(&[Command::SelectAbilityTarget {
        house: AGENT,
        caster: engineer.into(),
        cast: sim.cast_sessions(engineer)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    for _ in 0..240 {
        if !sim.is_alive(engineer) {
            break;
        }
        tick(sim, 1);
    }
    assert_eq!(sim.owner(target), Some(AGENT), "{:?}", sim.diagnostics());
}

#[test]
fn last_satellite_rebuilds_shroud_from_physical_sight_for_the_former_owner() {
    for mode in [None, Some(FogMode::ShroudAndFog)] {
        for exit in [Exit::Sell, Exit::Destroy, Exit::Capture] {
            let mut hashes = vec![];
            for input in inputs() {
                let (mut sim, s) = setup_with_fog(input, mode);
                let first = site(&mut sim, &s, "GASPYSAT", 15, 10);
                let last = site(&mut sim, &s, "GASPYSAT", 15, 15);
                tick(&mut sim, 30);
                assert_eq!(sim.fog_at(PLAYER, FAR), Some(FogCell::Visible));
                request(&mut sim, &s, first, "Structure_Sell");
                assert!(!sim.is_alive(first));
                assert_eq!(sim.fog_at(PLAYER, FAR), Some(FogCell::Visible));
                assert_eq!(sim.fog_at(AGENT, FAR), Some(FogCell::Unexplored));
                match exit {
                    Exit::Destroy => {
                        sim.step(&[Command::Despawn { entity: last }]).unwrap();
                    }
                    Exit::Sell => request(&mut sim, &s, last, "Structure_Sell"),
                    Exit::Capture => capture(&mut sim, &s, last),
                }
                assert_eq!(
                    sim.fog_at(PLAYER, FAR),
                    Some(FogCell::Unexplored),
                    "{mode:?} {exit:?}"
                );
                assert_eq!(sim.fog_at(PLAYER, HOME), Some(FogCell::Visible));
                hashes.push(sim.state_hash());
            }
            assert!(hashes.windows(2).all(|h| h[0] == h[1]));
        }
    }
}

#[test]
fn temporary_power_loss_preserves_memory_and_radar_infiltration_clears_only_when_offline() {
    for mode in [None, Some(FogMode::ShroudAndFog)] {
        let memory = if mode.is_some() {
            FogCell::Fog
        } else {
            FogCell::Visible
        };
        for input in inputs() {
            let (mut sim, s) = setup_with_fog(input, mode);
            let radar = site(&mut sim, &s, "NARADR", 15, 10);
            let satellite = site(&mut sim, &s, "GASPYSAT", 15, 15);
            tick(&mut sim, 30);
            infiltrate(&mut sim, &s, radar, 19, 10);
            let supply = s.counter("Power_Supply").unwrap();
            for (delta, expected) in [(-600, memory), (600, FogCell::Visible)] {
                sim.step(&[Command::AddCounter {
                    target: ScopeTarget::House(PLAYER),
                    counter: supply,
                    delta,
                }])
                .unwrap();
                tick(&mut sim, 30);
                assert_eq!(sim.fog_at(PLAYER, FAR), Some(expected), "{mode:?} {delta}");
                assert_eq!(sim.fog_at(PLAYER, HOME), Some(FogCell::Visible));
            }
            request(&mut sim, &s, satellite, "Structure_TogglePower");
            tick(&mut sim, 30);
            assert_eq!(sim.fog_at(PLAYER, FAR), Some(memory));
            infiltrate(&mut sim, &s, radar, 19, 10);
            assert_eq!(sim.fog_at(PLAYER, FAR), Some(FogCell::Unexplored));
            assert_eq!(sim.fog_at(PLAYER, HOME), Some(FogCell::Visible));
            request(&mut sim, &s, satellite, "Structure_TogglePower");
            tick(&mut sim, 30);
            assert_eq!(sim.fog_at(PLAYER, FAR), Some(FogCell::Visible));
            assert_eq!(sim.fog_at(AGENT, FAR), Some(FogCell::Unexplored));
        }
    }
}
