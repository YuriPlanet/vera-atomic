// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::topology::TopologyOp;

impl Sim {
    /// A recognized no-op must never fall through to scalar effect execution.
    pub(super) fn collect_topology(
        &self,
        event: Event,
        rule: EffectOrigin,
        effect: Effect,
        writes: &mut Vec<PendingWrite>,
    ) -> bool {
        let op = match effect {
            Effect::EnterContainer(actor, host) | Effect::AttachEntity(actor, host) => {
                match (
                    self.actor_target(event, actor),
                    self.actor_target(event, host),
                ) {
                    (Some(SlotTarget::Entity(entity)), Some(SlotTarget::Entity(host))) => {
                        if matches!(effect, Effect::EnterContainer(..)) {
                            TopologyOp::Enter { entity, host }
                        } else {
                            TopologyOp::Attach { entity, host }
                        }
                    }
                    _ => return true,
                }
            }
            Effect::ReleaseAirborne(actor, profile, offset) => {
                let Some(SlotTarget::Entity(host)) = self.actor_target(event, actor) else {
                    return true;
                };
                let Some(&entity) = self.container_children(host).first() else {
                    return true;
                };
                TopologyOp::Release {
                    entity,
                    profile,
                    offset,
                }
            }
            Effect::ExitContainer(actor, _)
            | Effect::DetachEntity(actor, _)
            | Effect::PlaceBlueprint(actor) => {
                let Some(SlotTarget::Entity(entity)) = self.actor_target(event, actor) else {
                    return true;
                };
                match effect {
                    Effect::ExitContainer(_, stay) => TopologyOp::Exit { entity, stay },
                    Effect::DetachEntity(_, stay) => TopologyOp::Detach { entity, stay },
                    _ => TopologyOp::Place { entity },
                }
            }
            Effect::PlaceBlueprintAt(actor, engine_schema::DestinationSelector::TargetCell) => {
                let (Some(SlotTarget::Entity(entity)), Some(cell)) =
                    (self.actor_target(event, actor), event.target_cell)
                else {
                    return true;
                };
                TopologyOp::PlaceAt { entity, cell }
            }
            _ => return false,
        };

        writes.push(PendingWrite {
            target: SlotTarget::Entity(op.entity()),
            op: Write::Topology(op),
            rule,
            event,
            damage_origin: None,
        });
        true
    }
}
