use super::*;

pub(super) trait EntityReference: Copy {
    fn resolve(self, sim: &Sim) -> Option<SlotHandle>;
    fn error(self) -> StepError;
}
impl EntityReference for EntityId {
    fn resolve(self, sim: &Sim) -> Option<SlotHandle> {
        sim.registry.get(self).filter(|&e| sim.is_alive_slot(e))
    }
    fn error(self) -> StepError {
        StepError::InvalidEntity(self)
    }
}
impl EntityReference for LegacyEntityRef {
    fn resolve(self, sim: &Sim) -> Option<SlotHandle> {
        let entity = SlotHandle {
            slot: self.slot,
            generation: self.generation,
        };
        sim.is_alive_slot(entity).then_some(entity)
    }
    fn error(self) -> StepError {
        StepError::InvalidLegacyEntity(self)
    }
}
impl Sim {
    pub(super) fn resolve_command<E: EntityReference>(
        &self,
        command: &Command<E>,
    ) -> Result<SlotCommand, StepError> {
        let strict = |id: E| id.resolve(self).ok_or_else(|| id.error());
        let invalid = SlotHandle {
            slot: MAX_ENTITIES as u32,
            generation: 0,
        };
        Ok(match command {
            Command::Spawn {
                template,
                house,
                position,
            } => SlotCommand::Spawn {
                template: *template,
                house: *house,
                position: *position,
            },
            Command::Despawn { entity } => SlotCommand::Despawn {
                entity: strict(*entity)?,
            },
            Command::AddCounter {
                target,
                counter,
                delta,
            } => SlotCommand::AddCounter {
                target: match *target {
                    ScopeTarget::Entity(id) => SlotTarget::Entity(strict(id)?),
                    ScopeTarget::House(h) => SlotTarget::House(h),
                    ScopeTarget::Ally(a) => SlotTarget::Ally(a),
                    ScopeTarget::Side(s) => SlotTarget::Side(s),
                    ScopeTarget::Global => SlotTarget::Global,
                },
                counter: *counter,
                delta: *delta,
            },
            Command::SetAlliance { house, alliance } => SlotCommand::SetAlliance {
                house: *house,
                alliance: *alliance,
            },
            Command::Move {
                house,
                entities,
                target,
                append,
            } => SlotCommand::Move {
                house: *house,
                entities: entities
                    .iter()
                    .map(|id| id.resolve(self).unwrap_or(invalid))
                    .collect(),
                target: *target,
                append: *append,
            },
            Command::Patrol {
                house,
                entities,
                points,
                append,
            } => SlotCommand::Patrol {
                house: *house,
                entities: entities
                    .iter()
                    .map(|id| id.resolve(self).unwrap_or(invalid))
                    .collect(),
                points: points.clone(),
                append: *append,
            },
        })
    }
}
