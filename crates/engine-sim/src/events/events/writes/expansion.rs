// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

mod distribution;
mod leaf;
mod span;
mod weighted;

#[derive(Clone, Copy)]
struct LeafBinding {
    target: Option<SlotHandle>,
    area_distance: Option<i64>,
}

impl Sim {
    pub(in crate::events_domain::events) fn collect_leaves(
        &self,
        event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        self.collect_leaves_with_group(event, writes, budget, None)
    }

    pub(in crate::events_domain::events) fn collect_leaves_with_group(
        &self,
        _event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
        captured: Option<&[(SlotHandle, i32, i32)]>,
    ) -> BucketResult {
        budget.ground_impact = false;
        // A Set is a single stage, so flatten its named children before area
        // ordering and before collecting any writes from the shared pre-state.
        if writes
            .leaves
            .iter()
            .any(|(_, op, _)| matches!(op, Effect::Ref(_) | Effect::ChooseWeighted(_)))
        {
            let roots = std::mem::take(&mut writes.leaves);
            for (rule, root, event) in roots {
                let mut stack = vec![(root, 0usize)];
                while let Some((op, depth)) = stack.pop() {
                    let id = match op {
                        Effect::ChooseWeighted(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            self.choose_weighted(event, id, rule, budget, |selected| {
                                stack.push((Effect::Ref(selected), depth + 1))
                            })?;
                            continue;
                        }
                        Effect::Ref(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            id
                        }
                        _ => {
                            writes.leaves.push((rule, op, event));
                            continue;
                        }
                    };
                    spend_effect_work(&mut budget.effects, 1, rule)?;
                    let def = &self.rules.effects[id.0 as usize];
                    if let Some(op) = def.op {
                        stack.push((op, depth + 1));
                    } else {
                        spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                        stack.extend(
                            def.set
                                .iter()
                                .rev()
                                .map(|&child| (Effect::Ref(child), depth + 1)),
                        );
                    }
                }
            }
        }
        // Area queries consume shared frame work. Their order must not follow
        // event IDs, which change when a rule section is renamed. Ordinary
        // leaves run afterwards and retain the existing independent budgets.
        let has_area = writes.leaves.iter().any(|(_, op, _)| {
            matches!(
                op,
                Effect::VisitOwned(..)
                    | Effect::VisitContents(..)
                    | Effect::VisitAttachmentHost(..)
                    | Effect::VisitAttachments(..)
                    | Effect::VisitLinks(..)
                    | Effect::Distribute(..)
                    | Effect::SearchArea(..)
                    | Effect::SearchCells(..)
            )
        });
        if has_area {
            writes
                .leaves
                .sort_unstable_by_key(|(_, op, event)| match *op {
                    Effect::Distribute(actor, area, _, _, child)
                    | Effect::SearchArea(actor, area, child) => {
                        let actor = match actor {
                            ActorSelector::Self_ => 0,
                            ActorSelector::Source => 1,
                            ActorSelector::Target => 2,
                            ActorSelector::Child => 3,
                            ActorSelector::TargetCell => 4,
                            ActorSelector::FootprintCenter => 5,
                            _ => unreachable!("invalid area selector rejected at initialization"),
                        };
                        (0, actor, area.0, child.0, event.caster_house, event.source)
                    }
                    Effect::SearchCells(selector, query, child) => {
                        let actor = match selector {
                            engine_schema::CellSelector::Actor(ActorSelector::Self_) => 0,
                            engine_schema::CellSelector::Actor(ActorSelector::Source) => 1,
                            engine_schema::CellSelector::Actor(ActorSelector::Target) => 2,
                            engine_schema::CellSelector::Actor(ActorSelector::Child) => 3,
                            engine_schema::CellSelector::TargetCell => 4,
                            _ => unreachable!("invalid cell selector rejected at initialization"),
                        };
                        (1, actor, query.0, child.0, event.caster_house, event.source)
                    }
                    Effect::VisitAttachmentHost(actor, child) => {
                        (5, actor as u8, 0, child.0, event.caster_house, event.source)
                    }
                    Effect::VisitAttachments(actor, child) => {
                        (2, actor as u8, 1, child.0, event.caster_house, event.source)
                    }
                    Effect::VisitLinks(actor, id, child) => (
                        2,
                        actor as u8,
                        id.0.saturating_mul(2),
                        child.0,
                        event.caster_house,
                        event.source,
                    ),
                    Effect::VisitOwned(actor, tag, child) => (
                        4,
                        actor as u8,
                        tag.0,
                        child.0,
                        event.caster_house,
                        event.source,
                    ),
                    Effect::VisitContents(actor, child) => {
                        (3, actor as u8, 0, child.0, event.caster_house, event.source)
                    }
                    _ => (4, 0, 0, 0, event.caster_house, event.source),
                });
        }
        // Complete all area and Set expansion before charging leaf budgets.
        // An unsuccessful query discards this entire buffer and consumes no
        // placement work regardless of child declaration order.
        if has_area {
            writes.expanded_rebound.clear();
            for &(rule, effect, event) in &writes.leaves {
                let mut stack = Vec::new();
                let mut next = Some((event, effect, 0usize, None));
                while let Some((event, effect, depth, rebound)) =
                    next.take().or_else(|| stack.pop())
                {
                    match effect {
                        Effect::ChooseWeighted(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            self.choose_weighted(event, id, rule, budget, |selected| {
                                stack.push((event, Effect::Ref(selected), depth + 1, rebound))
                            })?;
                        }
                        Effect::VisitOwned(actor, _, child)
                        | Effect::VisitLinks(actor, _, child)
                        | Effect::VisitContents(actor, child)
                        | Effect::VisitAttachmentHost(actor, child)
                        | Effect::VisitAttachments(actor, child) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            let subject = self.actor_target(event, actor);
                            let (center, targets) = if let Effect::VisitOwned(_, tag, _) = effect {
                                let (owner, center) = match subject {
                                    Some(SlotTarget::House(id)) => (id, None),
                                    Some(SlotTarget::Entity(id)) => {
                                        let (Some(owner), Some(pos)) =
                                            (self.owner_slot(id), self.position_slot(id))
                                        else {
                                            continue;
                                        };
                                        (owner, Some(pos))
                                    }
                                    _ => continue,
                                };
                                if !self.house_has_tagged_entity(owner, tag) {
                                    continue;
                                }
                                let mut members = Vec::new();
                                for id in self.tagged_handles(tag) {
                                    spend_effect_work(&mut budget.effects, 1, rule)?;
                                    if self.owner_slot(id) == Some(owner)
                                        && (center.is_none() || self.position_slot(id).is_some())
                                    {
                                        members.push(id);
                                    }
                                }
                                (center, members)
                            } else {
                                let Some(SlotTarget::Entity(parent)) = subject else {
                                    continue;
                                };
                                // A nested cargo host temporarily has no pose of its own.
                                // Its members are still present and inherit the carrier's
                                // actual location, never the stale cell from before boarding.
                                let origin = if matches!(
                                    effect,
                                    Effect::VisitContents(..) | Effect::VisitAttachments(..)
                                ) {
                                    self.topology_spatial_handle(parent)
                                } else {
                                    Some(parent)
                                };
                                let Some(center) = origin.and_then(|id| self.position_slot(id))
                                else {
                                    continue;
                                };
                                let targets = if let Effect::VisitLinks(_, id, _) = effect {
                                    self.spatial_link_targets(parent, id, &mut budget.effects)
                                        .ok_or((rule, DiagnosticKind::EffectWorkLimit))?
                                } else if let Effect::VisitAttachmentHost(..) = effect {
                                    let Some(host) = self.attachment_host(parent) else {
                                        continue;
                                    };
                                    budget.effects = budget
                                        .effects
                                        .checked_sub(1)
                                        .ok_or((rule, DiagnosticKind::EffectWorkLimit))?;
                                    vec![host]
                                } else if let Effect::VisitAttachments(_, _) = effect {
                                    let children = self.attachment_children(parent);
                                    budget.effects = budget
                                        .effects
                                        .checked_sub(children.len())
                                        .ok_or((rule, DiagnosticKind::EffectWorkLimit))?;
                                    children.to_vec()
                                } else {
                                    let children = self.container_children(parent);
                                    budget.effects = budget
                                        .effects
                                        .checked_sub(children.len())
                                        .ok_or((rule, DiagnosticKind::EffectWorkLimit))?;
                                    children.to_vec()
                                };

                                (Some(center), targets)
                            };
                            for target in targets.into_iter().rev() {
                                // House sets have no spatial origin. Suspended members
                                // visited through their host inherit the host position.
                                let distance = center.map_or(0, |center| {
                                    let pos = self.position_slot(target).unwrap_or(center);
                                    let dx =
                                        u128::from(pos.x.to_bits().abs_diff(center.x.to_bits()));
                                    let dy =
                                        u128::from(pos.y.to_bits().abs_diff(center.y.to_bits()));
                                    (dx * dx)
                                        .saturating_add(dy * dy)
                                        .isqrt()
                                        .min(i64::MAX as u128)
                                });
                                stack.push((
                                    Event {
                                        target: Some(target),
                                        ..event
                                    },
                                    Effect::Ref(child),
                                    depth + 1,
                                    Some(distance as i64),
                                ));
                            }
                        }
                        Effect::Distribute(actor, id, _, _, child)
                        | Effect::SearchArea(actor, id, child) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            let selected =
                                self.actor_target(event, actor)
                                    .and_then(|target| match target {
                                        SlotTarget::Entity(entity) => Some(entity),
                                        _ => None,
                                    });
                            if selected.is_none()
                                && !matches!(
                                    actor,
                                    ActorSelector::TargetCell | ActorSelector::FootprintCenter
                                )
                            {
                                continue;
                            }
                            let Some(origin) = selected
                                .or_else(|| event.entity())
                                .map(CastActor::Entity)
                                .or_else(|| match event.subject {
                                    SlotTarget::House(h) if actor == ActorSelector::TargetCell => {
                                        Some(CastActor::House(h))
                                    }
                                    _ => None,
                                })
                            else {
                                continue;
                            };
                            let pose = if actor == ActorSelector::FootprintCenter {
                                let Some(pose) = self.footprint_center(event) else {
                                    continue;
                                };
                                pose
                            } else if actor == ActorSelector::TargetCell {
                                if let Some(target) = event.target_surface {
                                    let Some(pose) = self.surface_target_pose(target) else {
                                        continue;
                                    };
                                    pose
                                } else {
                                    let Some(cell) = event.target_cell else {
                                        continue;
                                    };
                                    let position = Position::at_cell_center(cell);
                                    SpatialPose {
                                        position,
                                        z: self
                                            .terrain_z(position)
                                            .unwrap_or(SimFixed::from_bits(0)),
                                        layer: Layer::Ground,
                                        surface_id: 0,
                                    }
                                }
                            } else if actor == ActorSelector::Target
                                && self.rules.search_areas[id.0 as usize].surface_source
                                    == engine_schema::AreaSurfaceSource::Contact
                                && let Some(target) = event.target_surface
                            {
                                let Some(pose) = self.surface_target_pose(target) else {
                                    continue;
                                };
                                pose
                            } else {
                                let Some(pose) = origin.entity().and_then(|entity| {
                                    if actor == ActorSelector::Self_
                                        && matches!(rule, EffectOrigin::Ability(..))
                                    {
                                        self.weapon_pose(entity)
                                    } else {
                                        self.spatial_pose_slot(entity)
                                    }
                                }) else {
                                    continue;
                                };
                                pose
                            };
                            let area = self.rules.search_areas[id.0 as usize];
                            if selected.is_none()
                                && actor == ActorSelector::TargetCell
                                && (matches!(rule, EffectOrigin::Ability(..))
                                    || self.weapon_cast_operation(event, rule).is_some())
                            {
                                budget.ground_impact = true;
                            }
                            let distribution = matches!(effect, Effect::Distribute(..));
                            let targets = if distribution {
                                self.distributed_matches_at(
                                    origin,
                                    pose,
                                    event,
                                    area,
                                    &mut budget.area,
                                )
                            } else {
                                self.search_area_matches_at(
                                    origin,
                                    pose,
                                    event,
                                    area,
                                    &mut budget.area,
                                    |_, _| Ok(true),
                                )
                            }
                            .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?;
                            if let Effect::Distribute(_, _, fallback, radius, _) = effect {
                                let draws = self.fill_distribution(
                                    (origin, pose),
                                    event,
                                    rule,
                                    (area.max_targets as usize, fallback, radius),
                                    budget,
                                    (&targets, &mut writes.rays),
                                )?;
                                spend_effect_work(&mut budget.effects, draws.len(), rule)?;
                                for (binding, distance) in draws.into_iter().rev() {
                                    stack.push((binding, Effect::Ref(child), depth + 1, distance));
                                }
                            }
                            spend_effect_work(&mut budget.effects, targets.len(), rule)?;
                            for target in targets.into_iter().rev() {
                                stack.push((
                                    Event {
                                        target: Some(target.entity),
                                        target_cell: if distribution {
                                            None
                                        } else {
                                            event.target_cell
                                        },
                                        target_surface: None,
                                        ..event
                                    },
                                    Effect::Ref(child),
                                    depth + 1,
                                    Some((target.distance_squared as u128).isqrt() as i64),
                                ));
                            }
                        }
                        Effect::SearchCells(selector, id, child) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            let Some(center) = self.resolve_cell_selector(event, selector, None)
                            else {
                                continue;
                            };
                            let query = self.rules.cell_queries[id.0 as usize];
                            let cells = self
                                .query_cells(center, event, query, &mut budget.effects)
                                .map_err(|()| (rule, DiagnosticKind::EffectWorkLimit))?;
                            spend_effect_work(&mut budget.effects, cells.len(), rule)?;
                            for cell in cells.into_iter().rev() {
                                stack.push((
                                    Event {
                                        target_cell: Some(cell),
                                        target_surface: None,
                                        ..event
                                    },
                                    Effect::Ref(child),
                                    depth + 1,
                                    rebound,
                                ));
                            }
                        }
                        Effect::Ref(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            spend_effect_work(&mut budget.effects, 1, rule)?;
                            let def = &self.rules.effects[id.0 as usize];
                            if let Some(op) = def.op {
                                stack.push((event, op, depth + 1, rebound));
                            } else {
                                spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                                stack.extend(
                                    def.set.iter().rev().map(|&child| {
                                        (event, Effect::Ref(child), depth + 1, rebound)
                                    }),
                                );
                            }
                        }
                        effect => {
                            writes.expanded.push((rule, effect, event));
                            writes.expanded_rebound.push(rebound);
                        }
                    }
                }
            }
        }
        let leaves = if has_area {
            &mut writes.expanded
        } else {
            &mut writes.leaves
        };
        writes.bound_targets.clear();
        if let Some(captured) = captured {
            let original = std::mem::take(leaves);
            let original_rebound = std::mem::take(&mut writes.expanded_rebound);
            for (index, (rule, effect, event)) in original.into_iter().enumerate() {
                let rebound = if has_area {
                    original_rebound[index]
                } else {
                    None
                };
                if let Some(effect) = cast::group_leaf(effect) {
                    spend_effect_work(&mut budget.effects, captured.len(), rule)?;
                    for &(member, _, _) in captured {
                        if self.is_alive_slot(member) {
                            leaves.push((rule, effect, event));
                            if has_area {
                                writes.expanded_rebound.push(rebound);
                            }
                            writes.bound_targets.push(Some(member));
                        }
                    }
                } else {
                    leaves.push((rule, effect, event));
                    if has_area {
                        writes.expanded_rebound.push(rebound);
                    }
                    writes.bound_targets.push(None);
                }
            }
        }
        // Resolve the effect-work gate before any leaf consumes spatial budgets.
        // A rejected bucket must have identical costs after rule renaming.
        let mut kept = 0;
        for index in 0..leaves.len() {
            let (rule, mut effect, event) = leaves[index];
            if let Effect::SignalAfterIf(actor, signal, delay, condition) = effect {
                let Some(subject) = self.actor_target(event, actor) else {
                    self.invalid_ordered_value(rule)?;
                    continue;
                };
                if !self
                    .target_condition(
                        Event { subject, ..event },
                        Condition::Ref(condition),
                        &mut budget.effects,
                    )
                    .map_err(|()| {
                        budget.effects = 0;
                        (rule, DiagnosticKind::EffectWorkLimit)
                    })?
                {
                    continue;
                }
                effect = Effect::SignalAfter(actor, signal, delay);
            }
            let value = match effect {
                Effect::TransferCounterScaled(
                    _,
                    _,
                    _,
                    _,
                    _,
                    engine_schema::TransferTerms {
                        scale: Some((id, _)),
                        ..
                    },
                ) => Some(engine_schema::ValueInput::Expr(id)),
                Effect::SetModifier(_, _, _, engine_schema::ModifierFactor::Expr(id)) => {
                    Some(engine_schema::ValueInput::Expr(id))
                }
                Effect::DealDamage(_, id, _, _)
                | Effect::AddField(_, _, id, _)
                | Effect::Heal(_, id)
                | Effect::AddCounter { delta: id, .. }
                | Effect::SetCounter(_, _, id)
                | Effect::SetDamage(id) => Some(id),
                _ => None,
            };
            if let Some(id) = value {
                self.spend_value_work(event, id, &mut budget.effects)
                    .map_err(|()| (rule, DiagnosticKind::EffectWorkLimit))?;
            }
            leaves[kept] = (rule, effect, event);
            if has_area {
                writes.expanded_rebound[kept] = writes.expanded_rebound[index];
            }
            if !writes.bound_targets.is_empty() {
                writes.bound_targets[kept] = writes.bound_targets[index];
            }
            kept += 1;
        }
        leaves.truncate(kept);
        if has_area {
            writes.expanded_rebound.truncate(kept);
        }
        if !writes.bound_targets.is_empty() {
            writes.bound_targets.truncate(kept);
        }
        // Charge the independent spatial budgets even when one rejects the bucket.
        let mut placement_failure: Option<EffectOrigin> = None;
        let mut leaf_failure: Option<(EffectOrigin, DiagnosticKind)> = None;
        for (index, &(rule, effect, event)) in leaves.iter().enumerate() {
            if let Err((rule, kind)) = self.collect_leaf(
                event,
                rule,
                effect,
                LeafBinding {
                    target: writes.bound_targets.get(index).copied().flatten(),
                    area_distance: if has_area {
                        writes.expanded_rebound[index]
                    } else {
                        None
                    },
                },
                &mut writes.pending,
                budget,
            ) {
                let failure = match kind {
                    DiagnosticKind::TilePlacementLimit => &mut placement_failure,
                    kind => {
                        if leaf_failure.is_none_or(|(previous_rule, previous_kind)| {
                            (kind as u8, rule) < (previous_kind as u8, previous_rule)
                        }) {
                            leaf_failure = Some((rule, kind));
                        }
                        continue;
                    }
                };
                *failure = Some(failure.map_or(rule, |previous| previous.min(rule)));
            }
        }
        if let Some(failure) = leaf_failure {
            Err(failure)
        } else if let Some(rule) = placement_failure {
            Err((rule, DiagnosticKind::TilePlacementLimit))
        } else {
            Ok(())
        }
    }

    fn invalid_ordered_value(&self, rule: EffectOrigin) -> BucketResult {
        if matches!(rule, EffectOrigin::Event(id) if self.rules.rules()[id.0 as usize].order.is_some())
        {
            Err((rule, DiagnosticKind::InvalidDamageRewrite))
        } else {
            Ok(())
        }
    }
}
