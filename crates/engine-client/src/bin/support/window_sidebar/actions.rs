// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sidebar command conversion and bounded batching.
use super::*;

impl WindowSidebar {
    pub(super) fn ability_request(
        &mut self,
        host: &SessionHost,
        caster: EntityId,
        ability: AbilityId,
    ) -> Option<Command> {
        if host.sim().owner(caster) != Some(LOCAL_HOUSE) {
            return None;
        }
        let template = host.sim().template(caster)?;
        if !host
            .rules()
            .templates()
            .get(template.0 as usize)?
            .abilities
            .contains(&ability)
        {
            return None;
        }
        self.preview = None;
        Some(Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster,
            ability,
        })
    }

    #[cfg(test)]
    pub fn click(&mut self, point: [f32; 2], host: &SessionHost) -> Option<Command> {
        let command = self.sidebar.click(self.layout.as_ref()?, point);
        self.execute_action(command, host)
    }

    #[cfg(test)]
    pub(super) fn execute_action(
        &mut self,
        command: SidebarAction,
        host: &SessionHost,
    ) -> Option<Command> {
        match command {
            SidebarAction::ProductionHold { key, order, held } => {
                Some(Command::SetProductionHold {
                    house: LOCAL_HOUSE,
                    operation: production_operation(key, order)?,
                    held,
                })
            }
            SidebarAction::ProductionCancel { key, order } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: production_operation(key, order)?,
            }),
            SidebarAction::CastHold { caster, cast, held } => Some(Command::SetProductionHold {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
                held,
            }),
            SidebarAction::CastCancel { caster, cast } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
            }),
            SidebarAction::RequestAbility { caster, ability } => {
                let caster = EntityId::from_wire(caster.0)?;
                self.ability_request(host, caster, ability)
            }
            SidebarAction::PreviewBlueprint { entity, ability } => {
                let entity = EntityId::from_wire(entity.0)?;
                if host.sim().is_blueprint_pending(entity) == Some(true)
                    && host.sim().owner(entity) == Some(LOCAL_HOUSE)
                {
                    if let Some(ability) = ability {
                        let template = host.sim().template(entity)?;
                        if !host.rules().templates()[template.0 as usize]
                            .abilities
                            .contains(&ability)
                        {
                            return None;
                        }
                        self.preview = Some(entity);
                        return Some(Command::RequestAbility {
                            house: LOCAL_HOUSE,
                            caster: entity,
                            ability,
                        });
                    } else {
                        self.preview = (self.preview != Some(entity)).then_some(entity);
                    }
                }
                None
            }
            SidebarAction::PanelChanged => {
                self.layout = None;
                self.preview = None;
                self.cache = None;
                self.invalidate_canvas();
                None
            }
            SidebarAction::Consumed | SidebarAction::Ignored => None,
        }
    }

    #[cfg(test)]
    pub fn right_click(&self, point: [f32; 2]) -> Option<Command> {
        match self.sidebar.right_click(self.layout.as_ref()?, point) {
            SidebarAction::ProductionHold { key, order, held } => {
                Some(Command::SetProductionHold {
                    house: LOCAL_HOUSE,
                    operation: production_operation(key, order)?,
                    held,
                })
            }
            SidebarAction::ProductionCancel { key, order } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: production_operation(key, order)?,
            }),
            SidebarAction::CastHold { caster, cast, held } => Some(Command::SetProductionHold {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
                held,
            }),
            SidebarAction::CastCancel { caster, cast } => Some(Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation: OperationId::EntityCast {
                    entity: EntityId::from_wire(caster.0)?,
                    cast: CastId(cast),
                },
            }),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn click_batch(
        &mut self,
        point: [f32; 2],
        host: &SessionHost,
        shift: bool,
    ) -> Vec<Command> {
        let limit = self
            .layout
            .as_ref()
            .map_or(1, |layout| layout.batch_limit_at(point))
            .min(5);
        let Some(command) = self.click(point, host) else {
            return Vec::new();
        };
        Self::batch_command(host, command, shift, limit)
    }

    pub(super) fn batch_command(
        host: &SessionHost,
        command: Command,
        shift: bool,
        limit: usize,
    ) -> Vec<Command> {
        let mut count = 1;
        if shift && let Command::RequestAbility { ability, .. } = command {
            let def = &host.rules().abilities[ability.0 as usize];
            if def.queue_manager.is_some() {
                count = limit;
                if let Some(cost) = def.cost {
                    let current = host
                        .sim()
                        .counter(engine_sim::ScopeTarget::House(LOCAL_HOUSE), cost.counter)
                        .unwrap_or(0);
                    let min = host.rules().counters()[cost.counter.0 as usize].min;
                    if cost.amount > 0 {
                        count = count.min(
                            (i128::from(current).saturating_sub(i128::from(min)).max(0)
                                / i128::from(cost.amount))
                            .min(5) as usize,
                        );
                    }
                }
            }
        }
        vec![command; count]
    }
}
