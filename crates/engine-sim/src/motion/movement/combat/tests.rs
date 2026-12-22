// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

#[test]
fn fog_visibility_budget_defers_pursuit_without_losing_attack_order() {
    let text = "[FogOfWar]\nEnabled=yes\n[Tag:Hidden]\n[Tag:Detector]\n\
[Entity:Shooter]\nLocomotor=Walk\nAbilities=Fire\n\
[Entity:Sensor]\nVision.Radius=2\nTags=Detector\nVisibility.DetectorArea=Detection\n\
[Entity:Victim]\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1.5625\n[SearchArea:Detection]\nRadius=2\n\
[SearchArea:Range]\nRadius=4\n\
[Ability:Fire]\nTriggerMode=Auto\nSearchArea=Range\nCooldown=30\nEffects=Eff_DealDamage(Target,1)\n";
    let compiled = compile_ini("fog-pursuit-budget.ini", text).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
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
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y: 0 }),
    };
    sim.step(&[
        spawn("Shooter", 0, 0),
        spawn("Sensor", 0, 1),
        spawn("Victim", 1, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let shooter = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[2]).unwrap();
    sim.issue_force_attack(HouseId(0), &[shooter], crate::AbilityTarget::Entity(ids[2]));
    let order = sim
        .force_attack_target(shooter)
        .expect("visible order accepted");
    let mut budget = 0;
    assert_eq!(
        sim.ordered_attack_target_valid(shooter, order, &mut budget),
        Err(())
    );
    sim.update_force_movement(shooter, &mut budget);
    assert!(
        matches!(sim.force_attack_target(shooter), Some(crate::weapons::ForceTarget::Entity(entity)) if entity == target)
    );
    assert!(
        sim.movement
            .diagnostics
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::CombatBudget)
    );
    let mut budget = 1_000;
    assert_eq!(
        sim.ordered_attack_target_valid(shooter, order, &mut budget),
        Ok(true)
    );
}

#[test]
fn attack_move_requires_a_searching_ability_even_when_other_abilities_are_mounted() {
    let ini = "[Counter:C]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.78125\n\
[SearchArea:Range]\nRadius=3\n\
[Ability:Utility]\nTriggerMode=Active\nEffects=Eff_AddCounter(Global,C,1)\n\
[Ability:Gun]\nTriggerMode=Auto\nSearchArea=Range\nEffects=Eff_DealDamage(Target,1)\n\
[Entity:Unarmed]\nLocomotor=Walk\nAbilities=Utility\n\
[Entity:Armed]\nLocomotor=Walk\nAbilities=Utility,Gun\n";
    let compiled = compile_ini("attack-move-abilities.ini", ini).unwrap();
    for (template, expected) in [
        ("Unarmed", OrderKind::Move),
        ("Armed", OrderKind::AttackMove),
    ] {
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template(template).unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::AttackMove {
            house: HouseId(0),
            entities: vec![entity],
            target: CellCoord { x: 6, y: 0 },
            append: false,
        }])
        .unwrap();
        let slot = sim.registry.get(entity).unwrap();
        assert!(
            sim.movement
                .units
                .get(slot.slot)
                .unwrap()
                .orders
                .front()
                .unwrap()
                .kind
                == expected
        );
    }
}

#[test]
fn pursuit_candidates_and_retry_cache_use_effective_terrain_capability() {
    let ini = "\
[Locomotor:G]\nMode=Ground\nSpeedPerTick=0.78125\nSpeedByLand=Road(0)\n\
[Locomotor:A]\nMode=Ground\nSpeedPerTick=0.78125\nSurfaces=Ground|Water\n\
[Locomotor:W]\nMode=Ground\nSpeedPerTick=0.78125\nSurfaces=Water\n\
[Status:UseWater]\nOverrideLocomotor=W\n\
[Status:UseGround]\nOverrideLocomotor=G\n\
[Event:WaterOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater)\n\
[Event:ConflictOn]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,UseWater),Eff_ApplyStatus(Self,UseGround)\n\
[Entity:GroundUnit]\nLocomotor=G\n\
[Entity:Amphibian]\nLocomotor=A\n\
[Entity:Overridden]\nLocomotor=A\nEvents=WaterOn\n\
[Entity:Conflict]\nLocomotor=A\nEvents=ConflictOn\n";
    let compiled = compile_ini("chase-surfaces.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        let land_type = match (x, y) {
                            (2, 1) => 3,
                            (3, 0) => 1,
                            _ => 0,
                        };
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type,
                                height: 0,
                                blocked: (x, y) == (4, 1),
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
    let commands: Vec<_> = ["GroundUnit", "Amphibian", "Overridden", "Conflict"]
        .iter()
        .enumerate()
        .map(|(i, name)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(((i as i64 / 3) << 32) + (1 << 31)),
                y: SimFixed::from_bits(((i as i64 % 3) << 32) + (1 << 31)),
            },
        })
        .collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .collect();
    assert_eq!(entities.len(), 4);
    for &entity in &entities {
        sim.movement.units.insert(entity.slot, Unit::default());
    }
    let target = CellCoord { x: 3, y: 1 };
    let water = CellCoord { x: 2, y: 1 };
    let clear = CellCoord { x: 3, y: 2 };
    assert_eq!(sim.chase_cell(entities[0], target, false), Some(clear));
    assert_eq!(sim.chase_cell(entities[1], target, false), Some(water));
    assert_eq!(sim.chase_cell(entities[2], target, false), Some(water));
    assert_eq!(sim.chase_cell(entities[3], target, false), None);

    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    unit.chase_candidate_target = Some((target, false));
    unit.chase_destination = Some(water);
    unit.guard_retry_at = None;
    assert_eq!(
        sim.chase_cell(entities[0], target, false),
        Some(clear),
        "cached water is revalidated"
    );
    let unit = sim.movement.units.get_mut(entities[0].slot).unwrap();
    unit.chase_destination = Some(water);
    unit.guard_retry_at = Some(sim.frame + 1);
    assert_eq!(
        sim.chase_cell(entities[0], target, false),
        None,
        "retry delay must not return illegal cached destination"
    );
}

#[test]
fn unreachable_chase_destination_retries_after_reaching_its_projected_cell() {
    let compiled = compile_ini(
        "chase-projection.ini",
        "[Pathfinding]\nUnreachableGoal=Project\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.78125\n[Entity:Unit]\nLocomotor=Walk\n",
    )
    .unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 3,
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
    let current = CellCoord { x: 2, y: 1 };
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(current),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let entity = sim.registry.get(id).unwrap();
    sim.movement.units.insert(entity.slot, Unit::default());
    let target = CellCoord { x: 5, y: 1 };
    let first = sim.chase_cell(entity, target, false).unwrap();
    assert_eq!(first, CellCoord { x: 4, y: 1 });
    sim.set_temporary_destination(entity, Some(first));
    sim.step(&[]).unwrap();
    let unit = sim.movement.units.get(entity.slot).unwrap();
    let projection = unit.projected_goal.expect("actual zone projection");
    assert_eq!(projection.requested, first);
    assert_eq!(projection.effective, current);
    assert!(unit.path.is_empty());
    assert!(!sim.movement.active.contains(entity.slot as usize));

    // Arrival at the effective cell starts the existing bounded retry delay.
    assert_eq!(sim.chase_cell(entity, target, false), Some(first));
    let unit = sim.movement.units.get(entity.slot).unwrap();
    assert_eq!(unit.chase_attempt, 1);
    assert_eq!(
        unit.guard_retry_at,
        Some(sim.frame + u64::from(RETRY_LIMIT))
    );
    sim.frame += u64::from(RETRY_LIMIT);
    let next = sim.chase_cell(entity, target, false).unwrap();
    assert_ne!(next, first);
    sim.set_temporary_destination(entity, Some(next));
    let unit = sim.movement.units.get(entity.slot).unwrap();
    assert_eq!(unit.chase_destination, Some(next));
    assert!(unit.projected_goal.is_none());
    assert!(unit.request.is_some());

    // A stale projection for a different requested cell must not fake arrival.
    let request = sim
        .movement
        .units
        .get_mut(entity.slot)
        .unwrap()
        .request
        .take()
        .unwrap();
    sim.movement.requests.remove(&request);
    let unit = sim.movement.units.get_mut(entity.slot).unwrap();
    unit.guard_retry_at = None;
    unit.chase_attempt = 0;
    unit.chase_candidate_target = Some((target, false));
    unit.projected_goal = Some(ProjectedGoal {
        requested: first,
        effective: current,
    });
    sim.movement.active.set(entity.slot as usize, false);
    assert_eq!(sim.chase_cell(entity, target, false), Some(next));
    let unit = sim.movement.units.get(entity.slot).unwrap();
    assert_eq!(unit.chase_attempt, 0);
    assert!(unit.guard_retry_at.is_none());
}
