// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C2: HIND ten-seat hold and independent single-vehicle sling.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, FogCell, HouseId, HouseSetup, InitialScene, Position, Sim,
};

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

fn scenario_with_blocked(blocked: &[CellCoord]) -> (Sim, engine_schema::Symbols) {
    scenario_with_fog(blocked, None)
}

fn scenario_with_fog(
    blocked: &[CellCoord],
    fog_mode: Option<engine_schema::FogMode>,
) -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| {
                let at = CellCoord { x, y };
                (
                    at,
                    TerrainCell {
                        blocked: blocked.contains(&at),
                        ..terrain
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        map,
        &InitialScene {
            fog_mode,
            ..InitialScene::default()
        },
        &[],
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: center(at),
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn has_cast(sim: &Sim, caster: EntityId, ability: AbilityId) -> bool {
    sim.cast_sessions(caster)
        .iter()
        .any(|session| session.ability == ability)
}

fn request_targeted(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    target: EntityId,
) -> bool {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let Some(cast) = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|session| session.ability == ability)
        .map(|session| session.id)
    else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    true
}

fn load(sim: &mut Sim, house: HouseId, host: EntityId, passenger: EntityId) -> bool {
    if sim.position(passenger).is_none() {
        return true;
    }
    let Some(ability) = sim.context_cast(house, passenger, host) else {
        return false;
    };
    if !request_targeted(sim, house, passenger, ability, host) {
        return false;
    }
    for _ in 0..90 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_none() {
            return true;
        }
    }
    false
}

fn pick_up_sling(sim: &mut Sim, house: HouseId, hind: EntityId, vehicle: EntityId) -> bool {
    let Some(ability) = sim.context_cast(house, hind, vehicle) else {
        return false;
    };
    if !request_targeted(sim, house, hind, ability, vehicle) {
        return false;
    }
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(vehicle).is_some()
            && sim.spatial_pose(vehicle) == sim.spatial_pose(hind)
            && sim.cast_sessions(hind).is_empty()
        {
            return true;
        }
    }
    false
}

fn slung(sim: &Sim, hind: EntityId, vehicle: EntityId) -> bool {
    sim.spatial_pose(vehicle).is_some() && sim.spatial_pose(vehicle) == sim.spatial_pose(hind)
}

fn wait_landed(sim: &mut Sim, entity: EntityId, at: CellCoord, frames: usize) -> bool {
    for _ in 0..frames {
        sim.step(&[]).unwrap();
        if sim
            .spatial_pose(entity)
            .is_some_and(|pose| pose.position.cell_floor() == at && pose.z.to_bits() == 0)
        {
            return true;
        }
    }
    false
}

fn ring(center: CellCoord, skip: &[CellCoord]) -> Vec<CellCoord> {
    let mut cells = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let cell = CellCoord {
                x: center.x + dx,
                y: center.y + dy,
            };
            if !skip.contains(&cell) {
                cells.push(cell);
            }
        }
    }
    cells
}

#[test]
fn hind_full_hold_slings_vehicle_and_carries_it_through_takeoff_and_landing() {
    let (mut sim, symbols) = scenario_with_fog(&[], Some(engine_schema::FogMode::ShroudAndFog));
    let house = HouseId(0);
    let hind_t = symbols.template("HIND").unwrap();
    let gi_t = symbols.template("E1").unwrap();
    let fv_t = symbols.template("FV").unwrap();
    let hind_at = CellCoord { x: 4, y: 16 };
    let hind = spawn(&mut sim, hind_t, 0, hind_at);
    let mut gi = Vec::new();
    for at in [
        CellCoord { x: 3, y: 15 },
        CellCoord { x: 4, y: 15 },
        CellCoord { x: 5, y: 15 },
        CellCoord { x: 3, y: 16 },
        CellCoord { x: 5, y: 16 },
        CellCoord { x: 3, y: 17 },
        CellCoord { x: 4, y: 17 },
        CellCoord { x: 5, y: 17 },
        CellCoord { x: 2, y: 16 },
        CellCoord { x: 6, y: 16 },
    ] {
        gi.push(spawn(&mut sim, gi_t, 0, at));
    }
    for &passenger in &gi {
        assert!(
            load(&mut sim, house, hind, passenger),
            "GI should board HIND: {:?}",
            sim.ability_diagnostics()
        );
    }
    assert_eq!(sim.container_templates(hind).count(), 10);

    let fv = spawn(&mut sim, fv_t, 0, CellCoord { x: 10, y: 16 });
    sim.step(&[Command::Move {
        house,
        entities: vec![fv],
        target: CellCoord { x: 10, y: 13 },
        append: false,
    }])
    .unwrap();
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        if sim
            .position(fv)
            .is_some_and(|p| p.cell_floor() == CellCoord { x: 10, y: 13 })
        {
            break;
        }
    }
    let fv_facing = sim.facing(fv).unwrap();
    assert!(
        pick_up_sling(&mut sim, house, hind, fv),
        "HIND should fly over and sling FV: {:?}",
        sim.ability_diagnostics()
    );
    assert!(slung(&sim, hind, fv));
    assert_eq!(
        sim.position(fv).unwrap().cell_floor(),
        sim.position(hind).unwrap().cell_floor()
    );
    assert_eq!(sim.facing(fv), sim.facing(hind));
    assert_eq!(
        sim.container_templates(hind).count(),
        10,
        "sling must not consume the ten-seat hold"
    );
    let old_cell = CellCoord { x: 10, y: 13 };
    let marker = spawn(&mut sim, gi_t, 0, old_cell);
    assert_eq!(sim.position(marker).unwrap().cell_floor(), old_cell);
    sim.step(&[Command::Despawn { entity: marker }]).unwrap();

    // A completed sling survives a new order; the carrier and cargo fly together.
    let target = CellCoord { x: 24, y: 24 };
    sim.step(&[Command::Move {
        house,
        entities: vec![hind],
        target,
        append: false,
    }])
    .unwrap();
    let mut airborne = false;
    let mut old_ground_cleared = false;
    let mut samples = 0;
    for _ in 0..400 {
        sim.step(&[]).unwrap();
        samples += 1;
        assert!(slung(&sim, hind, fv), "slung pose must follow host");
        assert_eq!(sim.facing(fv), sim.facing(hind));
        let pose = sim.spatial_pose(hind).unwrap();
        if pose.z.to_bits() > 0 {
            airborne = true;
            old_ground_cleared = sim
                .fog_at(house, CellCoord { x: 10, y: 13 })
                .is_some_and(|cell| cell != FogCell::Visible);
        }
        if pose.position.cell_floor() == target && pose.z.to_bits() == 0 {
            break;
        }
    }
    assert!(
        airborne,
        "loaded HIND must take off: {:?}",
        sim.diagnostics()
    );
    assert!(samples > 1);
    assert_eq!(sim.container_templates(hind).count(), 10);

    // A new Move on the slung vehicle itself cannot steer it independently.
    sim.step(&[Command::Move {
        house,
        entities: vec![fv],
        target: CellCoord { x: 2, y: 2 },
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        assert!(slung(&sim, hind, fv), "slung FV must not move on its own");
    }

    // Detach order on open ground: the car leaves first, infantry leaves later.
    // Seven free neighboring cells each provide up to three infantry slots.
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: symbols.ability("Ability_ExitCarrier").unwrap(),
    }])
    .unwrap();
    assert!(
        !slung(&sim, hind, fv),
        "Ability_ExitCarrier detaches the slung car first"
    );
    assert_eq!(sim.container_templates(hind).count(), 10);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.container_templates(hind).count(),
        0,
        "seven free neighbour cells hold three subcell slots each, so all ten exit"
    );
    assert_eq!(
        sim.facing(fv),
        Some(fv_facing),
        "detach restores the vehicle's own facing"
    );
    assert!(
        old_ground_cleared,
        "old vehicle ground sight must not linger"
    );
}

#[test]
fn hind_unload_entries_are_independent_and_combined_self_order_detaches_first() {
    let (mut sim, symbols) = scenario_with_blocked(&[]);
    let house = HouseId(0);
    let hind_t = symbols.template("HIND").unwrap();
    let gi_t = symbols.template("E1").unwrap();
    let fv_t = symbols.template("FV").unwrap();
    let hind = spawn(&mut sim, hind_t, 0, CellCoord { x: 10, y: 10 });
    let gi = spawn(&mut sim, gi_t, 0, CellCoord { x: 9, y: 10 });
    let fv = spawn(&mut sim, fv_t, 0, CellCoord { x: 11, y: 10 });
    assert!(pick_up_sling(&mut sim, house, hind, fv));
    assert!(slung(&sim, hind, fv));
    assert!(
        load(&mut sim, house, hind, gi),
        "cabin boarding remains available after slinging a vehicle"
    );
    let exit_carrier = symbols.ability("Ability_ExitCarrier").unwrap();
    let exit_sling = symbols.ability("Ability_ExitSling").unwrap();
    let exit_passengers = symbols.ability("Ability_ExitPassengers").unwrap();

    // Separate passenger exit keeps the slung vehicle.
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: exit_passengers,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.container_templates(hind).count(), 0);
    assert!(
        slung(&sim, hind, fv),
        "Ability_ExitPassengers must not release sling"
    );

    // Reload infantry, then use the separate sling release.
    let second = spawn(&mut sim, gi_t, 0, CellCoord { x: 9, y: 10 });
    assert!(load(&mut sim, house, hind, second));
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: exit_sling,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert!(
        !slung(&sim, hind, fv),
        "Ability_ExitSling must detach the car"
    );
    assert_eq!(
        sim.container_templates(hind).count(),
        1,
        "Ability_ExitSling must keep cabin passengers"
    );

    // Pick it up again, then the combined self order detaches the car before
    // the delayed passenger exits.
    assert!(pick_up_sling(&mut sim, house, hind, fv));
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: exit_carrier,
    }])
    .unwrap();
    assert!(!slung(&sim, hind, fv));
    assert_eq!(
        sim.container_templates(hind).count(),
        1,
        "passenger exit is delayed until after the car detaches"
    );
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.container_templates(hind).count(), 0);
    let released = sim.position(fv).unwrap().cell_floor();
    sim.step(&[Command::Move {
        house,
        entities: vec![fv],
        target: CellCoord { x: 1, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..90 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(sim.position(fv).unwrap().cell_floor(), released);
}

#[test]
fn hind_blocked_ground_preserves_both_loads_and_limited_space_keeps_excess_crew() {
    let hind_at = CellCoord { x: 10, y: 10 };
    let free_cell = CellCoord { x: 11, y: 10 };
    let extra_free = CellCoord { x: 11, y: 11 };
    let blocked = ring(hind_at, &[free_cell, extra_free]);
    let (mut sim, symbols) = scenario_with_blocked(&blocked);
    let house = HouseId(0);
    let hind_t = symbols.template("HIND").unwrap();
    let gi_t = symbols.template("E1").unwrap();
    let bfrt_t = symbols.template("BFRT").unwrap();
    let hind = spawn(&mut sim, hind_t, 0, hind_at);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    let mut crew_ids = Vec::new();
    for _ in 0..4 {
        let crew = spawn(&mut sim, gi_t, 0, free_cell);
        assert!(load(&mut sim, house, hind, crew));
        crew_ids.push(crew);
    }
    let bfrt = spawn(&mut sim, bfrt_t, 0, free_cell);
    let bfrt_crew = spawn(&mut sim, gi_t, 0, extra_free);
    assert!(
        load(&mut sim, house, bfrt, bfrt_crew),
        "BFRT should load its own passenger: {:?}",
        sim.ability_diagnostics()
    );
    assert_eq!(sim.container_templates(bfrt).count(), 1);
    assert!(pick_up_sling(&mut sim, house, hind, bfrt));
    assert!(slung(&sim, hind, bfrt));
    assert_eq!(sim.container_templates(hind).count(), 4);

    // Two neighbour cells are free after pickup: one takes the car, and the
    // remaining cell's three subcells release three HIND passengers. One stays
    // in the hold, and the BFRT's own passenger remains inside the BFRT.
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: symbols.ability("Ability_ExitCarrier").unwrap(),
    }])
    .unwrap();
    assert!(!slung(&sim, hind, bfrt));
    let parked = sim.spatial_pose(bfrt).unwrap();
    assert_eq!(sim.container_templates(hind).count(), 4);
    sim.step(&[]).unwrap();
    let remaining = crew_ids
        .iter()
        .copied()
        .filter(|id| sim.position(*id).is_none())
        .collect::<Vec<_>>();
    assert_eq!(remaining.len(), 1);
    for _ in 0..9 {
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.spatial_pose(bfrt),
            Some(parked),
            "a blocked passenger cannot repeat detachment"
        );
        assert_eq!(sim.position(remaining[0]), None);
    }
    assert!(!slung(&sim, hind, bfrt));
    assert_eq!(sim.container_templates(hind).count(), 1);
    assert_eq!(sim.container_templates(bfrt).count(), 1);
    assert!(crew_ids.iter().any(|id| sim.position(*id).is_some()));

    let exited = crew_ids
        .iter()
        .copied()
        .find(|id| sim.position(*id).is_some())
        .unwrap();
    sim.step(&[Command::Despawn { entity: exited }]).unwrap();
    assert_eq!(
        sim.position(remaining[0]),
        None,
        "freeing a cell cannot revive a consumed order"
    );
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: symbols.ability("Ability_ExitCarrier").unwrap(),
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert!(sim.position(remaining[0]).is_some());
    assert_eq!(sim.container_templates(hind).count(), 0);
    assert_eq!(sim.spatial_pose(bfrt), Some(parked));

    // With no free neighbour at all, neither the car nor the cabin unloads.
    let stranded = CellCoord { x: 20, y: 20 };
    let (mut sim, symbols) = scenario_with_blocked(&ring(stranded, &[]));
    let hind = spawn(&mut sim, hind_t, 0, hind_at);
    let crew = spawn(&mut sim, gi_t, 0, free_cell);
    assert!(load(&mut sim, house, hind, crew));
    let bfrt = spawn(&mut sim, bfrt_t, 0, free_cell);
    let inner = spawn(&mut sim, gi_t, 0, extra_free);
    assert!(load(&mut sim, house, bfrt, inner));
    assert!(pick_up_sling(&mut sim, house, hind, bfrt));
    sim.step(&[Command::Move {
        house,
        entities: vec![hind],
        target: stranded,
        append: false,
    }])
    .unwrap();
    assert!(
        wait_landed(&mut sim, hind, stranded, 400),
        "HIND should land on its own clear centre cell: {:?}",
        sim.diagnostics()
    );
    assert!(slung(&sim, hind, bfrt));
    assert_eq!(sim.container_templates(hind).count(), 1);
    assert_eq!(sim.container_templates(bfrt).count(), 1);
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: symbols.ability("Ability_ExitCarrier").unwrap(),
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert!(
        slung(&sim, hind, bfrt),
        "blocked ground keeps the slung car attached"
    );
    assert_eq!(sim.container_templates(hind).count(), 1);
    assert_eq!(sim.container_templates(bfrt).count(), 1);
}

#[test]
fn hind_sling_rejects_ineligible_target_and_blocks_slung_vehicle_control() {
    let (mut sim, symbols) = scenario_with_blocked(&[]);
    let house = HouseId(0);
    let h0 = symbols.template("HIND").unwrap();
    let gi_t = symbols.template("E1").unwrap();
    let fv_t = symbols.template("FV").unwrap();
    let bfrt_t = symbols.template("BFRT").unwrap();
    let hind = spawn(&mut sim, h0, 0, CellCoord { x: 10, y: 10 });
    let gi = spawn(&mut sim, gi_t, 0, CellCoord { x: 9, y: 10 });
    assert!(
        sim.context_cast(house, hind, gi).is_none(),
        "infantry are not eligible for the external sling"
    );
    let fv = spawn(&mut sim, fv_t, 0, CellCoord { x: 9, y: 11 });
    let bfrt = spawn(&mut sim, bfrt_t, 0, CellCoord { x: 11, y: 11 });
    let bfrt_crew = spawn(&mut sim, gi_t, 0, CellCoord { x: 11, y: 12 });
    assert!(load(&mut sim, house, bfrt, bfrt_crew));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(
        pick_up_sling(&mut sim, house, hind, fv),
        "HIND should pick up adjacent FV: {:?}",
        sim.ability_diagnostics()
    );
    assert!(slung(&sim, hind, fv));
    let hind_cell = sim.position(hind).unwrap().cell_floor();
    let enemy = spawn(
        &mut sim,
        bfrt_t,
        1,
        CellCoord {
            x: hind_cell.x + 2,
            y: hind_cell.y,
        },
    );
    assert!(
        sim.context_cast(house, hind, enemy).is_none(),
        "enemy vehicles are not eligible for the external sling"
    );
    sim.step(&[Command::Despawn { entity: enemy }]).unwrap();
    assert!(
        sim.context_cast(house, hind, bfrt).is_none(),
        "full sling must reject a second vehicle"
    );
    let pickup = symbols.ability("Ability_PickUpSling").unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: hind.into(),
        ability: pickup,
    }])
    .unwrap();
    assert!(!has_cast(&sim, hind, pickup));
    assert!(slung(&sim, hind, fv));
    assert_ne!(sim.spatial_pose(bfrt), sim.spatial_pose(hind));

    // A slung vehicle has no move order or active ability of its own.
    sim.step(&[Command::Move {
        house,
        entities: vec![fv],
        target: CellCoord { x: 2, y: 2 },
        append: false,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert!(slung(&sim, hind, fv));
    }
    let exit_carrier = symbols.ability("Ability_ExitCarrier").unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: fv.into(),
        ability: exit_carrier,
    }])
    .unwrap();
    assert!(!has_cast(&sim, fv, exit_carrier));
    assert!(slung(&sim, hind, fv));
}
