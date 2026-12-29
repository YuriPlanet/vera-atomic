// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve identity independently of fog coverage, concealment and control.
use super::*;
use engine_schema::AppearanceSource;

impl Sim {
    fn actual_face(&self, entity: SlotHandle) -> Option<ObservedIdentity> {
        Some(ObservedIdentity {
            template: self.template_slot(entity)?,
            owner: Some(self.owner_slot(entity)?),
        })
    }

    pub(super) fn active_face(&self, entity: SlotHandle) -> Option<ObservedIdentity> {
        let face = *self.entities.appearances.get(entity.slot)?;
        let def = self.rules.templates()[self.template_slot(entity)?.0 as usize].identity;
        if def.stationary_only && !self.navigation_idle(entity)
            || def
                .exposed_tag
                .is_some_and(|tag| self.has_tag_slot(SlotTarget::Entity(entity), tag))
        {
            return None;
        }
        Some(face)
    }

    /// Capture before any write in this bucket. Missing bindings must neither
    /// erase an old value nor start following a later occupant of the slot.
    pub(crate) fn sample_appearance(
        &self,
        event: Event,
        target: ActorSelector,
        source: AppearanceSource,
        member: Option<SlotHandle>,
    ) -> Option<(SlotHandle, Option<ObservedIdentity>)> {
        let resolve = |actor| {
            if actor == ActorSelector::Target
                && let Some(entity) = member
            {
                return self
                    .is_alive_slot(entity)
                    .then_some(SlotTarget::Entity(entity));
            }
            self.actor_target(event, actor)
        };
        let entity = |a| match resolve(a)? {
            SlotTarget::Entity(id) => Some(id),
            _ => None,
        };
        let recipient = entity(target)?;
        let face = match source {
            AppearanceSource::Clear => None,
            AppearanceSource::Copy(a) => {
                let origin = entity(a)?;
                Some(
                    self.active_face(origin)
                        .or_else(|| self.actual_face(origin))?,
                )
            }
            AppearanceSource::Template(template, selector) => {
                let owner = match selector {
                    None => None,
                    Some(a) => Some(match resolve(a)? {
                        SlotTarget::Entity(e) => self.owner_slot(e)?,
                        SlotTarget::House(h) => h,
                        _ => return None,
                    }),
                };
                Some(ObservedIdentity { template, owner })
            }
        };
        Some((recipient, face))
    }

    pub(super) fn sensor_enabled(
        &self,
        sensor: SlotHandle,
        def: &EntityDef,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.topology_blueprint_pending(sensor) {
            return Ok(false);
        }
        let Some(id) = def.identity.active_condition else {
            return Ok(true);
        };
        self.target_condition(
            Event::pair(sensor, self.owner_slot(sensor), sensor),
            Condition::Ref(id),
            budget,
        )
    }

    fn auto_target_eligible(
        &self,
        owner: HouseId,
        exempt: impl FnOnce(engine_schema::TagId) -> bool,
    ) -> bool {
        self.rules
            .diplomacy
            .and_then(|d| d.auto_target_exempt_tag)
            .is_none_or(|tag| !self.has_tag_slot(SlotTarget::House(owner), tag) && !exempt(tag))
    }

    fn identified_auto_target(
        &self,
        observer: HouseId,
        target: SlotHandle,
        owner: HouseId,
    ) -> bool {
        if !self.auto_target_eligible(owner, |tag| {
            self.has_tag_slot(SlotTarget::Entity(target), tag)
        }) {
            return false;
        }
        let Some(delay) = self
            .rules
            .diplomacy
            .map(|d| d.auto_target_lease_delay)
            .filter(|&n| n != 0)
        else {
            return true;
        };
        if let Some(&crate::world::owner::Ownership::Lease {
            original, since, ..
        }) = self.entities.ownership.get(target.slot)
        {
            return self.frame.saturating_sub(since) >= u64::from(delay)
                || self.house_setup[original.0 as usize].alliance
                    != self.house_setup[observer.0 as usize].alliance;
        }
        true
    }
    pub(crate) fn access_for_slot(
        &self,
        observer: HouseId,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<VisibilityAccess, ()> {
        let Some(owner) = self.owner_slot(target) else {
            return Ok(VisibilityAccess::default());
        };
        let Some(setup) = self.house_setup.get(observer.0 as usize) else {
            return Ok(VisibilityAccess::default());
        };
        let tracking = self.tracking_permitted_slot(observer, target, budget)?;
        if !tracking || !self.position_visible(observer, target) {
            return Ok(VisibilityAccess {
                tracking,
                ..Default::default()
            });
        }
        let mut access = VisibilityAccess {
            visible: true,
            identified: true,
            appearance: self.actual_face(target),
            controllable: owner == observer && !self.orders_blocked(target),
            manual_attack: !self.on_exit_track(target),
            auto_attack: !self.on_exit_track(target)
                && self.identified_auto_target(observer, target, owner),
            tracking,
        };
        if self.house_setup[owner.0 as usize].alliance == setup.alliance {
            return Ok(access);
        }
        let Some(face) = self.active_face(target) else {
            return Ok(access);
        };
        let policy = self.rules.templates()
            [self.entities.templates[target.slot as usize].0 as usize]
            .identity;
        if let Some(tag) = policy.detector_tag
            && let Some(pose) = self.spatial_pose_slot(target)
            && self.detected(Detection::Identity(observer), pose, tag, budget)?
        {
            return Ok(access);
        }
        // A hostile uniform still looks like a threat to a third side.
        // A flash reveals the image, not the right to acquire a new lock.
        let hostile = face
            .owner
            .filter(|h| self.house_setup[h.0 as usize].alliance != setup.alliance);
        // Only the displayed template's public defaults are known. Do not
        // probe mutable tags on the original unit or the impersonator.
        access.auto_attack = !self.on_exit_track(target)
            && hostile.is_some_and(|h| {
                self.auto_target_eligible(h, |tag| {
                    self.rules.templates()[face.template.0 as usize]
                        .tags
                        .contains(&tag)
                })
            });
        if !policy
            .blink_tag
            .is_some_and(|tag| self.has_tag_slot(SlotTarget::Entity(target), tag))
        {
            access.appearance = Some(face);
            access.identified = false;
            access.manual_attack =
                !self.on_exit_track(target) && (policy.manual_attack || hostile.is_some());
        }
        Ok(access)
    }

    pub(crate) fn identity_permits_attack(
        &self,
        observer: HouseId,
        shooter: SlotHandle,
        target: SlotHandle,
        manual: bool,
        work: &mut usize,
    ) -> Result<bool, ()> {
        if self.on_exit_track(target) {
            return Ok(false);
        }
        if self.entities.appearances.get(target.slot).is_none() {
            return Ok(self.visible_to_slot(observer, target, work)?
                && (manual
                    || self
                        .owner_slot(target)
                        .is_some_and(|h| self.identified_auto_target(observer, target, h))));
        }
        let access = self.access_for_slot(observer, target, work)?;
        if !access.visible {
            return Ok(false);
        }
        let allowed = if manual {
            access.manual_attack
        } else {
            access.auto_attack
        };
        // A personal sensor can resolve a different owner from the one visible
        // to the house. Never test the real owner's exemption through a disguise.
        if allowed
            && (manual
                || self.rules.diplomacy.is_none_or(|d| {
                    d.auto_target_exempt_tag.is_none() && d.auto_target_lease_delay == 0
                }))
        {
            return Ok(true);
        }
        let Some(tag) = self.rules.templates()
            [self.entities.templates[target.slot as usize].0 as usize]
            .identity
            .detector_tag
        else {
            return Ok(allowed);
        };
        if !self.has_tag_slot(SlotTarget::Entity(shooter), tag) {
            return Ok(allowed);
        }
        let def =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        if !self.sensor_enabled(shooter, def, work)? {
            return Ok(allowed);
        }
        Ok(manual
            || self
                .owner_slot(target)
                .is_some_and(|h| self.identified_auto_target(observer, target, h)))
    }

    /// Additional local sensor permission for manual targeting. Does not
    /// authorize a shot without range, allegiance and weapon validation.
    pub fn manual_attack_permitted(
        &self,
        observer: HouseId,
        shooter: EntityId,
        target: EntityId,
        budget: &mut usize,
    ) -> Result<bool, VisibilityError> {
        let id = |entity| {
            self.registry
                .get(entity)
                .ok_or(VisibilityError::InvalidObserverOrEntity)
        };
        let shooter = id(shooter)?;
        let target = id(target)?;
        if self.house_setup.get(observer.0 as usize).is_none() {
            return Err(VisibilityError::InvalidObserverOrEntity);
        }
        if self.owner_slot(shooter) != Some(observer) {
            return Ok(false);
        }
        self.identity_permits_attack(observer, shooter, target, true, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)
    }
}
