// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A manifest is atomic. Accept identical shapes for authored and packaged rules.
use super::*;

impl TypedTables {
    pub(crate) fn invalid_spawn_effect(&self) -> Option<(&'static str, usize)> {
        let entries = self
            .events
            .iter()
            .enumerate()
            .map(|(i, v)| ("Event", i, v.effects.as_slice()))
            .chain(
                self.cast_steps
                    .iter()
                    .enumerate()
                    .map(|(i, v)| ("CastStep", i, v.effects.as_slice())),
            )
            .chain(self.abilities.iter().enumerate().flat_map(|(i, v)| {
                [
                    ("Ability", i, v.effects.as_slice()),
                    ("Ability", i, v.eject_effect.as_slice()),
                ]
            }))
            .chain(
                self.effects
                    .iter()
                    .enumerate()
                    .map(|(i, v)| ("Effect", i, v.op.as_slice())),
            )
            .chain(
                self.data_links
                    .iter()
                    .enumerate()
                    .map(|(i, v)| ("DataLink", i, v.apply_to_child.as_slice())),
            );
        for (kind, index, effects) in entries {
            if effects.iter().any(|&op| !self.valid_spawn_effect(op)) {
                return Some((kind, index));
            }
        }
        None
    }
    fn valid_spawn_effect(&self, op: EffectOp) -> bool {
        match op {
            EffectOp::ReleaseAirborne(_, id, offset) => {
                (0..=1_i64 << 32).contains(&offset)
                    && self.locomotors.get(id.0 as usize).is_some_and(|l| {
                        l.mode == Some(LocomotorMode::Ballistic)
                            && l.speed_per_tick.is_some_and(|v| v > 0)
                            && l.vector_motion.as_ref().is_some_and(|v| {
                                v.ground_contact == GroundContactPolicy::LandToGrid
                            })
                    })
            }
            EffectOp::EmitAt(a, t, r, n, g, from) => {
                matches!(a, ActorSelector::TargetCell | ActorSelector::Self_)
                    && from.is_none_or(|v| {
                        matches!(
                            v,
                            ActorSelector::Self_
                                | ActorSelector::Source
                                | ActorSelector::Target
                                | ActorSelector::FootprintCenter
                        )
                    })
                    && r <= 64
                    && (1..=32).contains(&n)
                    && g <= 16
                    && self.entities.get(t.0 as usize).is_some_and(|d| {
                        (match d.locomotor {
                            None => from.is_none() && d.occupancy == CellOccupancy::NonExclusive,
                            Some(id) => {
                                g == 0
                                    && self.locomotors.get(id.0 as usize).is_some_and(|l| {
                                        l.mode == Some(LocomotorMode::Ballistic)
                                            && l.vector_motion.as_ref().is_some_and(|p| {
                                                p.launch.hold.is_none()
                                                    && !p.tracking.enabled()
                                                    && (from.is_some() || p.launch_offset.2 > 0)
                                            })
                                    })
                            }
                        }) && !d.blueprint
                            && d.footprint.len() <= 1
                            && d.production_limit.is_none()
                    })
            }
            EffectOp::SendFlight(t, child, count, passes) => {
                (1..=254).contains(&passes)
                    && self.entities.get(t.0 as usize).is_some_and(|host| {
                        !host.blueprint
                            && host
                                .locomotor
                                .and_then(|id| self.locomotors.get(id.0 as usize))
                                .is_some_and(|p| {
                                    p.mode == Some(LocomotorMode::Flight)
                                        && p.speed_per_tick.is_some_and(|v| v > 0)
                                        && p.vector_motion
                                            .as_ref()
                                            .is_some_and(|m| !m.lands_when_idle())
                                })
                            && match child {
                                None => count == 0 && passes == 1,
                                Some(c) => {
                                    (1..=64).contains(&count)
                                        && self.entities.get(c.0 as usize).is_some_and(|d| {
                                            !d.blueprint
                                                && d.footprint.len() <= 1
                                                && d.locomotor.is_none_or(|id| {
                                                    self.locomotors.get(id.0 as usize).is_some_and(
                                                        |p| p.mode == Some(LocomotorMode::Ground),
                                                    )
                                                })
                                                && d.cargo_size
                                                    <= host.container_size_limit.unwrap_or(u16::MAX)
                                                && host.slot_cost(d.cargo_size) * usize::from(count)
                                                    <= usize::from(
                                                        host.container_capacity.unwrap_or(0),
                                                    )
                                        })
                                }
                            }
                    })
            }
            _ => true,
        }
    }
}
