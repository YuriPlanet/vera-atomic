// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::SessionHost;
use engine_render_proto::{
    Handle,
    inspection::{EntityInspection, TraceRecord, TraceSubject},
};
use engine_schema::{CounterId, ModifierKind, Scope, TagId};
use engine_sim::{AbilityTarget, EntityId, RuleTraceEvent, ScopeTarget};

impl SessionHost {
    /// Read-only projectile altitude in Q32.32 cells; non-projectiles have no value.
    pub fn projectile_altitude(&self, handle: Handle) -> Option<i64> {
        self.sim
            .projectile_altitude(EntityId::from_wire(handle.0)?)
            .map(|height| height.to_bits())
    }

    pub fn set_inspection_enabled(&mut self, enabled: bool) {
        self.sim.set_rule_trace_enabled(enabled);
    }

    pub fn inspection_trace(
        &self,
    ) -> (
        usize,
        impl ExactSizeIterator<Item = TraceRecord<RuleTraceEvent>> + '_,
    ) {
        let handle = |entity: EntityId| Handle(entity.to_wire());
        let records = self.sim.rule_trace().iter().map(move |record| {
            let subject = record.context.subject.map(|subject| match subject {
                ScopeTarget::Entity(entity) => TraceSubject::Entity(handle(entity)),
                ScopeTarget::House(house) => TraceSubject::House(house.0),
                ScopeTarget::Ally(alliance) => TraceSubject::Alliance(alliance.0),
                ScopeTarget::Side(side) => TraceSubject::Side(side.0),
                ScopeTarget::Global => TraceSubject::Global,
            });
            let target = record.context.target.or(match record.event {
                RuleTraceEvent::Stage { target, .. } => target,
                RuleTraceEvent::Select {
                    target: AbilityTarget::Entity(entity),
                    ..
                } => Some(entity),
                _ => None,
            });
            TraceRecord {
                frame: record.frame,
                bucket: record.context.bucket,
                subject,
                source: record.context.source.map(handle),
                target: target.map(handle),
                event: record.event,
            }
        });
        (self.sim.rule_trace_dropped(), records)
    }

    pub fn inspect_entity(&self, handle: Handle) -> Option<EntityInspection<ModifierKind>> {
        let entity = EntityId::from_wire(handle.0)?;
        let template = self.sim.template(entity)?;
        let house = self.sim.owner(entity)?;
        let subject = ScopeTarget::Entity(entity);
        let tags = (0..self.rules.tag_count() as u32)
            .filter(|&tag| self.sim.has_tag(subject, TagId(tag)))
            .collect();
        let counters = self
            .rules
            .counters()
            .iter()
            .enumerate()
            .filter(|(_, def)| def.scope == Scope::Entity)
            .filter_map(|(id, _)| {
                self.sim
                    .counter(subject, CounterId(id as u32))
                    .map(|value| (id as u32, value))
            })
            .collect();
        let statuses = self
            .sim
            .active_statuses(entity)
            .map(|status| status.0)
            .collect();
        let modifiers_q32 = [
            ModifierKind::WeaponDamage,
            ModifierKind::DamageTaken,
            ModifierKind::MoveSpeed,
            ModifierKind::AttackSpeed,
            ModifierKind::Range,
            ModifierKind::BuildSpeed,
            ModifierKind::RechargeSpeed,
        ]
        .into_iter()
        .map(|kind| {
            (
                kind,
                self.sim
                    .modifier_factor(entity, kind)
                    .expect("live observation handle"),
            )
        })
        .collect();
        Some(EntityInspection {
            entity: handle,
            template: template.0,
            house: house.0,
            tags,
            counters,
            statuses,
            modifiers_q32,
        })
    }
}
