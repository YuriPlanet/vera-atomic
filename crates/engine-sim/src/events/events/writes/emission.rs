// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Non-exclusive effects may share an occupied support point. Candidate
//! separation uses the indexed occupants on that same surface.
use super::*;
impl Sim {
    pub(super) fn commit_emission(
        &mut self,
        write: PendingWrite,
        event: Event,
        queue: &mut Vec<Event>,
    ) {
        let Write::Emit(template, cell, surface, origin) = write.op else {
            unreachable!("preflighted emission");
        };
        let SlotTarget::House(house) = write.target else {
            unreachable!()
        };
        let pose = self
            .spawn_ground_pose(
                template,
                house,
                Position::at_cell_center(cell),
                surface,
                None,
            )
            .expect("preflighted point");
        if self.rules.templates()[template.0 as usize]
            .locomotor
            .is_some()
        {
            self.emit_projectile(pose, template, house, origin)
                .expect("validated independent projectile");
            return;
        }
        let id = self
            .register_spawn(template, house, pose)
            .expect("reserved point");
        self.spawn_topology_as_with_lease(id, template, pose.position, false, None);
        if self.presentation.is_some() {
            self.record_presentation(crate::PresentationEvent::Emitted {
                entity: self.registry.id(id).expect("emitted entity"),
                template,
                pose,
            });
        }
        queue.push(Event {
            bucket: Some(Bucket::Spawn),
            subject: SlotTarget::Entity(id),
            source: event.entity(),
            caster_house: Some(house),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: event.depth + 1,
            sequence_parent: event.sequence_parent,
        });
    }

    pub(super) fn emit_at(
        &self,
        event: Event,
        rule: EffectOrigin,
        config: (ActorSelector, TemplateId, u8, u8, u8, Option<ActorSelector>),
        writes: &mut Vec<PendingWrite>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let (actor, template, radius, tries, gap, from) = config;
        // Snapshot before commit. The parent can die in the same bucket.
        let launch = if let Some(selector) = from {
            let Some(pose) = self.event_pose(event, selector) else {
                return Ok(());
            };
            let parent = event.entity().filter(|&e| self.is_alive_slot(e));
            let prior = parent
                .and_then(|e| self.entities.vector_bodies.get(e.slot))
                .and_then(|body| body.launcher);
            Some(crate::projectile::EmissionOrigin {
                pose,
                source: prior.map_or(parent, |p| p.source),
                firepower: prior.map_or(1_i64 << 32, |p| p.firepower),
            })
        } else {
            None
        };
        let bad = (rule, DiagnosticKind::InvalidAbilityTarget);
        let target @ SlotTarget::House(_) = self
            .actor_target(event, ActorSelector::OwnerHouse)
            .ok_or(bad)?
        else {
            return Err(bad);
        };
        let (origin, surface) = if actor == ActorSelector::TargetCell {
            if let Some(t) = event.target_surface {
                (t.node.cell, t.node.surface)
            } else {
                (event.target_cell.ok_or(bad)?, engine_map::SurfaceId(0))
            }
        } else {
            let pose = self
                .spatial_pose_slot(event.entity().ok_or(bad)?)
                .ok_or(bad)?;
            (
                pose.position.cell_floor(),
                engine_map::SurfaceId(pose.surface_id),
            )
        };
        let map = self.map.as_ref().ok_or(bad)?;
        // Template numbering changes when unrelated objects are registered.
        // Sample from the actual field location and issuing event instead.
        let cell_key = (u64::from(origin.x as u32) << 32) | u64::from(origin.y as u32);
        let salt = engine_math::mix_u64(cell_key) ^ u64::from(surface.0);
        let mut random = conditions::event_entropy(self.frame, event, salt);
        let mut offset = || {
            random = engine_math::mix_u64(random);
            (random % (2 * u64::from(radius) + 1)) as i32 - i32::from(radius)
        };
        let gap = i32::from(gap);
        'sample: for _ in 0..tries {
            let cell = CellCoord {
                x: origin.x.saturating_add(offset()),
                y: origin.y.saturating_add(offset()),
            };
            let node = engine_map::SurfaceNode { cell, surface };
            if map.surface_cell(node).is_none() || !self.surface_enabled(node) {
                continue;
            }
            for dx in (1 - gap)..gap {
                let rem = gap - dx.abs();
                for dy in (1 - rem)..rem {
                    let near = CellCoord {
                        x: cell.x.saturating_add(dx),
                        y: cell.y.saturating_add(dy),
                    };
                    let entries = self.nonexclusive.entries(engine_map::SurfaceNode {
                        cell: near,
                        surface,
                    });
                    spend_effect_work(&mut budget.effects, 1 + entries.len(), rule)?;
                    if entries
                        .iter()
                        .any(|&id| self.template_slot(id) == Some(template))
                    {
                        continue 'sample;
                    }
                }
            }
            if gap > 0 {
                spend_effect_work(&mut budget.effects, writes.len(), rule)?;
                if writes.iter().any(|w| {
                    let Write::Emit(other, point, layer, _) = w.op else {
                        return false;
                    };
                    other == template
                        && layer == surface.0
                        && point
                            .x
                            .abs_diff(cell.x)
                            .saturating_add(point.y.abs_diff(cell.y))
                            < gap as u32
                }) {
                    continue;
                }
            }
            writes.push(PendingWrite {
                target,
                op: Write::Emit(template, cell, surface.0, launch),
                event,
                rule,
                damage_origin: None,
            });
            return Ok(());
        }
        if radius == 0 {
            return Err(bad);
        }
        Ok(())
    }
}
