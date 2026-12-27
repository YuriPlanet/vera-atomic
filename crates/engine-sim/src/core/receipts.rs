// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Only the dispatch of a particular command can supply its rejection.
/// Recurring costs, later cast stages and other commands have their own outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandRejection {
    Production(ProductionDiagnosticKind),
    Ability(AbilityDiagnosticKind),
    Weapon(WeaponDiagnosticKind),
    Movement(MovementDiagnosticKind),
    NoAdmission,
}

pub(super) struct CommandDiagnostics {
    pub(super) production: usize,
    pub(super) ability: usize,
    weapon: usize,
    movement: usize,
}

impl CommandDiagnostics {
    pub(super) fn start(sim: &Sim) -> Self {
        Self {
            production: sim.production_diagnostics().len(),
            ability: sim.ability_diagnostics().len(),
            weapon: sim.weapon_diagnostics().len(),
            movement: sim.movement_diagnostics().len(),
        }
    }
}

/// Sparse frame observations in command order. Successful group casts retain
/// each admitted operation. No receipt enters replay commands or the state hash.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AbilityReceipts {
    admitted: Vec<(usize, OperationId)>,
    rejected: Vec<(usize, CommandRejection)>,
}

impl AbilityReceipts {
    pub fn for_command(&self, index: usize) -> impl ExactSizeIterator<Item = OperationId> + '_ {
        let start = self.admitted.partition_point(|(i, _)| *i < index);
        let end = self.admitted.partition_point(|(i, _)| *i <= index);
        self.admitted[start..end]
            .iter()
            .map(|&(_, operation)| operation)
    }

    /// Callers tracking one targeting session cannot adopt a different actor
    /// when multiple independent requests were admitted.
    pub fn single(&self, index: usize) -> Option<OperationId> {
        let mut it = self.for_command(index);
        if it.len() == 1 { it.next() } else { None }
    }

    pub fn rejection(&self, index: usize) -> Option<CommandRejection> {
        let at = self
            .rejected
            .binary_search_by_key(&index, |(i, _)| *i)
            .ok()?;
        Some(self.rejected[at].1)
    }

    pub fn retain_prefix(&mut self, command_count: usize) {
        self.admitted
            .truncate(self.admitted.partition_point(|(i, _)| *i < command_count));
        self.rejected
            .truncate(self.rejected.partition_point(|(i, _)| *i < command_count));
    }

    pub(super) fn admit(&mut self, index: usize, id: OperationId) {
        self.admitted.push((index, id));
    }

    pub(super) fn finish(
        &mut self,
        sim: &Sim,
        index: usize,
        command: &Command,
        start: &CommandDiagnostics,
    ) {
        let production = || {
            sim.production_diagnostics()
                .get(start.production)
                .map(|d| CommandRejection::Production(d.kind))
        };
        let ability = || {
            sim.ability_diagnostics()
                .get(start.ability)
                .map(|d| CommandRejection::Ability(d.kind))
        };
        let rejection = match command {
            Command::RequestAbility { .. } | Command::DispatchAbility { .. } => {
                if self.admitted.last().is_some_and(|(i, _)| *i == index) {
                    return;
                }
                Some(
                    production()
                        .or_else(ability)
                        .unwrap_or(CommandRejection::NoAdmission),
                )
            }
            Command::SetOperationHold { operation, .. }
            | Command::CancelOperation { operation, .. } => match operation {
                OperationId::Cast { .. } => ability(),
                _ => production(),
            },
            Command::SetRallyPoint { .. } => production(),
            Command::Attack { .. } | Command::ForceAttack { .. } => sim.weapon_diagnostics()
                [start.weapon..]
                .iter()
                .find(|d| {
                    matches!(
                        d.kind,
                        WeaponDiagnosticKind::InvalidTarget
                            | WeaponDiagnosticKind::InvalidShooter
                            | WeaponDiagnosticKind::NotOwner
                    )
                })
                .map(|d| CommandRejection::Weapon(d.kind)),
            // Target submissions are acknowledged by their cast, stage and attempt.
            Command::SelectAbilityTarget { .. } => None,
            _ => sim.movement_diagnostics()[start.movement..]
                .iter()
                .find(|d| d.kind.is_order_rejection())
                .map(|d| CommandRejection::Movement(d.kind)),
        };
        if let Some(reason) = rejection {
            self.rejected.push((index, reason));
        }
    }
}
