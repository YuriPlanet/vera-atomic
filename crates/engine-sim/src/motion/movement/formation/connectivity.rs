// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded connectivity checks for ordinary ground formation destinations.
use super::*;

impl Sim {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn gather_disconnected(
        &mut self,
        map: &StaticMap,
        source: &[SlotHandle],
        members: &[SlotHandle],
        profiles: &[engine_schema::LocomotorId],
        starts: &[CellCoord],
        destinations: &[Option<CellCoord>],
        mut remaining: usize,
    ) -> Result<bool, ()> {
        let initial = remaining;
        let mut work = crate::search::ZoneWork::default();
        let mut local_search = crate::search::SearchWorkspace::default();
        let mut local_path = std::collections::VecDeque::new();
        let mut local_checks = 0;
        let result = (|| {
            for (i, &entity) in source.iter().enumerate() {
                remaining = remaining.checked_sub(1).ok_or(())?;
                let id = profiles[members.binary_search(&entity).expect("validated actor")];
                let locomotor = &self.rules.locomotors[id.0 as usize];
                let profile = crate::search::SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    corner_mode: self.rules.pathfinding.corner_mode,
                    speed_by_land: &locomotor.speed_by_land,
                    nav_clearance: locomotor.nav_clearance,
                };
                let start = starts[i];
                let destination = destinations[i].expect("assigned");
                let cold = self.movement.zones.cold_build_cells(map, &profile);
                let clear = if cold > 0 {
                    let before = remaining;
                    let clear = straight::trace(
                        straight::center(start),
                        straight::center(destination),
                        &mut remaining,
                        |from, to| {
                            straight::open_cross_configured(
                                map,
                                from,
                                to,
                                profile.surfaces,
                                profile.speed_by_land,
                                (profile.nav_clearance, profile.corner_mode),
                                |_| false,
                            ) && self.path_cross_playable(
                                entity,
                                engine_map::SurfaceNode {
                                    surface: engine_map::SurfaceId(0),
                                    cell: from,
                                },
                                engine_map::SurfaceNode {
                                    surface: engine_map::SurfaceId(0),
                                    cell: to,
                                },
                            )
                        },
                    );
                    self.movement.work.straight_checks += before - remaining;
                    clear
                } else {
                    false
                };
                let connected = if clear {
                    Ok(true)
                } else if cold > remaining {
                    super::super::path_search::static_surface_reachable(
                        self,
                        &mut local_search,
                        entity,
                        (
                            engine_map::SurfaceNode {
                                surface: engine_map::SurfaceId(0),
                                cell: start,
                            },
                            engine_map::SurfaceNode {
                                surface: engine_map::SurfaceId(0),
                                cell: destination,
                            },
                            None,
                        ),
                        &profile,
                        (&mut remaining, &mut local_checks, &mut local_path),
                    )
                } else {
                    self.movement.zones.same_component(
                        map,
                        (start, destination),
                        &profile,
                        &mut work,
                        &mut remaining,
                    )
                }
                .map_err(|_| ())?;
                if !connected {
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        self.movement.work.candidate_checks += initial - remaining;
        self.movement.work.zone_build_cells += work.built_cells;
        self.movement.work.path_cost_checks += local_checks;
        result
    }
}
