// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use subscriptions::Dependency;

impl WatchState {
    pub(crate) fn observes(&self) -> bool {
        self.index.sight.is_some()
    }

    fn change(&mut self, dep: Dependency, target: SlotTarget) {
        if self.index.gates.binary_search(&dep).is_ok() {
            match target {
                SlotTarget::Entity(e) => self.inputs.dirty.set(e.slot as usize, true),
                SlotTarget::House(h) => self.inputs.sensor_changes |= 1u32 << h.0,
                SlotTarget::Global => self.inputs.sensor_changes = u32::MAX,
                _ => (),
            }
        }
        if self.index.affected(dep).is_empty() {
            return;
        }
        if self.inputs.changes.len() >= MAX_WORK {
            self.inputs
                .overflow
                .get_or_insert(self.index.rules[self.index.affected(dep)[0].1].id);
        } else {
            self.inputs.changes.push((dep, target));
        }
    }

    pub(crate) fn tag(&mut self, target: SlotTarget, id: TagId) {
        self.change(Dependency::Tag(id), target);
        // Live tags also drive concealment and identity, independently of
        // the condition controlling the detector.
        if self.index.sight.is_some()
            && let SlotTarget::Entity(e) = target
        {
            self.inputs.dirty.set(e.slot as usize, true);
        }
    }

    pub(crate) fn owned(&mut self, h: HouseId, id: TagId) {
        self.change(Dependency::Owned(id), SlotTarget::House(h));
    }

    pub(crate) fn counter(&mut self, target: SlotTarget, id: CounterId) {
        self.change(Dependency::Counter(id), target);
    }

    fn transition(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        old: Option<Place>,
        new: Option<Place>,
        rules: &Rules,
    ) {
        if !self.index.instant || old == new {
            return;
        }
        for (point, edge, other) in [(old, WatchEdge::Leave, new), (new, WatchEdge::Enter, old)] {
            let Some(place) = point else { continue };
            for idx in self.index.at(point) {
                let rule = self.index.rules[idx];
                if self.work == 0 {
                    self.inputs.overflow.get_or_insert(rule.id);
                    return;
                }
                self.work -= 1;
                let def = &rules.rules()[rule.id.0 as usize];
                if rule.spec.edge == edge
                    && rule.contains(place)
                    && !other.is_some_and(|p| rule.contains(p))
                    && (def.global || def.templates.contains(&template))
                {
                    self.inputs.cross(
                        rule,
                        Key {
                            rule: idx,
                            subject: SlotTarget::Entity(entity),
                            contact: None,
                        },
                        place,
                    );
                }
            }
        }
    }

    fn observe_path(
        &mut self,
        entity: SlotHandle,
        template: TemplateId,
        old: Option<Place>,
        new: Option<Place>,
        via: &[Option<CellCoord>],
        rules: &Rules,
    ) {
        if !self.index.spatial {
            return;
        }
        let i = entity.slot as usize;
        if let Some(p) = old
            && old != new
        {
            self.index.leave_region(i, p, new);
        }
        self.index.update_contacts(i, old, new);
        self.inputs.dirty.set(i, true);
        if self.index.instant {
            let mut last = old;
            if let Some(plane) = old {
                for &cell in via.iter().flatten() {
                    let p = Some(Place { cell, ..plane });
                    self.transition(entity, template, last, p, rules);
                    last = p;
                }
            }
            self.transition(entity, template, last, new, rules);
        }
    }
}

impl Sim {
    pub(crate) fn watch_pose(
        &mut self,
        entity: SlotHandle,
        from: Option<SpatialPose>,
        to: Option<SpatialPose>,
        via: &[Option<CellCoord>],
    ) {
        let Some(watches) = self.watches.as_mut() else {
            return;
        };
        let id = self.entities.templates[entity.slot as usize];
        let (old, new) = (from.map(Place::from), to.map(Place::from));
        watches.observe_path(entity, id, old, new, via, &self.rules);
        if watches.index.sight.is_some() {
            let w = watches;
            w.index.volatile.set(
                entity.slot as usize,
                new.is_some() && w.index.volatile_templates.contains(id.0 as usize),
            );
            w.index.sensors.set(
                entity.slot as usize,
                new.is_some()
                    && self.rules.templates()[id.0 as usize]
                        .identity
                        .active_condition
                        .is_some(),
            );
            // The new extent is sampled once per dirty slot at frame end.
            // Only the previously occupied chunk can otherwise be lost.
            if let Some(prior) = from
                && old.and_then(|p| w.index.chunk(p)) != new.and_then(|p| w.index.chunk(p))
            {
                self.watch_sensor_removal(id, prior);
            }
        }
    }

    pub(crate) fn watch_sensor_removal(&mut self, id: TemplateId, pose: SpatialPose) {
        if self
            .watches
            .as_ref()
            .is_some_and(|w| w.index.sight.is_some())
            && let Some(r) = self.watch_detector_radius(id)
        {
            let w = self.watches.as_mut().unwrap();
            w.index.sensor_changed(
                &mut w.inputs.cells,
                &mut w.inputs.overflow,
                &mut w.work,
                pose.into(),
                r,
            );
        }
    }
    pub(crate) fn watch_identity_change(&mut self, entity: SlotHandle) {
        if let Some(w) = self.watches.as_mut() {
            w.inputs.dirty.set(entity.slot as usize, true);
        }
    }

    pub(crate) fn watch_retire(&mut self, entity: SlotHandle, destroyed: bool) {
        if self.watches.is_none() {
            return;
        }
        let pose = self
            .spatial_pose_slot(entity)
            .filter(|_| !self.topology_blueprint_pending(entity));
        if let Some(mut w) = self.watches.take() {
            if destroyed
                && w.index.deaths
                && let Some(place) = pose.map(Place::from)
            {
                w.confirm_destruction(self, entity, place);
            }
            w.inputs.retired.push(entity);
            self.watches = Some(w);
        }
        self.watch_pose(entity, pose, None, &[]);
    }
}
