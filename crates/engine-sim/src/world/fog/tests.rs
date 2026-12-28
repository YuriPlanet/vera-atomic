// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Command, HouseSetup, Position, TemplateId};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn observed_failed_frame_clears_transient_probe() {
    struct Observer;
    fn probe(_: crate::FogOperation, _: bool) {}
    impl crate::FrameObserver for Observer {
        fn fog_probe(&self) -> Option<fn(crate::FogOperation, bool)> {
            Some(probe)
        }
        fn transition(&mut self, _: crate::FramePhase, _: crate::FrameStats) {}
    }
    let mut sim = fixture("ShroudAndFog", 1);
    let spawn = Command::Spawn {
        template: TemplateId(0),
        house: HouseId(0),
        position: Position::at_cell_center(cell(1, 1)),
    };
    let invalid = Command::Despawn {
        entity: crate::EntityId::from_wire(99).unwrap(),
    };
    assert!(sim.step_observed(&[spawn, invalid], &mut Observer).is_err());
    assert!(sim.fog.as_ref().unwrap().probe.is_none());
}

fn fixture(mode: &str, houses: usize) -> Sim {
    let text = format!(
        "[FogOfWar]\nEnabled=yes\nMode={mode}\n[Entity:Scout]\nVision.Radius=1\nOccupiesCell=no\n"
    );
    let rules = compile_ini("fog.ini", &text).unwrap().rules;
    let cells = (0..9)
        .flat_map(|x| {
            (0..3).map(move |y| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    Sim::try_new_on_map(
        rules,
        (0..houses)
            .map(|i| HouseSetup {
                side: 0,
                alliance: i as u32,
            })
            .collect(),
        map,
    )
    .unwrap()
}
fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn spawn(sim: &mut Sim, template: u32, house: u32, at: CellCoord) -> crate::EntityId {
    sim.step(&[Command::Spawn {
        template: TemplateId(template),
        house: HouseId(house),
        position: Position::at_cell_center(at),
    }])
    .unwrap();
    sim.entities().last().unwrap()
}

#[test]
fn shroud_only_keeps_explored_cells_observable_until_recovered() {
    let mut sim = fixture("ShroudOnly", 32);
    let viewer = HouseId(31);
    let here = cell(4, 1);
    let scout = spawn(&mut sim, 0, viewer.0, here);
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    assert_eq!(sim.fog_at(viewer, here), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(HouseId(30), here), Some(FogCell::Unexplored));
    let rival = spawn(&mut sim, 0, 0, here);
    assert_eq!(sim.visible_to(viewer, rival, &mut 100), Ok(true));
    sim.step(&[Command::SetAlliance {
        house: HouseId(30),
        alliance: 31,
    }])
    .unwrap();
    assert_eq!(sim.visible_to(HouseId(30), rival, &mut 100), Ok(true));
    sim.step(&[Command::SetAlliance {
        house: HouseId(30),
        alliance: 30,
    }])
    .unwrap();
    assert_eq!(sim.visible_to(HouseId(30), rival, &mut 100), Ok(false));
    let shroud = FogOp {
        house_mask: 1 << 31,
        center: here,
        radius: 1,
        duration: 0,
        reveal: false,
        full_map: false,
    };
    let prepared = sim.fog_prepare(&[shroud], &mut 100).unwrap();
    sim.fog_commit(prepared);
    assert_eq!(sim.fog_at(viewer, here), Some(FogCell::Unexplored));
    assert_eq!(sim.visible_to(viewer, rival, &mut 100), Ok(false));
}

#[test]
fn sight_moves_transfers_despawns_and_preserves_exploration_per_house() {
    let mut sim = fixture("ShroudAndFog", 2);
    let id = spawn(&mut sim, 0, 0, cell(1, 1));
    assert_eq!(sim.fog_at(HouseId(0), cell(1, 1)), Some(FogCell::Visible));
    assert_eq!(
        sim.fog_at(HouseId(0), cell(2, 2)),
        Some(FogCell::Unexplored)
    );
    let slot = sim.registry.get(id).unwrap();
    let mut pose = sim.spatial_pose_slot(slot).unwrap();
    pose.position = Position::at_cell_center(cell(5, 1));
    sim.commit_spatial_pose(slot, pose);
    assert_eq!(sim.fog_at(HouseId(0), cell(1, 1)), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(0), cell(5, 1)), Some(FogCell::Visible));
    sim.commit_owner_change(slot, HouseId(1));
    assert_eq!(sim.fog_at(HouseId(0), cell(5, 1)), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(1), cell(5, 1)), Some(FogCell::Visible));
    sim.step(&[Command::Despawn { entity: id }]).unwrap();
    assert_eq!(sim.fog_at(HouseId(1), cell(5, 1)), Some(FogCell::Fog));
}

#[test]
fn alliance_sharing_and_split_do_not_copy_exploration() {
    let mut sim = fixture("ShroudAndFog", 2);
    spawn(&mut sim, 0, 0, cell(1, 1));
    assert_eq!(
        sim.fog_at(HouseId(1), cell(1, 1)),
        Some(FogCell::Unexplored)
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert_eq!(sim.fog_at(HouseId(1), cell(1, 1)), Some(FogCell::Visible));
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 1,
    }])
    .unwrap();
    assert_eq!(
        sim.fog_at(HouseId(1), cell(1, 1)),
        Some(FogCell::Unexplored)
    );
}

#[test]
fn timed_reveal_shroud_and_budget_are_atomic_and_hash_covered() {
    let mut sim = fixture("ShroudAndFog", 2);
    let center = cell(4, 1);
    let reveal = FogOp {
        house_mask: 1,
        center,
        radius: 1,
        duration: 2,
        reveal: true,
        full_map: false,
    };
    let initial = sim.state_hash();
    let mut budget = 0;
    assert!(sim.fog_prepare(&[reveal], &mut budget).is_err());
    assert_eq!(initial, sim.state_hash());
    let mut budget = 100;
    let batch = sim.fog_prepare(&[reveal], &mut budget).unwrap();
    sim.fog_commit(batch);
    assert_eq!(sim.fog_at(HouseId(0), center), Some(FogCell::Visible));
    assert_ne!(sim.state_hash(), initial);
    let shroud = FogOp {
        reveal: false,
        full_map: false,
        duration: 0,
        ..reveal
    };
    let batch = sim.fog_prepare(&[shroud], &mut budget).unwrap();
    sim.fog_commit(batch);
    assert_eq!(sim.fog_at(HouseId(0), center), Some(FogCell::Visible));
    sim.step(&[]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), center), Some(FogCell::Visible));
    sim.step(&[]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), center), Some(FogCell::Unexplored));
}

#[test]
fn timed_expiry_budget_rejects_entire_batch_without_mutation() {
    let mut sim = fixture("ShroudAndFog", 32);
    let op = FogOp {
        house_mask: u32::MAX,
        center: cell(4, 1),
        radius: 64,
        duration: 3,
        reveal: true,
        full_map: false,
    };
    let before = sim.state_hash();
    let mut budget = usize::MAX;
    assert!(sim.fog_prepare(&[op], &mut budget).is_err());
    assert_eq!(budget, usize::MAX);
    assert_eq!(sim.state_hash(), before);
    let smaller = FogOp {
        house_mask: 1,
        ..op
    };
    let prepared = sim.fog_prepare(&[smaller], &mut budget).unwrap();
    sim.fog_commit(prepared);
    let used = sim.fog.as_ref().unwrap().expiry_work;
    assert_eq!(used, 129 * 129);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.fog.as_ref().unwrap().expiry_work, 0);
}

#[test]
fn thirty_two_house_large_shroud_is_charged_once_per_cell() {
    let mut sim = fixture("FogOnly", 32);
    let op = FogOp {
        house_mask: u32::MAX,
        center: cell(4, 1),
        radius: 64,
        duration: 0,
        reveal: false,
        full_map: false,
    };
    let mut budget = 65_536;
    let prepared = sim.fog_prepare(&[op], &mut budget).unwrap();
    assert_eq!(budget, 65_536 - 129 * 129);
    sim.fog_commit(prepared);
    assert_eq!(
        sim.fog_at(HouseId(31), cell(4, 1)),
        Some(FogCell::Unexplored)
    );
}

#[test]
fn neighboring_sight_moves_update_only_the_cached_disk_difference() {
    let base = fixture("ShroudAndFog", 1);
    let bounds = base.fog.as_ref().unwrap().bounds;
    for radius in 1..=8 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let old = cell(1, 1);
                let new = cell(1 + dx, 1 + dy);
                let mut shifted = FogState::new(bounds, 1, FogMode::ShroudAndFog).unwrap();
                let mut expected = FogState::new(bounds, 1, FogMode::ShroudAndFog).unwrap();
                shifted.change(0, old, radius, 1, true);
                shifted.move_sight(0, old, new, radius);
                expected.change(0, new, radius, 1, true);
                assert_eq!(
                    shifted.visible, expected.visible,
                    "radius {radius}, delta {dx},{dy}"
                );
                assert_eq!(shifted.counts, expected.counts);
            }
        }
    }
}

#[test]
fn overlapping_timers_and_shroud_do_not_hide_active_physical_sight() {
    let mut sim = fixture("ShroudAndFog", 1);
    let at = cell(3, 1);
    let id = spawn(&mut sim, 0, 0, at);
    let reveal = FogOp {
        house_mask: 1,
        center: at,
        radius: 0,
        duration: 2,
        reveal: true,
        full_map: false,
    };
    let later = FogOp {
        duration: 4,
        ..reveal
    };
    let shroud = FogOp {
        reveal: false,
        full_map: false,
        duration: 0,
        ..reveal
    };
    let mut budget = 100;
    let prepared = sim.fog_prepare(&[reveal, later], &mut budget).unwrap();
    sim.fog_commit(prepared);
    let prepared = sim.fog_prepare(&[shroud], &mut budget).unwrap();
    sim.fog_commit(prepared);
    assert_eq!(sim.fog_at(HouseId(0), at), Some(FogCell::Visible));
    sim.step(&[Command::Despawn { entity: id }]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), at), Some(FogCell::Visible));
    sim.step(&[]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), at), Some(FogCell::Visible));
    sim.step(&[]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), at), Some(FogCell::Visible));
    sim.step(&[]).unwrap();
    assert_eq!(sim.fog_at(HouseId(0), at), Some(FogCell::Unexplored));
}

#[test]
fn fog_only_and_thirty_two_houses_keep_visibility_independent() {
    let mut sim = fixture("FogOnly", 32);
    assert_eq!(sim.fog_at(HouseId(31), cell(4, 1)), Some(FogCell::Fog));
    spawn(&mut sim, 0, 31, cell(4, 1));
    assert_eq!(sim.fog_at(HouseId(31), cell(4, 1)), Some(FogCell::Visible));
    assert_eq!(sim.fog_at(HouseId(30), cell(4, 1)), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(32), cell(4, 1)), None);
}

#[test]
fn enabled_fog_requires_map_disabled_fog_allocates_nothing() {
    let enabled = compile_ini(
        "fog",
        "[FogOfWar]\nEnabled=yes\n[Entity:Scout]\nVision.Radius=1\n",
    )
    .unwrap()
    .rules;
    let issue = Sim::try_new(enabled, 1).err().expect("fog requires map");
    assert!(
        issue
            .unsupported_operations
            .contains(&crate::RuntimeUnsupported::FogOfWar)
    );
    let disabled = compile_ini("plain", "[Entity:Scout]\nVision.Radius=1\n")
        .unwrap()
        .rules;
    let mut sim = Sim::try_new(disabled, 1).unwrap();
    assert!(sim.fog.is_none());
    assert_eq!(sim.fog_mode(), None);
    let mut budget = 0;
    let op = FogOp {
        house_mask: 1,
        center: cell(0, 0),
        radius: 64,
        duration: 1,
        reveal: true,
        full_map: false,
    };
    let prepared = sim.fog_prepare(&[op], &mut budget).unwrap();
    sim.fog_commit(prepared);
    assert_eq!(budget, 0);
    assert!(sim.fog.is_none());
}

#[test]
fn fog_precedes_cloak_detection_for_enemy_targets() {
    let text = "[FogOfWar]\nEnabled=yes\n[Tag:Cloaked]\n[Tag:Detector]\n[Entity:Scout]\nVision.Radius=1\nOccupiesCell=no\n[Entity:Enemy]\nTags=Cloaked\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\nOccupiesCell=no\n[Entity:Sensor]\nTags=Detector\nVisibility.DetectorArea=Detection\nOccupiesCell=no\n[SearchArea:Detection]\nRadius=8\n";
    let compiled = compile_ini("fog", text).unwrap();
    let id = |name| compiled.symbols.template(name).unwrap();
    let (scout, enemy, sensor) = (id("Scout"), id("Enemy"), id("Sensor"));
    let map = Arc::new(
        StaticMap::from_cells(
            (0..9)
                .flat_map(|x| {
                    (0..3).map(move |y| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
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
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: scout,
            house: HouseId(0),
            position: Position::at_cell_center(cell(0, 1)),
        },
        Command::Spawn {
            template: enemy,
            house: HouseId(1),
            position: Position::at_cell_center(cell(4, 1)),
        },
        Command::Spawn {
            template: sensor,
            house: HouseId(0),
            position: Position::at_cell_center(cell(4, 1)),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (scout, enemy, sensor) = (ids[0], ids[1], ids[2]);
    assert!(
        !sim.visible_to(HouseId(0), enemy, &mut 10_000).unwrap(),
        "detector cannot bypass fog"
    );
    let slot = sim.registry.get(scout).unwrap();
    let mut pose = sim.spatial_pose_slot(slot).unwrap();
    pose.position = Position::at_cell_center(cell(3, 1));
    sim.commit_spatial_pose(slot, pose);
    assert!(
        sim.visible_to(HouseId(0), enemy, &mut 10_000).unwrap(),
        "sight and detection reveal the target"
    );
    sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
    assert!(
        !sim.visible_to(HouseId(0), enemy, &mut 10_000).unwrap(),
        "sight alone does not reveal cloak"
    );
}

#[test]
fn container_and_attachment_spatial_transitions_update_sight() {
    use crate::topology::TopologyOp;
    let text = "[FogOfWar]\nEnabled=yes\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1.5625\n[Entity:Host]\nContainer.Capacity=1\nLocomotor=Track\n[Entity:Child]\nVision.Radius=1\nLocomotor=Track\nAttachment.Offset=Offset3(1,0,0)\n";
    let compiled = compile_ini("fog", text).unwrap();
    let (host, child) = (
        compiled.symbols.template("Host").unwrap(),
        compiled.symbols.template("Child").unwrap(),
    );
    let map = Arc::new(
        StaticMap::from_cells(
            (0..9)
                .flat_map(|x| {
                    (0..3).map(move |y| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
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
    sim.step(&[
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: Position::at_cell_center(cell(5, 1)),
        },
        Command::Spawn {
            template: child,
            house: HouseId(0),
            position: Position::at_cell_center(cell(1, 1)),
        },
    ])
    .unwrap();
    let handles: Vec<_> = sim.slot_handles().collect();
    let (host, child) = (handles[0], handles[1]);
    assert_eq!(sim.fog_at(HouseId(0), cell(1, 1)), Some(FogCell::Visible));
    let prepared = sim
        .prepare_topology(&[TopologyOp::Attach {
            entity: child,
            host,
        }])
        .unwrap();
    sim.commit_topology(prepared);
    assert_eq!(sim.fog_at(HouseId(0), cell(1, 1)), Some(FogCell::Fog));
    assert_eq!(sim.fog_at(HouseId(0), cell(6, 1)), Some(FogCell::Visible));
    let prepared = sim
        .prepare_topology(&[TopologyOp::Detach {
            entity: child,
            stay: false,
        }])
        .unwrap();
    sim.commit_topology(prepared);
    let prepared = sim
        .prepare_topology(&[TopologyOp::Enter {
            entity: child,
            host,
        }])
        .unwrap();
    sim.commit_topology(prepared);
    assert_eq!(sim.fog_at(HouseId(0), cell(6, 1)), Some(FogCell::Fog));
    let prepared = sim
        .prepare_topology(&[TopologyOp::Exit {
            entity: child,
            stay: false,
        }])
        .unwrap();
    sim.commit_topology(prepared);
    let pose = sim.spatial_pose_slot(child).unwrap();
    assert_eq!(
        sim.fog_at(HouseId(0), pose.position.cell_floor()),
        Some(FogCell::Visible)
    );
}
