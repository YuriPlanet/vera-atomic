// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Edge ingress and an indivisible manifest. Capacity and event reservations
//! precede all allocations, including publication of the carrier itself.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Flight {
    pub host: TemplateId,
    pub member: Option<TemplateId>,
    pub count: u16,
    pub passes: u8,
    pub target: CellCoord,
    pub entry: CellCoord,
    pub exit: CellCoord,
}
impl Write {
    pub(super) fn births(self) -> usize {
        match self {
            Self::Emit(..) | Self::Launch(..) | Self::PlaceEntity(_, Some(_)) => 1,
            Self::Flight(f) => 1 + usize::from(f.count),
            _ => 0,
        }
    }
}

impl Sim {
    pub(crate) fn in_pass_range(&self, id: SlotHandle, radius: u16) -> bool {
        let Some(goal) = self
            .entities
            .vector_bodies
            .get(id.slot)
            .and_then(|b| b.waypoints()?.pass)
        else {
            return false;
        };
        let Some(pos) = self.position_slot(id) else {
            return false;
        };
        let point = Position::at_cell_center(goal.target);
        let x = i128::from(point.x.to_bits()) - i128::from(pos.x.to_bits());
        let y = i128::from(point.y.to_bits()) - i128::from(pos.y.to_bits());
        let r = i128::from(radius) << 32;
        x.abs() <= r && y.abs() <= r && x * x + y * y <= r * r
    }
    pub(super) fn prepare_flight(
        &self,
        flight: &mut Flight,
        rule: EffectOrigin,
        budget: &mut DerivedBudget,
    ) -> BucketResult {
        let invalid = (rule, DiagnosticKind::InvalidAbilityTarget);
        let map = self.map.as_ref().ok_or(invalid)?;
        if map.is_playable(flight.target) != Some(true) {
            return Err(invalid);
        }
        // Follow the longest unobstructed axis through the target. Never use the
        // rectangle of the backing array as a substitute for the playable region.
        let mut entry = flight.target;
        let mut edges = [flight.target; 4];
        let mut edge = 0;
        let mut best = 0;
        for (i, (dx, dy)) in [(-1, 0), (0, -1), (1, 0), (0, 1)].into_iter().enumerate() {
            let mut cell = flight.target;
            let mut length = 0;
            loop {
                budget.spend_topology(1, rule)?;
                let Some((x, y)) = cell.x.checked_add(dx).zip(cell.y.checked_add(dy)) else {
                    break;
                };
                let next = CellCoord { x, y };
                if map.is_playable(next) != Some(true) {
                    break;
                }
                length += 1;
                cell = next;
            }
            edges[i] = cell;
            if length > best {
                entry = cell;
                best = length;
                edge = i;
            }
        }
        if best == 0
            || self
                .air_spawn_pose(flight.host, Position::at_cell_center(entry))
                .is_none()
        {
            return Err(invalid);
        }
        flight.entry = entry;
        flight.exit = edges[(edge + 2) % 4];
        for _ in 0..=flight.count {
            budget.reserve(rule)?;
        }
        Ok(())
    }

    pub(super) fn commit_flight(
        &mut self,
        group: Flight,
        house: HouseId,
        event: Event,
        queue: &mut Vec<Event>,
    ) {
        let start = Position::at_cell_center(group.entry);
        let pose = self
            .air_spawn_pose(group.host, start)
            .expect("checked flight origin");
        let host = self
            .register_spawn(group.host, house, pose)
            .expect("reserved carrier");
        self.commit_prepared_air_movement(host, group.exit, None);
        // An entity-directed pass uses the ordinary, generation-checked attack
        // order. Cell-only passes never acquire an implicit combat target.
        if event.target_cell.is_none()
            && let Some(target) = event.target
            && self.template_has_weapon(group.host)
            && self.hostile_attack_pair(host, target)
        {
            self.entities.force_attack.insert(
                host.slot,
                crate::weapons::ForceTarget::HostileEntity(target),
            );
        }
        let body = self
            .entities
            .vector_bodies
            .get_mut(host.slot)
            .expect("airborne");
        body.waypoints_mut().expect("flight route").pass = Some(crate::vector_body::PassRoute {
            target: group.target,
            return_edge: group.entry,
            limit: group.passes,
            remaining: group.passes,
        });
        let dx = i64::from((group.exit.x - group.entry.x).signum());
        let dy = i64::from((group.exit.y - group.entry.y).signum());
        let speed = self.rules.locomotors[body.profile.0 as usize]
            .speed_per_tick
            .expect("validated flight speed");
        body.motion.facing = crate::vector_motion::Vector3 {
            x: dx << 32,
            y: dy << 32,
            z: 0,
        };
        body.motion.velocity = crate::vector_motion::Vector3 {
            x: dx * speed,
            y: dy * speed,
            z: 0,
        };
        body.ground_facing = crate::vector_motion::vector_facing(body.motion.facing, 0);
        let mut emit = |entity| {
            queue.push(Event {
                bucket: Some(Bucket::Spawn),
                subject: SlotTarget::Entity(entity),
                source: event.entity(),
                caster_house: Some(house),
                target: None,
                target_cell: None,
                target_surface: None,
                depth: event.depth + 1,
                sequence_parent: event.sequence_parent,
            })
        };
        emit(host);
        if let Some(template) = group.member {
            for _ in 0..group.count {
                let child = self
                    .register_birth(template, house, pose, None, Some(host), false)
                    .expect("reserved member");
                emit(child);
            }
        }
    }
}
