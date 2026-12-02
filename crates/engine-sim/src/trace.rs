// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::abilities::CastExecution;
use engine_schema::AbilityId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleTraceRecord {
    pub frame: u64,
    pub event: RuleTraceEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleTraceEvent {
    Request {
        house: HouseId,
        caster: EntityId,
        ability: AbilityId,
    },
    Select {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        target: AbilityTarget,
    },
    Cancel {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
    },
    Stage {
        house: HouseId,
        caster: EntityId,
        cast: CastId,
        ability: AbilityId,
        stage: u16,
        target: Option<EntityId>,
        cell: Option<CellCoord>,
    },
    Captured {
        cast: CastId,
        member: EntityId,
        dx: i32,
        dy: i32,
    },
    Outcome {
        cast: CastId,
        stage: u16,
        outcome: CastTraceOutcome,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastTraceOutcome {
    Committed,
    Blocked,
    Rejected(AbilityDiagnosticKind),
}

impl Sim {
    /// Enable or discard the read-only diagnostic recording.
    pub fn set_rule_trace_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.rule_trace = None;
        } else if self.rule_trace.is_none() {
            self.rule_trace = Some(Vec::new());
        }
    }

    pub fn rule_trace(&self) -> &[RuleTraceRecord] {
        self.rule_trace.as_deref().unwrap_or_default()
    }

    pub(super) fn trace_event(&mut self, event: RuleTraceEvent) {
        if let Some(records) = &mut self.rule_trace {
            records.push(RuleTraceRecord {
                frame: self.frame,
                event,
            });
        }
    }

    pub(super) fn trace_cast_stage(&mut self, request: &CastExecution<'_>) {
        if self.rule_trace.is_none() {
            return;
        }
        if let Some(caster) = self.registry.id(request.caster) {
            self.trace_event(RuleTraceEvent::Stage {
                house: request.house,
                caster,
                cast: request.id,
                ability: request.ability,
                stage: request.stage,
                target: request.target.and_then(|target| self.registry.id(target)),
                cell: request.target_cell,
            });
        }
        for &(member, dx, dy) in request.captured {
            if let Some(member) = self.registry.id(member) {
                self.trace_event(RuleTraceEvent::Captured {
                    cast: request.id,
                    member,
                    dx,
                    dy,
                });
            }
        }
    }

    pub(super) fn trace_cast_outcome(
        &mut self,
        cast: CastId,
        stage: u16,
        outcome: CastTraceOutcome,
    ) {
        self.trace_event(RuleTraceEvent::Outcome {
            cast,
            stage,
            outcome,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_trace_does_not_create_a_buffer_for_records() {
        let rules = engine_schema::compile_ini("trace.ini", "").unwrap().rules;
        let mut sim = Sim::new(rules, 1);
        let input = RuleTraceEvent::Cancel {
            house: HouseId(0),
            caster: EntityId::from_wire(1_u64 << 32).unwrap(),
            cast: CastId(0),
        };
        let initial_hash = sim.state_hash();
        sim.trace_event(input);
        assert!(sim.rule_trace.is_none());
        sim.set_rule_trace_enabled(true);
        assert_eq!(sim.rule_trace.as_ref().unwrap().capacity(), 0);
        sim.trace_event(input);
        assert_eq!(sim.rule_trace().len(), 1);
        assert_eq!(sim.state_hash(), initial_hash);
        sim.set_rule_trace_enabled(false);
        sim.trace_event(input);
        assert!(sim.rule_trace.is_none());
        assert_eq!(sim.state_hash(), initial_hash);
    }
}
