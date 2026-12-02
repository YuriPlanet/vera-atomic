// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub fn cast_session(&self, caster: EntityId) -> Option<CastSnapshot> {
        let handle = self.registry.get(caster)?;
        let s = self.abilities.session(handle)?;
        let captured = s
            .captured
            .iter()
            .filter_map(|&(entity, x, y)| self.registry.id(entity).map(|id| (id, x, y)))
            .collect();
        Some(CastSnapshot {
            id: s.id,
            caster,
            house: s.house,
            ability: s.ability,
            stage: s.stage,
            phase: if s.charging() {
                CastPhase::Charging
            } else if s.selection.is_some() {
                CastPhase::Resolving
            } else {
                CastPhase::WaitingForTarget
            },
            charged_frames: (s.clock.progress_at(self.frame) / crate::work_clock::WORK_PER_FRAME)
                as u64,
            charge_frames: s.clock.duration(),
            paid: s.paid,
            captured,
            selected: s.selection.map(|s| s.public),
        })
    }
}
