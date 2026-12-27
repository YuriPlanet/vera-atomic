// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl Sim {
    pub(super) fn collect_fog(
        &self,
        event: Event,
        rule: EffectOrigin,
        effect: Effect,
        bound_target: Option<SlotHandle>,
        writes: &mut Vec<PendingWrite>,
    ) -> BucketResult {
        let (selector, radius, duration, relation, beneficiary, if_hidden) = match effect {
            Effect::ExploreMap(actor, _) => (
                engine_schema::CellSelector::Actor(actor),
                0,
                0,
                None,
                Some(actor),
                false,
            ),
            Effect::RevealArea {
                center,
                radius,
                duration_frames,
                beneficiary,
                if_hidden,
            } => (
                center,
                radius,
                duration_frames,
                None,
                beneficiary,
                if_hidden,
            ),
            Effect::ShroudArea {
                center,
                radius,
                relation,
            } => (center, radius, 0, Some(relation), None, false),
            _ => unreachable!("non-vision effect in vision dispatch"),
        };

        if self.fog_mode().is_none() {
            return Ok(());
        }
        // A house can outlive its last source. A full-map operation never
        // uses the centre or radius, so it does not need a surviving entity.
        let house_map = matches!(effect, Effect::ExploreMap(actor, _)
            if matches!(self.actor_target(event, actor), Some(SlotTarget::House(_))));
        let center = if house_map {
            self.map
                .as_ref()
                .and_then(|map| map.bounds())
                .expect("enabled fog requires a bounded map")
                .min()
        } else {
            let Some(center) = self.resolve_cell_selector(event, selector, bound_target) else {
                return Ok(());
            };
            if self.map.as_ref().and_then(|map| map.cell(center)).is_none() {
                return Ok(());
            }
            center
        };
        let recipient = match beneficiary {
            None => event.house(self).or(event.caster_house),
            // OnFire is dispatched after damage. Use the committed owner even
            // if that shot destroyed its victim. Area bindings take precedence.
            Some(ActorSelector::Target) => match (bound_target, event.bucket) {
                (None, Some(Bucket::Fire(owner))) => owner,
                _ => bound_target
                    .or(event.target)
                    .and_then(|id| self.owner_slot(id)),
            },
            Some(actor) => match self.actor_target(event, actor) {
                Some(SlotTarget::Entity(id)) => self.owner_slot(id),
                Some(SlotTarget::House(house)) if house_map => Some(house),
                _ => None,
            },
        };
        let Some(owner) = recipient else {
            return Ok(());
        };
        if if_hidden && self.fog_at(owner, center) == Some(crate::FogCell::Visible) {
            return Ok(());
        }
        let house_mask = if let Some(relation) = relation {
            self.house_setup
                .iter()
                .enumerate()
                .fold(0_u32, |mask, (index, setup)| {
                    let other = HouseId(index as u32);
                    let actual = if other == owner {
                        engine_schema::Relation::Self_
                    } else if setup.alliance == self.house_setup[owner.0 as usize].alliance {
                        engine_schema::Relation::Ally
                    } else {
                        engine_schema::Relation::Enemy
                    };
                    if actual == relation {
                        mask | (1_u32 << index)
                    } else {
                        mask
                    }
                })
        } else {
            1_u32 << owner.0
        };
        if house_mask != 0 {
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::Fog(crate::FogOp {
                    house_mask,
                    center,
                    radius,
                    duration,
                    reveal: relation.is_none() && !matches!(effect, Effect::ExploreMap(_, false)),
                    full_map: matches!(effect, Effect::ExploreMap(..)),
                }),
                rule,
                event,
                damage_origin: None,
            });
        }
        Ok(())
    }
}
