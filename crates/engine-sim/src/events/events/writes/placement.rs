// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded placement planning against the same snapshot and bucket claims.

use super::*;
use engine_schema::{CellPlacementDef, CellPlacementOrder};

// Enumerate square perimeters from the innermost ring, without allocating a map scan.
fn ring(origin: CellCoord, at: usize) -> Option<CellCoord> {
    let radius = (at + 1).isqrt().div_ceil(2);
    let edge = radius * 2;
    let n = at + 1 - (edge - 1).pow(2);
    let t = (n % edge) as i32;
    let r = radius as i32;
    let (dx, dy) = match n / edge {
        0 => (t - r, -r),
        1 => (r, t - r),
        2 => (r - t, r),
        _ => (-r, r - t),
    };
    Some(CellCoord {
        x: origin.x.checked_add(dx)?,
        y: origin.y.checked_add(dy)?,
    })
}

fn available_births(
    storage: usize,
    registry: usize,
    retired_storage: usize,
    retired_registry: usize,
    other_births: usize,
) -> usize {
    storage
        .saturating_sub(retired_storage)
        .min(registry.saturating_sub(retired_registry))
        .saturating_sub(other_births)
}

fn profile_key(profile: &CellPlacementDef) -> impl Ord + use<> {
    (
        profile.template.0,
        profile.house,
        profile.alternate.map(|v| (v.template.0, v.land_types.0)),
        profile.land_types.0,
        profile.count_tag.0,
        profile.max_existing,
        profile.max_candidates,
        profile.seed,
        profile.seed_counter,
        profile.order as u8,
    )
}

fn no_cell(
    write: &mut PendingWrite,
    profile: &CellPlacementDef,
    budget: &mut DerivedBudget,
    diagnostics: &mut Vec<(EffectOrigin, DiagnosticKind)>,
) -> BucketResult {
    let Write::PlaceEntity(id, None) = write.op else {
        unreachable!()
    };
    if let Some(signal) = profile.no_cell_signal {
        // Reserve on the same chain before committing any writes. Each failed
        // placement queues its own signal, never a coalesced timer per house.
        budget.reserve(write.rule)?;
        write.op = Write::PlacementSignal(id, signal);
    } else {
        diagnostics.push((write.rule, DiagnosticKind::PlacementNoLegalCell));
    }
    Ok(())
}

pub(super) fn placement_signal(write: PendingWrite, signal: EventId) -> Event {
    let SlotTarget::House(house) = write.target else {
        unreachable!()
    };
    Event {
        bucket: Some(Bucket::Timer(TimerKind::Signal(signal))),
        subject: write.target,
        source: None,
        caster_house: Some(house),
        target: None,
        target_cell: None,
        target_surface: None,
        depth: write.event.depth + 1,
        sequence_parent: write.event.sequence_parent,
    }
}

impl Sim {
    pub(super) fn prepare_placements(
        &self,
        writes: &mut [PendingWrite],
        topology: &[crate::topology::PreparedTopology],
        budget: &mut DerivedBudget,
        external_cells: &[CellCoord],
        external_births: usize,
    ) -> BucketResult<Vec<(EffectOrigin, DiagnosticKind)>> {
        let mut order: Vec<usize> = writes
            .iter()
            .enumerate()
            .filter_map(|(i, w)| matches!(w.op, Write::PlaceEntity(_, None)).then_some(i))
            .collect();
        if order.is_empty() {
            return Ok(Vec::new());
        }
        let origin = writes[order[0]].rule;
        let sort_work = |n: usize| n.saturating_mul(n.checked_ilog2().unwrap_or(0) as usize + 1);
        budget.spend_topology(sort_work(order.len()).saturating_add(writes.len()), origin)?;
        order.sort_unstable_by_key(|&i| {
            let w = writes[i];
            let Write::PlaceEntity(id, _) = w.op else {
                unreachable!()
            };
            (
                profile_key(&self.rules.cell_placements[id.0 as usize]),
                w.event.subject,
                w.event.source,
                w.event.target,
                w.event.target_cell,
                w.event.caster_house,
                id,
            )
        });
        let mut claims = self.prepared_topology_cells(topology);
        budget.spend_topology(topology.len().saturating_add(external_cells.len()), origin)?;
        claims.extend_from_slice(external_cells);
        claims.extend(self.topology_ground_destinations(topology));
        for w in writes.iter() {
            if let (SlotTarget::Entity(entity), Write::Transform(template, inherit, offset)) =
                (w.target, w.op)
            {
                budget.spend_topology(
                    self.rules.templates()[template.0 as usize]
                        .footprint
                        .len()
                        .max(1),
                    w.rule,
                )?;
                if let Some(cells) = self
                    .transform_pose(entity, template, offset, inherit)
                    .filter(|pose| pose.surface_id == 0)
                    .and_then(|pose| self.template_cells(template, pose.position.cell_floor()))
                {
                    claims.extend(cells);
                }
            }
        }
        budget.spend_topology(sort_work(claims.len()), origin)?;
        claims.sort_unstable();
        claims.dedup();
        let map = self.map.as_ref().expect("placement requires map");
        let Some(bounds) = map.bounds() else {
            let mut diagnostics = Vec::new();
            for index in order {
                let write = writes[index];
                let Write::PlaceEntity(id, _) = write.op else {
                    unreachable!()
                };
                let profile = self.rules.cell_placements[id.0 as usize];
                budget.spend_topology(self.houses.len(), write.rule)?;
                if self.house_tags.total(profile.count_tag) < profile.max_existing {
                    no_cell(&mut writes[index], &profile, budget, &mut diagnostics)?;
                }
            }
            return Ok(diagnostics);
        };
        let mut births: Vec<TemplateId> = Vec::new();
        let mut diagnostics = Vec::new();
        let launches = writes.iter().map(|w| w.op.births()).sum::<usize>();
        budget.spend_topology(writes.len(), origin)?;
        let (retired_storage, retired_registry) = self.transform_retired_slots(writes);
        let available = available_births(
            self.entities.available(),
            self.registry.available(),
            retired_storage,
            retired_registry,
            launches.saturating_add(external_births),
        );
        for i in order {
            let w = writes[i];
            let Write::PlaceEntity(id, _) = w.op else {
                unreachable!()
            };
            let profile = self.rules.cell_placements[id.0 as usize];
            let mut staged = 0_u32;
            budget.spend_topology(self.houses.len(), w.rule)?;
            for template in &births {
                let tags = &self.rules.templates()[template.0 as usize].tags;
                budget.spend_topology(tags.len().max(1), w.rule)?;
                staged += u32::from(tags.contains(&profile.count_tag));
            }
            if self
                .house_tags
                .total(profile.count_tag)
                .saturating_add(staged)
                >= profile.max_existing
            {
                continue;
            }
            if births.len() >= available {
                return Err((w.rule, DiagnosticKind::EntityCapacity));
            }
            let near = if profile.order.is_local() {
                let anchor = match profile.order {
                    CellPlacementOrder::NearTarget => ActorSelector::Target,
                    _ => ActorSelector::Self_,
                };
                let Some(SlotTarget::Entity(actor)) = self.actor_target(w.event, anchor) else {
                    return Err((w.rule, DiagnosticKind::InvalidAbilityTarget));
                };
                Some(
                    self.position_slot(actor)
                        .ok_or((w.rule, DiagnosticKind::InvalidAbilityTarget))?
                        .cell_floor(),
                )
            } else {
                None
            };
            let len = if profile.span.is_some() {
                1
            } else if near.is_some() {
                profile.max_candidates as usize
            } else {
                bounds.len()
            };
            let indices = crate::cell_iteration::candidates(
                len,
                profile.max_candidates as usize,
                profile.order,
                || {
                    let stream = profile
                        .seed_counter
                        .and_then(|id| self.counter_slot(SlotTarget::Global, id))
                        .unwrap_or(0);
                    conditions::event_entropy(
                        self.frame,
                        w.event,
                        profile.seed ^ (stream as u64).rotate_left(32),
                    )
                },
                || Ok::<(), ()>(()),
            )
            .expect("infallible placement traversal");
            let mut selected = None;
            for at in indices {
                budget.spend_topology(1, w.rule)?;
                let cell = if profile.span.is_some() {
                    w.event
                        .target_cell
                        .ok_or((w.rule, DiagnosticKind::InvalidAbilityTarget))?
                } else if let Some(origin) = near {
                    let Some(cell) = ring(origin, at) else {
                        continue;
                    };
                    cell
                } else {
                    CellCoord {
                        x: (i64::from(bounds.min().x) + (at % bounds.width()) as i64) as i32,
                        y: (i64::from(bounds.min().y) + (at / bounds.width()) as i64) as i32,
                    }
                };
                if map.is_playable(cell) != Some(true) {
                    continue;
                }
                let template = profile
                    .alternate
                    .filter(|v| {
                        map.cell(cell)
                            .is_some_and(|t| v.land_types.contains_code(t.land_type))
                    })
                    .map_or(profile.template, |v| v.template);
                let footprint_work = self.rules.templates()[template.0 as usize]
                    .footprint
                    .len()
                    .max(1);
                let search_work = claims.len().checked_ilog2().unwrap_or(0) as usize + 1;
                budget.spend_topology(footprint_work.saturating_mul(search_work + 1), w.rule)?;
                let Some(cells) = self.template_cells(template, cell) else {
                    continue;
                };
                if cells.iter().any(|cell| {
                    map.cell(*cell).is_none_or(|terrain| {
                        terrain.blocked || !profile.land_types.contains_code(terrain.land_type)
                    }) || claims.binary_search(cell).is_ok()
                        || self
                            .actual_ground_occupants(*cell)
                            .iter()
                            .any(Option::is_some)
                        || !self.nonexclusive_cell_empty(*cell)
                }) || !self.can_spawn_topology(template, Position::at_cell_center(cell))
                {
                    continue;
                }
                for cell in cells {
                    let index = claims
                        .binary_search(&cell)
                        .expect_err("candidate excludes claims");
                    budget.spend_topology(claims.len().saturating_sub(index) + 1, w.rule)?;
                    claims.insert(index, cell);
                }
                selected = Some((cell, template));
                break;
            }
            if let Some(cell) = selected {
                budget.reserve(w.rule)?;
                writes[i].op = Write::PlaceEntity(id, Some(cell));
                births.push(cell.1);
            } else if profile.max_candidates as usize >= len {
                no_cell(&mut writes[i], &profile, budget, &mut diagnostics)?;
            } else {
                diagnostics.push((w.rule, DiagnosticKind::PlacementSearchExhausted));
            }
        }
        Ok(diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::available_births;

    #[test]
    fn local_order_covers_each_perimeter_once() {
        let origin = engine_map::CellCoord { x: 0, y: 0 };
        let mut seen = Vec::new();
        for i in 0..288 {
            let pos = super::ring(origin, i).unwrap();
            assert_ne!(pos, origin);
            assert!(!seen.contains(&pos));
            assert!(pos.x.abs().max(pos.y.abs()) <= 8);
            seen.push(pos);
        }
    }
    #[test]
    fn independent_retiring_slots_remain_reserved_for_transforms() {
        assert_eq!(available_births(1, 2, 1, 0, 0), 0);
        assert_eq!(available_births(2, 1, 0, 1, 0), 0);
        assert_eq!(available_births(2, 2, 1, 0, 1), 0);
        assert_eq!(available_births(3, 3, 1, 0, 1), 1);
    }
}
