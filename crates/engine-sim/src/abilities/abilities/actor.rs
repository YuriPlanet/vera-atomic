// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// The subject of a cast is distinct from the authenticated command issuer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub enum AbilityCaster<E = EntityId> {
    Entity(E),
    House(HouseId),
}
impl<E> From<E> for AbilityCaster<E> {
    fn from(value: E) -> Self {
        Self::Entity(value)
    }
}
impl<E: Copy> AbilityCaster<E> {
    pub fn entity(self) -> Option<E> {
        match self {
            Self::Entity(e) => Some(e),
            Self::House(_) => None,
        }
    }
    pub(crate) fn resolve<T>(self, f: impl FnOnce(E) -> Option<T>) -> Option<AbilityCaster<T>> {
        Some(match self {
            Self::Entity(e) => AbilityCaster::Entity(f(e)?),
            Self::House(h) => AbilityCaster::House(h),
        })
    }
}

pub(crate) type CastActor = AbilityCaster<SlotHandle>;
impl CastActor {
    pub(crate) fn from_target(target: SlotTarget) -> Option<Self> {
        match target {
            SlotTarget::Entity(e) => Some(Self::Entity(e)),
            SlotTarget::House(h) => Some(Self::House(h)),
            _ => None,
        }
    }

    // The first MAX_PLAYERS entries belong exclusively to validated houses.
    pub(crate) fn index(self) -> u32 {
        match self {
            Self::Entity(e) => MAX_PLAYERS + e.slot,
            Self::House(h) => h.0,
        }
    }
    pub(crate) fn target(self) -> SlotTarget {
        match self {
            Self::Entity(e) => SlotTarget::Entity(e),
            Self::House(h) => SlotTarget::House(h),
        }
    }
    pub(crate) fn owner(self, sim: &Sim) -> Option<HouseId> {
        match self {
            Self::Entity(e) => sim.owner_slot(e),
            Self::House(h) => (h.0 < sim.houses.len() as u32).then_some(h),
        }
    }
    pub(crate) fn live(self, sim: &Sim) -> bool {
        match self {
            Self::Entity(e) => sim.is_alive_slot(e),
            Self::House(h) => h.0 < sim.houses.len() as u32,
        }
    }
    pub(crate) fn public(self, sim: &Sim) -> Option<AbilityCaster> {
        self.resolve(|e| sim.registry.id(e))
    }
    pub(crate) fn hash_into(self, h: &mut crate::hash::Fnv) {
        match self {
            Self::Entity(e) => {
                h.u32(e.slot);
                h.u32(e.generation)
            }
            Self::House(id) => {
                h.u32(u32::MAX);
                h.u32(id.0)
            }
        }
    }
}
impl crate::slot_deadline::DirectSlot for CastActor {
    fn slot(self) -> usize {
        self.index() as usize
    }
}
impl Sim {
    pub(crate) fn has_cast_authority(&self, actor: CastActor, id: AbilityId) -> bool {
        match actor {
            CastActor::Entity(e) => {
                !self.awaiting_delivery(e)
                    && self.template_slot(e).is_some_and(|t| {
                        self.rules.templates()[t.0 as usize].abilities.contains(&id)
                    })
            }
            CastActor::House(house) => self.rules.abilities.get(id.0 as usize).is_some_and(|d| {
                d.activation.subject == engine_schema::AbilitySubject::House
                    && d.activation
                        .grant_tag
                        .is_none_or(|tag| self.has_tag_slot(SlotTarget::House(house), tag))
            }),
        }
    }
    pub(crate) fn resolve_caster(&self, id: AbilityCaster) -> Option<CastActor> {
        let actor = id.resolve(|e| self.registry.get(e))?;
        actor.live(self).then_some(actor)
    }
}

impl AbilityCaster {
    pub fn scope(self) -> ScopeTarget {
        match self {
            Self::Entity(e) => ScopeTarget::Entity(e),
            Self::House(h) => ScopeTarget::House(h),
        }
    }
}
