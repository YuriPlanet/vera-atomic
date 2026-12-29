// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed recording command encoding and decoding.

use super::*;
use engine_sim::AbilityCaster;
fn caster_to(out: &mut Vec<u8>, caster: AbilityCaster) {
    target_to(out, caster.scope());
}
impl Input<'_> {
    fn caster(&mut self) -> io::Result<AbilityCaster> {
        match self.target()? {
            ScopeTarget::Entity(id) => Ok(AbilityCaster::Entity(id)),
            ScopeTarget::House(h) => Ok(AbilityCaster::House(h)),
            _ => Err(invalid("invalid ability subject")),
        }
    }
}

fn cell_to(out: &mut Vec<u8>, value: CellCoord) {
    out.extend_from_slice(&value.x.to_le_bytes());
    out.extend_from_slice(&value.y.to_le_bytes());
}

fn optional_cell_to(out: &mut Vec<u8>, value: Option<CellCoord>) {
    out.push(u8::from(value.is_some()));
    if let Some(cell) = value {
        cell_to(out, cell);
    }
}

fn operation_to(out: &mut Vec<u8>, operation: OperationId) {
    match operation {
        OperationId::EntityProduction { entity, order } => {
            out.push(0);
            u64_to(out, entity.to_wire());
            u64_to(out, order.0);
        }
        OperationId::Cast { caster, cast } => {
            out.push(1);
            caster_to(out, caster);
            u64_to(out, cast.0);
        }
        OperationId::HouseProduction { manager, order } => {
            out.push(2);
            u32_to(out, manager.0);
            u64_to(out, order.0);
        }
    }
}

fn target_to(out: &mut Vec<u8>, target: ScopeTarget) {
    match target {
        ScopeTarget::Entity(handle) => {
            out.push(0);
            u64_to(out, handle.to_wire());
        }
        ScopeTarget::House(HouseId(house)) => {
            out.push(1);
            u32_to(out, house);
        }
        ScopeTarget::Ally(AllianceId(id)) => {
            out.push(2);
            u32_to(out, id);
        }
        ScopeTarget::Side(SideId(id)) => {
            out.push(3);
            u32_to(out, id);
        }
        ScopeTarget::Global => out.push(4),
    }
}

fn handles_to(out: &mut Vec<u8>, handles: &[EntityId]) -> io::Result<()> {
    count_to(out, handles.len(), MAX_ENTITIES)?;
    for &handle in handles {
        u64_to(out, handle.to_wire());
    }
    Ok(())
}

fn ability_target_to(out: &mut Vec<u8>, target: AbilityTarget) {
    match target {
        AbilityTarget::Entity(entity) => {
            out.push(0);
            u64_to(out, entity.to_wire());
        }
        AbilityTarget::Cell(cell) => {
            out.push(1);
            cell_to(out, cell);
        }
        AbilityTarget::Surface(target) => {
            out.push(2);
            out.extend_from_slice(&target.node.surface.0.to_le_bytes());
            cell_to(out, target.node.cell);
            out.extend_from_slice(&target.position.x.to_bits().to_le_bytes());
            out.extend_from_slice(&target.position.y.to_bits().to_le_bytes());
        }
    }
}

pub(super) fn commands_to(out: &mut Vec<u8>, commands: &[Command]) -> io::Result<()> {
    count_to(out, commands.len(), MAX_COMMANDS)?;
    for command in commands {
        validate_references(command)?;
        match command {
            Command::Spawn {
                template,
                house,
                position,
            } => {
                out.push(0);
                u32_to(out, template.0);
                u32_to(out, house.0);
                out.extend_from_slice(&position.x.to_bits().to_le_bytes());
                out.extend_from_slice(&position.y.to_bits().to_le_bytes());
            }
            Command::SpawnOnSurface {
                template,
                house,
                position,
                surface_id,
            } => {
                out.push(18);
                u32_to(out, template.0);
                u32_to(out, house.0);
                out.extend_from_slice(&position.x.to_bits().to_le_bytes());
                out.extend_from_slice(&position.y.to_bits().to_le_bytes());
                out.extend_from_slice(&surface_id.to_le_bytes());
            }
            Command::Despawn { entity } => {
                out.push(1);
                u64_to(out, entity.to_wire());
            }
            Command::AddCounter {
                target,
                counter,
                delta,
            } => {
                out.push(2);
                target_to(out, *target);
                u32_to(out, counter.0);
                out.extend_from_slice(&delta.to_le_bytes());
            }
            Command::SetAlliance { house, alliance } => {
                out.push(3);
                u32_to(out, house.0);
                u32_to(out, *alliance);
            }
            Command::Move {
                house,
                entities,
                target,
                append,
            } => {
                out.push(4);
                u32_to(out, house.0);
                out.push(u8::from(*append));
                handles_to(out, entities)?;
                cell_to(out, *target);
            }
            Command::MoveWithThreatAvoidance {
                house,
                entities,
                target,
                append,
                attack_move,
                coefficient,
            } => {
                out.push(20);
                u32_to(out, house.0);
                out.push(u8::from(*append));
                out.push(u8::from(*attack_move));
                handles_to(out, entities)?;
                cell_to(out, *target);
                u32_to(out, coefficient.get());
            }
            Command::MoveOnSurface {
                house,
                entities,
                target,
                append,
            } => {
                out.push(19);
                u32_to(out, house.0);
                out.push(u8::from(*append));
                handles_to(out, entities)?;
                cell_to(out, target.cell);
                out.extend_from_slice(&target.surface.0.to_le_bytes());
            }
            Command::Patrol {
                house,
                entities,
                points,
                append,
            } => {
                out.push(5);
                u32_to(out, house.0);
                out.push(u8::from(*append));
                handles_to(out, entities)?;
                count_to(out, points.len(), MAX_WAYPOINTS)?;
                for &point in points {
                    cell_to(out, point);
                }
            }
            Command::DispatchAbility {
                house,
                entities,
                ability,
                target,
            } => {
                out.push(22);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                u32_to(out, ability.0);
                out.push(u8::from(target.is_some()));
                if let Some(t) = target {
                    ability_target_to(out, *t);
                }
            }
            Command::RequestAbility {
                house,
                caster,
                ability,
            } => {
                out.push(6);
                u32_to(out, house.0);
                caster_to(out, *caster);
                u32_to(out, ability.0);
            }
            Command::CancelOperation { house, operation } => {
                out.push(7);
                u32_to(out, house.0);
                operation_to(out, *operation);
            }
            Command::SelectAbilityTarget {
                house,
                caster,
                cast,
                stage,
                attempt,
                target,
            } => {
                out.push(8);
                u32_to(out, house.0);
                caster_to(out, *caster);
                u64_to(out, cast.0);
                out.extend_from_slice(&stage.to_le_bytes());
                out.extend_from_slice(&attempt.to_le_bytes());
                ability_target_to(out, *target);
            }
            Command::AttackMove {
                house,
                entities,
                target,
                append,
            } => {
                out.push(9);
                u32_to(out, house.0);
                out.push(u8::from(*append));
                handles_to(out, entities)?;
                cell_to(out, *target);
            }
            Command::Stop { house, entities } => {
                out.push(10);
                u32_to(out, house.0);
                handles_to(out, entities)?;
            }
            Command::Guard {
                retaliate,
                house,
                entities,
                target,
            } => {
                out.push(11);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                optional_cell_to(out, *target);
                out.push(u8::from(*retaliate));
            }
            Command::ForceAttack {
                house,
                entities,
                target,
            } => {
                out.push(12);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                ability_target_to(out, *target);
            }
            Command::SetRallyPoint {
                house,
                factories,
                target,
            } => {
                out.push(13);
                u32_to(out, house.0);
                handles_to(out, factories)?;
                cell_to(out, *target);
            }
            Command::Attack {
                house,
                entities,
                target,
            } => {
                out.push(14);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                u64_to(out, target.to_wire());
            }
            Command::Gather {
                house,
                entities,
                resource,
                target,
            } => {
                out.push(15);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                u32_to(out, resource.0);
                optional_cell_to(out, *target);
            }
            Command::SignalUi { house, slot } => {
                out.push(21);
                u32_to(out, house.0);
                u32_to(out, slot.0);
            }
            Command::Scatter { house, entities } => {
                out.push(16);
                u32_to(out, house.0);
                handles_to(out, entities)?;
            }
            Command::SetOperationHold {
                house,
                operation,
                held,
            } => {
                out.push(17);
                u32_to(out, house.0);
                operation_to(out, *operation);
                out.push(u8::from(*held));
            }
        }
        if out.len() as u64 > MAX_BYTES {
            return Err(invalid("recording exceeds the byte limit"));
        }
    }
    Ok(())
}

fn validate_references(command: &Command) -> io::Result<()> {
    let bad_house = |house: &HouseId| house.0 >= MAX_PLAYERS;
    let bad_handle = |entity: &EntityId| EntityId::from_wire(entity.to_wire()).is_none();
    let bad_caster = |house: &HouseId, caster: &AbilityCaster| match caster {
        AbilityCaster::Entity(e) => bad_handle(e),
        AbilityCaster::House(h) => h != house || bad_house(h),
    };
    let bad = match command {
        Command::Spawn { house, .. }
        | Command::SpawnOnSurface { house, .. }
        | Command::SignalUi { house, .. }
        | Command::SetAlliance { house, .. } => bad_house(house),
        Command::Despawn { entity } => bad_handle(entity),
        Command::AddCounter { target, .. } => match target {
            ScopeTarget::House(house) => bad_house(house),
            ScopeTarget::Entity(entity) => bad_handle(entity),
            _ => false,
        },
        Command::Move {
            house, entities, ..
        }
        | Command::MoveWithThreatAvoidance {
            house, entities, ..
        }
        | Command::MoveOnSurface {
            house, entities, ..
        }
        | Command::Patrol {
            house, entities, ..
        }
        | Command::AttackMove {
            house, entities, ..
        }
        | Command::Stop {
            house, entities, ..
        }
        | Command::Guard {
            house, entities, ..
        }
        | Command::Gather {
            house, entities, ..
        }
        | Command::Scatter { house, entities } => {
            bad_house(house) || entities.iter().any(bad_handle)
        }
        Command::ForceAttack {
            house,
            entities,
            target,
        } => {
            bad_house(house)
                || entities.iter().any(bad_handle)
                || matches!(target, AbilityTarget::Entity(entity) if bad_handle(entity))
        }
        Command::Attack {
            house,
            entities,
            target,
        } => bad_house(house) || entities.iter().any(bad_handle) || bad_handle(target),
        Command::SetRallyPoint {
            house, factories, ..
        } => bad_house(house) || factories.iter().any(bad_handle),
        Command::DispatchAbility {
            house,
            entities,
            target,
            ..
        } => {
            bad_house(house)
                || entities.is_empty()
                || entities.len() > MAX_ENTITIES
                || entities.iter().any(bad_handle)
                || matches!(target,Some(AbilityTarget::Entity(entity)) if bad_handle(entity))
        }
        Command::RequestAbility { house, caster, .. } => {
            bad_house(house) || bad_caster(house, caster)
        }
        Command::CancelOperation { house, operation }
        | Command::SetOperationHold {
            house, operation, ..
        } => {
            bad_house(house)
                || match operation {
                    OperationId::EntityProduction { entity, .. } => bad_handle(entity),
                    OperationId::Cast { caster, .. } => bad_caster(house, caster),
                    OperationId::HouseProduction { .. } => false,
                }
        }
        Command::SelectAbilityTarget {
            house,
            caster,
            target,
            ..
        } => {
            bad_house(house)
                || bad_caster(house, caster)
                || matches!(target, AbilityTarget::Entity(entity) if bad_handle(entity))
        }
    };
    if bad {
        Err(invalid("invalid replay player or entity reference"))
    } else {
        Ok(())
    }
}

impl Input<'_> {
    fn optional_cell(&mut self) -> io::Result<Option<CellCoord>> {
        if self.bool()? {
            self.cell().map(Some)
        } else {
            Ok(None)
        }
    }

    fn operation(&mut self) -> io::Result<OperationId> {
        match self.u8()? {
            0 => Ok(OperationId::EntityProduction {
                entity: self.handle()?,
                order: ProductionOrderId(self.u64()?),
            }),
            1 => Ok(OperationId::Cast {
                caster: self.caster()?,
                cast: CastId(self.u64()?),
            }),
            2 => Ok(OperationId::HouseProduction {
                manager: QueueManagerId(self.u32()?),
                order: ProductionOrderId(self.u64()?),
            }),
            _ => Err(invalid("unknown replay operation")),
        }
    }

    fn ability_target(&mut self) -> io::Result<AbilityTarget> {
        match self.u8()? {
            0 => Ok(AbilityTarget::Entity(self.handle()?)),
            1 => Ok(AbilityTarget::Cell(self.cell()?)),
            2 => {
                let node = SurfaceNode {
                    surface: SurfaceId(u16::from_le_bytes(self.take()?)),
                    cell: self.cell()?,
                };
                let position = Position {
                    x: SimFixed::from_bits(self.i64()?),
                    y: SimFixed::from_bits(self.i64()?),
                };
                if position.cell_floor() != node.cell {
                    return Err(invalid("replay surface target outside node cell"));
                }
                Ok(AbilityTarget::Surface(SurfaceTarget { node, position }))
            }
            _ => Err(invalid("unknown ability target")),
        }
    }
    fn target(&mut self) -> io::Result<ScopeTarget> {
        match self.u8()? {
            0 => Ok(ScopeTarget::Entity(self.handle()?)),
            1 => Ok(ScopeTarget::House(self.house()?)),
            2 => Ok(ScopeTarget::Ally(AllianceId(self.u32()?))),
            3 => Ok(ScopeTarget::Side(SideId(self.u32()?))),
            4 => Ok(ScopeTarget::Global),
            _ => Err(invalid("unknown replay scope")),
        }
    }
    pub(super) fn command(&mut self) -> io::Result<Command> {
        let command = self.read_command()?;
        validate_references(&command)?;
        Ok(command)
    }
    fn read_command(&mut self) -> io::Result<Command> {
        match self.u8()? {
            18 => Ok(Command::SpawnOnSurface {
                template: TemplateId(self.u32()?),
                house: self.house()?,
                position: Position {
                    x: SimFixed::from_bits(self.i64()?),
                    y: SimFixed::from_bits(self.i64()?),
                },
                surface_id: u16::from_le_bytes(self.take()?),
            }),
            0 => Ok(Command::Spawn {
                template: TemplateId(self.u32()?),
                house: self.house()?,
                position: Position {
                    x: SimFixed::from_bits(self.i64()?),
                    y: SimFixed::from_bits(self.i64()?),
                },
            }),
            1 => Ok(Command::Despawn {
                entity: self.handle()?,
            }),
            2 => Ok(Command::AddCounter {
                target: self.target()?,
                counter: CounterId(self.u32()?),
                delta: self.i64()?,
            }),
            3 => Ok(Command::SetAlliance {
                house: self.house()?,
                alliance: self.u32()?,
            }),
            21 => Ok(Command::SignalUi {
                house: self.house()?,
                slot: engine_schema::UiSlotId(self.u32()?),
            }),
            20 => {
                let house = self.house()?;
                let append = self.bool()?;
                let attack_move = self.bool()?;
                let entities = self.list(MAX_ENTITIES, Self::handle)?;
                let target = self.cell()?;
                let coefficient = std::num::NonZeroU32::new(self.u32()?)
                    .ok_or_else(|| invalid("zero threat avoidance coefficient"))?;
                Ok(Command::MoveWithThreatAvoidance {
                    house,
                    entities,
                    target,
                    append,
                    attack_move,
                    coefficient,
                })
            }
            19 => {
                let house = self.house()?;
                let append = self.bool()?;
                let entities = self.list(MAX_ENTITIES, Self::handle)?;
                let cell = self.cell()?;
                let surface = engine_map::SurfaceId(u16::from_le_bytes(self.take()?));
                Ok(Command::MoveOnSurface {
                    house,
                    append,
                    entities,
                    target: engine_map::SurfaceNode { surface, cell },
                })
            }
            4 => {
                let house = self.house()?;
                let append = self.bool()?;
                let entities = self.list(MAX_ENTITIES, Self::handle)?;
                Ok(Command::Move {
                    house,
                    append,
                    entities,
                    target: self.cell()?,
                })
            }
            5 => {
                let house = self.house()?;
                let append = self.bool()?;
                let entities = self.list(MAX_ENTITIES, Self::handle)?;
                let points = self.list(MAX_WAYPOINTS, Self::cell)?;
                Ok(Command::Patrol {
                    house,
                    append,
                    entities,
                    points,
                })
            }
            22 => Ok(Command::DispatchAbility {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
                ability: AbilityId(self.u32()?),
                target: match self.u8()? {
                    0 => None,
                    1 => Some(self.ability_target()?),
                    _ => return Err(invalid("invalid selection target presence")),
                },
            }),
            6 => Ok(Command::RequestAbility {
                house: self.house()?,
                caster: self.caster()?,
                ability: AbilityId(self.u32()?),
            }),
            7 => Ok(Command::CancelOperation {
                house: self.house()?,
                operation: self.operation()?,
            }),
            8 => {
                let house = self.house()?;
                let caster = self.caster()?;
                let cast = CastId(self.u64()?);
                let stage = u16::from_le_bytes(self.take()?);
                let attempt = u16::from_le_bytes(self.take()?);
                let target = self.ability_target()?;
                Ok(Command::SelectAbilityTarget {
                    house,
                    caster,
                    cast,
                    stage,
                    attempt,
                    target,
                })
            }
            9 => {
                let house = self.house()?;
                let append = self.bool()?;
                let entities = self.list(MAX_ENTITIES, Self::handle)?;
                Ok(Command::AttackMove {
                    house,
                    entities,
                    target: self.cell()?,
                    append,
                })
            }
            10 => Ok(Command::Stop {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
            }),
            11 => Ok(Command::Guard {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
                target: self.optional_cell()?,
                retaliate: self.bool()?,
            }),
            12 => Ok(Command::ForceAttack {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
                target: self.ability_target()?,
            }),
            13 => Ok(Command::SetRallyPoint {
                house: self.house()?,
                factories: self.list(MAX_ENTITIES, Self::handle)?,
                target: self.cell()?,
            }),
            14 => Ok(Command::Attack {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
                target: self.handle()?,
            }),
            15 => Ok(Command::Gather {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
                resource: TileResourceId(self.u32()?),
                target: self.optional_cell()?,
            }),
            16 => Ok(Command::Scatter {
                house: self.house()?,
                entities: self.list(MAX_ENTITIES, Self::handle)?,
            }),
            17 => Ok(Command::SetOperationHold {
                house: self.house()?,
                operation: self.operation()?,
                held: self.bool()?,
            }),
            _ => Err(invalid("unknown replay command")),
        }
    }
}

#[cfg(test)]
mod tests;
