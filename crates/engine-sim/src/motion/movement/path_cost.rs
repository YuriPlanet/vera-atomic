// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, read-only occupancy costs for one ground path search.
use super::*;
use crate::search::{SearchFailure, SearchProfile};

pub(super) struct PathCostContext<'a> {
    pub mover: SlotHandle,
    pub excluded: &'a [SlotHandle],
    pub profile: &'a SearchProfile<'a>,
    pub nonexclusive: bool,
    pub urgency: usize,
    pub access: GroundAccess,
}

fn scale_cost(cost: u64, step: u32) -> u64 {
    cost * u64::from(step)
}

fn can_advance(
    locomotor: &engine_schema::LocomotorDef,
    unit: Option<&Unit>,
    moving: bool,
    factor: i64,
) -> bool {
    if moving
        && locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
        && unit.is_some_and(|unit| unit.reserved.is_none())
    {
        factor > 0
    } else {
        (i128::from(locomotor.speed.unwrap_or(0)) * i128::from(factor)) >> 32 > 0
    }
}

fn spend(remaining: &mut usize, checks: &mut usize) -> Result<(), SearchFailure> {
    *remaining = remaining.checked_sub(1).ok_or(SearchFailure::Budget)?;
    *checks += 1;
    Ok(())
}

impl Sim {
    fn allied(&self, a: SlotHandle, b: SlotHandle) -> bool {
        self.house_setup[self.entities.owners[a.slot as usize].0 as usize].alliance
            == self.house_setup[self.entities.owners[b.slot as usize].0 as usize].alliance
    }

    fn moving_ally_jammed(
        &self,
        mover: SlotHandle,
        first: SlotHandle,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let mut current = first;
        for _ in 0..self.rules.pathfinding.jam_lookahead_hops {
            spend(remaining, checks)?;
            let Some(unit) = self.movement.units.get(current.slot) else {
                return Ok(true);
            };
            if !self.movement.active.contains(current.slot as usize) || unit.surface_paused {
                return Ok(true);
            }
            let position = self.entities.positions[current.slot as usize];
            let actual = position.cell_floor();
            let Some(waypoint) = unit
                .reserved_cell()
                .filter(|cell| *cell != actual)
                .or_else(|| unit.path.iter().copied().find(|cell| *cell != actual))
            else {
                return Ok(unit.request.is_some());
            };
            let mut next = None;
            straight::trace(position, straight::center(waypoint), &mut 1, |_, to| {
                next = Some(to);
                false
            });
            let Some(mut cell) = next else {
                return Ok(true);
            };
            if unit.reserved_cell() == Some(cell) && cell != actual {
                // A moving unit owns both its current cell and its reserved
                // next cell. Follow beyond its own reservation, not itself.
                let Some(after) = unit.path.iter().copied().find(|point| *point != cell) else {
                    return Ok(false);
                };
                spend(remaining, checks)?;
                let mut following = None;
                straight::trace(
                    straight::center(cell),
                    straight::center(after),
                    &mut 1,
                    |_, to| {
                        following = Some(to);
                        false
                    },
                );
                let Some(next) = following else {
                    return Ok(false);
                };
                cell = next;
            }
            let node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(self.entities.surfaces[current.slot as usize]),
                cell,
            };
            if self
                .movement
                .select_lease_node(node, self.ground_access(current), Some(current), None)
                .is_some()
            {
                return Ok(false);
            }
            // This is only a soft jam estimate. Pick the smallest handle
            // deterministically; actual admission checks the entire cell.
            let mut occupants = self.movement.occupants_node(node);
            occupants.sort_unstable();
            let Some(other) = occupants
                .into_iter()
                .flatten()
                .find(|&owner| owner != current)
            else {
                return Ok(true);
            };
            if other == mover
                || other == current
                || !self.is_alive_slot(other)
                || !self.allied(mover, other)
            {
                return Ok(true);
            }
            current = other;
        }
        Ok(true)
    }

    fn occupancy_cost_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        neighbor_only: bool,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<u64>, SearchFailure> {
        spend(remaining, checks)?;
        if context.nonexclusive {
            return Ok(Some(0));
        }
        // A compatible open sub-slot is a genuinely free destination, even
        // when other actors occupy or reserve the same cell.
        let free = if context.excluded.is_empty() {
            self.movement
                .select_lease_node(node, context.access, Some(context.mover), None)
                .is_some()
        } else {
            let mut snapshot = self.movement.cell_snapshot_node(node);
            snapshot.exclude(context.mover);
            for member in self.movement.occupants_node(node).into_iter().flatten() {
                if context.excluded.binary_search(&member).is_ok() {
                    snapshot.exclude(member);
                }
            }
            snapshot.select(context.access, None).is_some()
        };
        if free {
            return Ok(Some(0));
        }
        let occupants = self.movement.occupants_node(node);
        let mut cost = 0;
        let mut has_enemy = false;
        let mut visited = false;
        for target in occupants.into_iter().flatten() {
            if target == context.mover || context.excluded.binary_search(&target).is_ok() {
                continue;
            }
            if visited {
                spend(remaining, checks)?;
            }
            visited = true;
            if !self.is_alive_slot(target) {
                return Ok(None);
            }
            if !self.allied(context.mover, target) {
                has_enemy = true;
                continue;
            }
            let Some(target_cost) = self.allied_occupancy_cost(
                context,
                node,
                target,
                neighbor_only,
                remaining,
                checks,
            )?
            else {
                return Ok(None);
            };
            cost = cost.max(target_cost);
        }
        if has_enemy {
            let before = *remaining;
            let candidates = self.contact_candidates_fresh_node(context.mover, node, remaining);
            *checks += before - *remaining;
            if let Some(candidates) = candidates.map_err(|_| SearchFailure::Budget)? {
                if candidates
                    .iter()
                    .any(|target| self.has_attempted_contact_node(context.mover, node, *target))
                {
                    return Ok(None);
                }
                cost = cost.max(u64::from(self.rules.pathfinding.crushable_cost));
            } else {
                // A movable hostile may vacate, but is never admitted through
                // the contact or lease paths unless those checks also succeed.
                for target in occupants.into_iter().flatten().filter(|&target| {
                    target != context.mover
                        && context.excluded.binary_search(&target).is_err()
                        && !self.allied(context.mover, target)
                }) {
                    let Some(id) = self.effective_ground_locomotor(target).ok().flatten() else {
                        return Ok(None);
                    };
                    let locomotor = &self.rules.locomotors[id.0 as usize];
                    let before = *remaining;
                    let factor = self.combined_modifier_bounded(
                        target,
                        engine_schema::ModifierKind::MoveSpeed,
                        remaining,
                    );
                    *checks += before - *remaining;
                    let factor = factor.map_err(|_| SearchFailure::Budget)?;
                    let unit = self.movement.units.get(target.slot);
                    let moving = self.movement.active.contains(target.slot as usize)
                        && unit.is_some_and(|unit| {
                            !unit.surface_paused
                                && (unit.reserved.is_some()
                                    || !unit.path.is_empty()
                                    || unit.request.is_some())
                        });
                    if !can_advance(locomotor, unit, moving, factor)
                        || !self.can_relocate_topology(target)
                    {
                        return Ok(None);
                    }
                }
                cost = cost.max(u64::from(self.rules.pathfinding.enemy_occupied_cost));
            }
        }
        Ok(Some(cost))
    }

    fn allied_occupancy_cost(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        target: SlotHandle,
        neighbor_only: bool,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<u64>, SearchFailure> {
        if !self.is_alive_slot(target) {
            return Ok(None);
        }
        let config = &self.rules.pathfinding;
        let Some(locomotor) = self.effective_ground_locomotor(target).ok().flatten() else {
            return Ok(None);
        };
        let locomotor = &self.rules.locomotors[locomotor.0 as usize];
        let unit = self.movement.units.get(target.slot);
        let moving = self.movement.active.contains(target.slot as usize)
            && unit.is_some_and(|unit| {
                !unit.surface_paused
                    && (unit.reserved.is_some() || !unit.path.is_empty() || unit.request.is_some())
            });
        let before = *remaining;
        let factor = self.combined_modifier_bounded(
            target,
            engine_schema::ModifierKind::MoveSpeed,
            remaining,
        );
        *checks += before - *remaining;
        let factor = factor.map_err(|_| SearchFailure::Budget)?;
        let can_move = can_advance(locomotor, unit, moving, factor);
        if !can_move {
            return Ok(None);
        }
        if moving {
            if neighbor_only {
                return Ok(Some(0));
            }
            let cost = match context.urgency {
                0 if self.moving_ally_jammed(context.mover, target, remaining, checks)? => {
                    config.jammed_ally_cost
                }
                0 => config.moving_ally_cost,
                1 => config.jammed_ally_cost,
                _ => config.route_around_ally_cost,
            };
            return Ok(Some(u64::from(cost)));
        }
        let cost = if context.urgency >= 2 {
            config.idle_ally_cost.max(config.route_around_ally_cost)
        } else {
            config.idle_ally_cost
        };
        Ok(
            ((node.surface.0 != 0 || !self.movement.occupancy.is_footprint(node.cell))
                && self.can_relocate_topology(target))
            .then_some(u64::from(cost)),
        )
    }

    /// Classify the authored goal using the same terrain, lease and contact
    /// rules as path search. Unknown is returned as a budget error.
    pub(super) fn path_goal_blocked(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        self.path_goal_blocked_node(
            context,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            remaining,
            checks,
        )
    }

    pub(super) fn path_goal_blocked_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<bool, SearchFailure> {
        let map = self.map.as_ref().expect("ground path has a map");
        if !self.surface_enabled(node)
            || (context.profile.nav_clearance > 1
                && map.clearance(node) < context.profile.nav_clearance)
            || !map.surface_cell(node).is_some_and(|terrain| {
                terrain.allows_surface(context.profile.surfaces)
                    && context.profile.speed_by_land[usize::from(terrain.land_type)] > 0
            })
        {
            return Ok(true);
        }
        if context.nonexclusive
            || self
                .movement
                .select_lease_node(node, context.access, Some(context.mover), None)
                .is_some()
        {
            return Ok(false);
        }
        Ok(self
            .occupancy_cost_node(context, node, true, remaining, checks)?
            .is_none())
    }

    pub(super) fn path_cell_cost(
        &self,
        context: &PathCostContext<'_>,
        cell: CellCoord,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        self.path_cell_cost_node(
            context,
            engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            },
            remaining,
            checks,
        )
    }

    pub(super) fn path_cell_cost_node(
        &self,
        context: &PathCostContext<'_>,
        node: engine_map::SurfaceNode,
        remaining: &mut usize,
        checks: &mut usize,
    ) -> Result<Option<(u64, u64)>, SearchFailure> {
        let cell = node.cell;
        let Some(cost) = self.occupancy_cost_node(context, node, false, remaining, checks)? else {
            return Ok(None);
        };
        let mut blocked = 0_u64;
        if self.rules.pathfinding.blocked_neighbor_penalty != 0 {
            let map = self.map.as_ref().expect("ground path has a map");
            for (dx, dy) in crate::search::NEIGHBORS {
                let Some((x, y)) = cell.x.checked_add(dx).zip(cell.y.checked_add(dy)) else {
                    continue;
                };
                let neighbor = CellCoord { x, y };
                spend(remaining, checks)?;
                let neighbor_node = engine_map::SurfaceNode {
                    surface: node.surface,
                    cell: neighbor,
                };
                let occupants = self.actual_ground_occupants_node(neighbor_node);
                if occupants.iter().all(Option::is_none) {
                    continue;
                }
                let Some(terrain) = map.surface_cell(neighbor_node) else {
                    continue;
                };
                let terrain_open = if node.surface.0 == 0 && !map.has_topology() {
                    crate::search::clearance_ok(map, neighbor, context.profile.nav_clearance)
                        && map.can_cross_surfaces(cell, neighbor, context.profile.surfaces)
                        && context.profile.speed_by_land[usize::from(terrain.land_type)] > 0
                } else {
                    crate::search::can_cross_surface(
                        map,
                        node,
                        neighbor_node,
                        context.profile,
                        &|node| self.surface_enabled(node),
                    )
                };
                if !terrain_open {
                    continue;
                }
                let mut has_mobile = false;
                for (index, other) in occupants.into_iter().flatten().enumerate() {
                    if index > 0 {
                        spend(remaining, checks)?;
                    }
                    has_mobile |= self
                        .effective_ground_locomotor(other)
                        .ok()
                        .flatten()
                        .is_some();
                }
                if has_mobile
                    && self
                        .occupancy_cost_node(context, neighbor_node, true, remaining, checks)?
                        .is_none()
                {
                    blocked = 1;
                    break;
                }
            }
        }
        Ok(Some((
            scale_cost(cost, self.rules.pathfinding.orthogonal_step_cost),
            scale_cost(
                blocked * u64::from(self.rules.pathfinding.blocked_neighbor_penalty),
                self.rules.pathfinding.orthogonal_step_cost,
            ),
        )))
    }
}

#[cfg(test)]
#[path = "path_cost_surface_tests.rs"]
mod surface_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn additive_costs_use_whole_orthogonal_steps() {
        for step in [10_u32, 1000] {
            for units in [1_u64, 4, 8, 20, 60, 1000, u64::from(u32::MAX)] {
                assert_eq!(scale_cost(units, step), units * u64::from(step));
            }
        }
    }
    #[test]
    fn ini_enemy_and_crushable_costs_scale_and_only_contact_destroys() {
        for step in [10_u32, 1000] {
            for (name, expected, destroyed) in [("Mobile", 20_u64, false), ("Crushable", 60, true)]
            {
                let ini = format!(
                    "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nEnemyOccupiedCost=20\nCrushableCost=60\nBlockedNeighborPenalty=0\n[Tag:Crush]\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crush\n[Locomotor:Mobile]\nMode=GroundTrack\nSpeed=1\n[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue,EcaHost\nEvents=Touch\n[Entity:Mobile]\nLocomotor=Mobile\n[Entity:Crushable]\nTags=Crush\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n"
                );
                let compiled = engine_schema::compile_ini("enemy-cost.ini", &ini).unwrap();
                let mover_type = compiled.symbols.template("Mover").unwrap();
                let target_type = compiled.symbols.template(name).unwrap();
                let terrain = engine_map::TerrainCell {
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                };
                let map = std::sync::Arc::new(
                    StaticMap::from_cells(
                        (0..3)
                            .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
                            .collect(),
                    )
                    .unwrap(),
                );
                let houses = vec![
                    HouseSetup {
                        side: 0,
                        alliance: 0,
                    },
                    HouseSetup {
                        side: 0,
                        alliance: 1,
                    },
                ];
                let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
                let point = |x| Position::at_cell_center(CellCoord { x, y: 0 });
                sim.step(&[
                    Command::Spawn {
                        template: mover_type,
                        house: HouseId(0),
                        position: point(0),
                    },
                    Command::Spawn {
                        template: target_type,
                        house: HouseId(1),
                        position: point(1),
                    },
                ])
                .unwrap();
                let ids: Vec<_> = sim.entities().collect();
                let mover = sim.registry.get(ids[0]).unwrap();
                let locomotor = &sim.rules.locomotors
                    [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    speed_by_land: &locomotor.speed_by_land,
                    corner_mode: sim.rules.pathfinding.corner_mode,
                    nav_clearance: locomotor.nav_clearance,
                };
                let context = PathCostContext {
                    mover,
                    excluded: &[],
                    profile: &profile,
                    nonexclusive: false,
                    urgency: 0,
                    access: sim.ground_access(mover),
                };
                assert_eq!(
                    sim.path_cell_cost(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0)
                        .unwrap(),
                    Some((expected * u64::from(step), 0))
                );
                assert_eq!(
                    sim.path_goal_blocked(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0),
                    Ok(false)
                );
                sim.step(&[Command::Move {
                    house: HouseId(0),
                    entities: vec![ids[0]],
                    target: CellCoord { x: 1, y: 0 },
                    append: false,
                }])
                .unwrap();
                for _ in 0..8 {
                    sim.step(&[]).unwrap();
                }
                assert_eq!(!sim.entities().any(|id| id == ids[1]), destroyed);
                if !destroyed {
                    assert_ne!(
                        sim.position(ids[0]).unwrap().cell_floor(),
                        CellCoord { x: 1, y: 0 }
                    );
                }
            }
        }
    }
    #[test]
    fn moving_teleporter_uses_modifier_even_when_speed_product_rounds_to_zero() {
        let rules = engine_schema::compile_ini(
            "teleporter.ini",
            "[Locomotor:Warp]\nMode=Teleport\nSpeed=0.0000000003\n[Entity:Warp]\nLocomotor=Warp\n",
        )
        .unwrap();
        let id = rules.rules.templates()[0].locomotor.unwrap();
        let locomotor = &rules.rules.locomotors[id.0 as usize];
        let unit = Unit::default();
        assert_eq!(locomotor.speed, Some(1));
        assert!(can_advance(locomotor, Some(&unit), true, 1));
        assert!(!can_advance(locomotor, Some(&unit), true, 0));
        assert!(!can_advance(locomotor, Some(&unit), false, 1));
    }
    #[test]
    fn ini_ally_costs_scale_in_all_urgency_stages() {
        for step in [10_u32, 1000] {
            let ini = format!(
                "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nMovingAllyCost=1\nJammedAllyCost=4\nIdleAllyCost=8\nRouteAroundAllyCost=1000\nBlockedNeighborPenalty=0\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Entity:Unit]\nLocomotor=Track\nComponents=Transform,CommandQueue\n"
            );
            let compiled = engine_schema::compile_ini("ally-cost.ini", &ini).unwrap();
            let template = compiled.symbols.template("Unit").unwrap();
            let ground = engine_map::TerrainCell {
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = std::sync::Arc::new(
                StaticMap::from_cells(
                    (0..3)
                        .flat_map(|y| (0..4).map(move |x| (CellCoord { x, y }, ground)))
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
            let point = |x| Position::at_cell_center(CellCoord { x, y: 0 });
            sim.step(&[
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: point(0),
                },
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: point(1),
                },
            ])
            .unwrap();
            let ids: Vec<_> = sim.entities().collect();
            let mover = sim.registry.get(ids[0]).unwrap();
            let ally = sim.registry.get(ids[1]).unwrap();
            let evaluate = |sim: &Sim, urgency| {
                let locomotor = &sim.rules.locomotors
                    [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
                let profile = SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    speed_by_land: &locomotor.speed_by_land,
                    corner_mode: sim.rules.pathfinding.corner_mode,
                    nav_clearance: locomotor.nav_clearance,
                };
                let context = PathCostContext {
                    mover,
                    excluded: &[],
                    profile: &profile,
                    nonexclusive: false,
                    urgency,
                    access: sim.ground_access(mover),
                };
                sim.path_cell_cost(&context, CellCoord { x: 1, y: 0 }, &mut 1000, &mut 0)
                    .unwrap()
            };
            assert_eq!(evaluate(&sim, 0), Some((8 * u64::from(step), 0)));
            sim.install_movement_order(
                ally,
                vec![CellCoord { x: 3, y: 0 }],
                false,
                OrderKind::Move,
            );
            sim.movement
                .units
                .get_mut(ally.slot)
                .unwrap()
                .path
                .set_single_node(engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell: CellCoord { x: 2, y: 0 },
                });
            assert_eq!(evaluate(&sim, 0), Some((u64::from(step), 0)));
            assert_eq!(evaluate(&sim, 1), Some((4 * u64::from(step), 0)));
            assert_eq!(evaluate(&sim, 2), Some((1000 * u64::from(step), 0)));
        }
    }
    #[test]
    fn ini_blocked_neighbor_penalty_scales_by_orthogonal_step() {
        for step in [10_u32, 1000] {
            let ini = format!(
                "[Pathfinding]\nOrthogonalStepCost={step}\nDiagonalStepCost={step}\nBlockedNeighborPenalty=3\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Status:Stop]\nModifiers=MoveSpeed(0)\n[Event:ApplyStop]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Stop)\n[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n[Entity:Stopped]\nLocomotor=Track\nComponents=Transform,EcaHost\nEvents=ApplyStop\n"
            );
            let compiled = engine_schema::compile_ini("blocked-neighbor.ini", &ini).unwrap();
            let mover_type = compiled.symbols.template("Mover").unwrap();
            let blocker_type = compiled.symbols.template("Stopped").unwrap();
            let ground = engine_map::TerrainCell {
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = std::sync::Arc::new(
                StaticMap::from_cells(
                    (0..4)
                        .flat_map(|y| (0..4).map(move |x| (CellCoord { x, y }, ground)))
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
                    template: mover_type,
                    house: HouseId(0),
                    position: Position::at_cell_center(CellCoord { x: 0, y: 0 }),
                },
                Command::Spawn {
                    template: blocker_type,
                    house: HouseId(0),
                    position: Position::at_cell_center(CellCoord { x: 1, y: 2 }),
                },
            ])
            .unwrap();
            let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
            let locomotor = &sim.rules.locomotors
                [sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
            let profile = SearchProfile {
                surfaces: locomotor.surfaces.0,
                speed_by_land: &locomotor.speed_by_land,
                corner_mode: sim.rules.pathfinding.corner_mode,
                nav_clearance: locomotor.nav_clearance,
            };
            let context = PathCostContext {
                mover,
                excluded: &[],
                profile: &profile,
                nonexclusive: false,
                urgency: 0,
                access: sim.ground_access(mover),
            };
            assert_eq!(
                sim.path_goal_blocked(&context, CellCoord { x: 1, y: 2 }, &mut 1000, &mut 0),
                Ok(true)
            );
            assert_eq!(
                sim.path_cell_cost(&context, CellCoord { x: 1, y: 1 }, &mut 1000, &mut 0)
                    .unwrap(),
                Some((0, 3 * u64::from(step)))
            );
            let blocker = sim.registry.get(sim.entities().nth(1).unwrap()).unwrap();
            let excluded = [blocker];
            let selected = PathCostContext {
                excluded: &excluded,
                ..context
            };
            assert_eq!(
                sim.path_goal_blocked(&selected, CellCoord { x: 1, y: 2 }, &mut 1000, &mut 0),
                Ok(false)
            );
        }
    }
}
