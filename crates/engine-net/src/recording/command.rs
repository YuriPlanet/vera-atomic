// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed recording command encoding and decoding.

use super::*;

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
        OperationId::EntityCast { entity, cast } => {
            out.push(1);
            u64_to(out, entity.to_wire());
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
            Command::RequestAbility {
                house,
                caster,
                ability,
            } => {
                out.push(6);
                u32_to(out, house.0);
                u64_to(out, caster.to_wire());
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
                target,
            } => {
                out.push(8);
                u32_to(out, house.0);
                u64_to(out, caster.to_wire());
                u64_to(out, cast.0);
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
                house,
                entities,
                target,
            } => {
                out.push(11);
                u32_to(out, house.0);
                handles_to(out, entities)?;
                optional_cell_to(out, *target);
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
            Command::Scatter { house, entities } => {
                out.push(16);
                u32_to(out, house.0);
                handles_to(out, entities)?;
            }
            Command::SetProductionHold {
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
    let bad = match command {
        Command::Spawn { house, .. } | Command::SetAlliance { house, .. } => bad_house(house),
        Command::Despawn { entity } => bad_handle(entity),
        Command::AddCounter { target, .. } => match target {
            ScopeTarget::House(house) => bad_house(house),
            ScopeTarget::Entity(entity) => bad_handle(entity),
            _ => false,
        },
        Command::Move {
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
        Command::RequestAbility { house, caster, .. } => bad_house(house) || bad_handle(caster),
        Command::CancelOperation { house, operation }
        | Command::SetProductionHold {
            house, operation, ..
        } => {
            bad_house(house)
                || match operation {
                    OperationId::EntityProduction { entity, .. }
                    | OperationId::EntityCast { entity, .. } => bad_handle(entity),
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
                || bad_handle(caster)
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
            1 => Ok(OperationId::EntityCast {
                entity: self.handle()?,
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
        match self.u8()? {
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
            6 => Ok(Command::RequestAbility {
                house: self.house()?,
                caster: self.handle()?,
                ability: AbilityId(self.u32()?),
            }),
            7 => Ok(Command::CancelOperation {
                house: self.house()?,
                operation: self.operation()?,
            }),
            8 => {
                let house = self.house()?;
                let caster = self.handle()?;
                let cast = CastId(self.u64()?);
                let target = self.ability_target()?;
                Ok(Command::SelectAbilityTarget {
                    house,
                    caster,
                    cast,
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
            17 => Ok(Command::SetProductionHold {
                house: self.house()?,
                operation: self.operation()?,
                held: self.bool()?,
            }),
            _ => Err(invalid("unknown replay command")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tactical_autonomy_commands_have_fixed_codes_and_reject_truncation() {
        let house = HouseId(4);
        let entity = EntityId::from_wire((3_u64 << 32) | 1).unwrap();
        let cases = [
            (
                15,
                Command::Gather {
                    house,
                    entities: vec![entity],
                    resource: TileResourceId(5),
                    target: Some(CellCoord { x: -2, y: 11 }),
                },
            ),
            (
                15,
                Command::Gather {
                    house,
                    entities: vec![entity],
                    resource: TileResourceId(5),
                    target: None,
                },
            ),
            (
                16,
                Command::Scatter {
                    house,
                    entities: vec![entity],
                },
            ),
            (
                17,
                Command::SetProductionHold {
                    house,
                    operation: OperationId::EntityProduction {
                        entity,
                        order: ProductionOrderId(9),
                    },
                    held: true,
                },
            ),
            (
                17,
                Command::SetProductionHold {
                    house,
                    operation: OperationId::HouseProduction {
                        manager: QueueManagerId(1),
                        order: ProductionOrderId(3),
                    },
                    held: false,
                },
            ),
        ];
        for (opcode, command) in cases {
            let mut bytes = Vec::new();
            commands_to(&mut bytes, std::slice::from_ref(&command)).unwrap();
            assert_eq!(&bytes[..9], &[1, 0, 0, 0, opcode, 4, 0, 0, 0]);
            assert_eq!(
                Input(&bytes).list(MAX_COMMANDS, Input::command).unwrap(),
                [command]
            );
            assert!(
                Input(&bytes[..bytes.len() - 1])
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
        }
    }

    #[test]
    fn rts_commands_have_fixed_layout_and_reject_invalid_inputs() {
        let house = HouseId(3);
        let entity = EntityId::from_wire((7_u64 << 32) | 2).unwrap();
        let target_entity = EntityId::from_wire((8_u64 << 32) | 4).unwrap();
        let cell = CellCoord { x: -5, y: 9 };
        let cases = [
            Command::AttackMove {
                house,
                entities: vec![entity],
                target: cell,
                append: true,
            },
            Command::Stop {
                house,
                entities: vec![entity],
            },
            Command::Guard {
                house,
                entities: vec![entity],
                target: None,
            },
            Command::Guard {
                house,
                entities: vec![entity],
                target: Some(cell),
            },
            Command::ForceAttack {
                house,
                entities: vec![entity],
                target: AbilityTarget::Entity(target_entity),
            },
            Command::ForceAttack {
                house,
                entities: vec![entity],
                target: AbilityTarget::Cell(cell),
            },
            Command::SetRallyPoint {
                house,
                factories: vec![entity],
                target: cell,
            },
            Command::Attack {
                house,
                entities: vec![entity],
                target: target_entity,
            },
        ];
        for (i, command) in cases.iter().enumerate() {
            let opcode = [9, 10, 11, 11, 12, 12, 13, 14][i];
            let mut expected = vec![1, 0, 0, 0, opcode];
            expected.extend_from_slice(&house.0.to_le_bytes());
            if opcode == 9 {
                expected.push(1);
            }
            expected.extend_from_slice(&1_u32.to_le_bytes());
            expected.extend_from_slice(&entity.to_wire().to_le_bytes());
            match i {
                0 | 6 => cell_to(&mut expected, cell),
                2 => expected.push(0),
                3 => {
                    expected.push(1);
                    cell_to(&mut expected, cell);
                }
                4 => {
                    expected.push(0);
                    expected.extend_from_slice(&target_entity.to_wire().to_le_bytes());
                }
                5 => {
                    expected.push(1);
                    cell_to(&mut expected, cell);
                }
                7 => expected.extend_from_slice(&target_entity.to_wire().to_le_bytes()),
                _ => {}
            }
            let mut encoded = Vec::new();
            commands_to(&mut encoded, std::slice::from_ref(command)).unwrap();
            assert_eq!(encoded, expected);
            assert_eq!(
                Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
                vec![command.clone()]
            );
            for end in 0..encoded.len() {
                assert!(
                    Input(&encoded[..end])
                        .list(MAX_COMMANDS, Input::command)
                        .is_err(),
                    "opcode {opcode}, truncated at {end}"
                );
            }
            let mut bad_house = encoded.clone();
            bad_house[5..9].copy_from_slice(&MAX_PLAYERS.to_le_bytes());
            assert!(
                Input(&bad_house)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
            let entity_offset = if opcode == 9 { 14 } else { 13 };
            let mut bad_handle = encoded.clone();
            bad_handle[entity_offset..entity_offset + 8]
                .copy_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
            assert!(
                Input(&bad_handle)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
            let count_offset = if opcode == 9 { 10 } else { 9 };
            let mut oversized = encoded.clone();
            oversized[count_offset..count_offset + 4]
                .copy_from_slice(&((MAX_ENTITIES + 1) as u32).to_le_bytes());
            assert!(
                Input(&oversized)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
            if opcode == 9 {
                let mut bad_bool = encoded.clone();
                bad_bool[9] = 2;
                assert!(Input(&bad_bool).list(MAX_COMMANDS, Input::command).is_err());
            }
            if opcode == 11 {
                let mut bad_tag = encoded.clone();
                bad_tag[21] = 2;
                assert!(Input(&bad_tag).list(MAX_COMMANDS, Input::command).is_err());
            }
            if i == 4 {
                let mut bad_tag = encoded.clone();
                bad_tag[21] = 2;
                assert!(Input(&bad_tag).list(MAX_COMMANDS, Input::command).is_err());
                let mut bad_target = encoded.clone();
                bad_target[22..30].copy_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
                assert!(
                    Input(&bad_target)
                        .list(MAX_COMMANDS, Input::command)
                        .is_err()
                );
            }
            if opcode == 14 {
                let mut bad_target = encoded.clone();
                let invalid = (u64::from(u32::MAX) << 32) | MAX_ENTITIES as u64;
                bad_target[21..29].copy_from_slice(&invalid.to_le_bytes());
                assert!(
                    Input(&bad_target)
                        .list(MAX_COMMANDS, Input::command)
                        .is_err()
                );
            }
        }
        assert!(
            commands_to(
                &mut Vec::new(),
                &[Command::Stop {
                    house: HouseId(MAX_PLAYERS),
                    entities: vec![entity]
                }]
            )
            .is_err()
        );
        assert!(
            commands_to(
                &mut Vec::new(),
                &[Command::Stop {
                    house,
                    entities: vec![entity; MAX_ENTITIES + 1]
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn guard_and_attack_preserve_generation_and_cell_boundaries() {
        let first = EntityId::from_wire(0).unwrap();
        let last =
            EntityId::from_wire((u64::from(u32::MAX) << 32) | (MAX_ENTITIES as u64 - 1)).unwrap();
        let commands = [
            Command::Guard {
                house: HouseId(MAX_PLAYERS - 1),
                entities: vec![first, last],
                target: Some(CellCoord {
                    x: i32::MIN,
                    y: i32::MAX,
                }),
            },
            Command::Attack {
                house: HouseId(0),
                entities: vec![last],
                target: first,
            },
            Command::Attack {
                house: HouseId(0),
                entities: vec![],
                target: last,
            },
        ];
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(
            Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
            commands
        );
    }
}
