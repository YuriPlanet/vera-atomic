// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn operation_hold_wire_bytes_are_stable() {
    let entity = EntityId::from_wire((3_u64 << 32) | 1).unwrap();
    let cases: [(OperationId, bool, &[u8]); 3] = [
        (
            OperationId::EntityProduction {
                entity,
                order: ProductionOrderId(9),
            },
            true,
            &[
                1, 0, 0, 0, 17, 4, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 1,
            ],
        ),
        (
            OperationId::Cast {
                caster: entity.into(),
                cast: CastId(7),
            },
            false,
            &[
                1, 0, 0, 0, 17, 4, 0, 0, 0, 1, 0, 1, 0, 0, 0, 3, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        ),
        (
            OperationId::HouseProduction {
                manager: QueueManagerId(1),
                order: ProductionOrderId(3),
            },
            false,
            &[
                1, 0, 0, 0, 17, 4, 0, 0, 0, 2, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        ),
    ];
    for (operation, held, expected) in cases {
        let command = Command::SetOperationHold {
            house: HouseId(4),
            operation,
            held,
        };
        let mut encoded = Vec::new();
        commands_to(&mut encoded, std::slice::from_ref(&command)).unwrap();
        assert_eq!(encoded, expected);
        assert_eq!(
            Input(expected).list(MAX_COMMANDS, Input::command).unwrap(),
            [command]
        );
        for end in 0..expected.len() {
            assert!(
                Input(&expected[..end])
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
        }
    }
}

#[test]
fn surface_spawn_and_move_keep_distinct_codes_and_reject_truncation() {
    let entity = EntityId::from_wire((3_u64 << 32) | 1).unwrap();
    let cases = [
        (
            18,
            Command::SpawnOnSurface {
                template: TemplateId(2),
                house: HouseId(3),
                position: Position {
                    x: SimFixed::from_bits(42),
                    y: SimFixed::from_bits(-17),
                },
                surface_id: 7,
            },
        ),
        (
            19,
            Command::MoveOnSurface {
                house: HouseId(3),
                entities: vec![entity],
                target: engine_map::SurfaceNode {
                    cell: CellCoord { x: -5, y: 9 },
                    surface: engine_map::SurfaceId(7),
                },
                append: true,
            },
        ),
    ];
    for (opcode, command) in cases {
        let mut bytes = Vec::new();
        commands_to(&mut bytes, std::slice::from_ref(&command)).unwrap();
        assert_eq!(bytes[4], opcode);
        assert_eq!(
            Input(&bytes).list(MAX_COMMANDS, Input::command).unwrap(),
            vec![command]
        );
        for end in 0..bytes.len() {
            assert!(
                Input(&bytes[..end])
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
        }
    }
    let invalid = Command::MoveOnSurface {
        house: HouseId(MAX_PLAYERS),
        entities: vec![entity],
        target: engine_map::SurfaceNode {
            cell: CellCoord { x: 0, y: 0 },
            surface: engine_map::SurfaceId(7),
        },
        append: false,
    };
    assert!(commands_to(&mut Vec::new(), &[invalid]).is_err());
}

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
            21,
            Command::SignalUi {
                house,
                slot: engine_schema::UiSlotId(7),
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
            Command::SetOperationHold {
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
            Command::SetOperationHold {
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
            retaliate: false,
            house,
            entities: vec![entity],
            target: None,
        },
        Command::Guard {
            retaliate: true,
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
            2 => expected.extend_from_slice(&[0, 0]),
            3 => {
                expected.push(1);
                cell_to(&mut expected, cell);
                expected.push(1);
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
        if opcode == 11 {
            let mut bad = encoded.clone();
            *bad.last_mut().unwrap() = 2;
            assert!(Input(&bad).list(MAX_COMMANDS, Input::command).is_err());
        }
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
            retaliate: true,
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

#[test]
fn threat_move_opcode_round_trips_and_rejects_zero_invalid_boolean_and_truncation() {
    let entity = EntityId::from_wire((7_u64 << 32) | 2).unwrap();
    let command = Command::MoveWithThreatAvoidance {
        house: HouseId(3),
        entities: vec![entity],
        target: CellCoord { x: -5, y: 9 },
        append: true,
        attack_move: true,
        coefficient: std::num::NonZeroU32::new(37).unwrap(),
    };
    let mut bytes = Vec::new();
    commands_to(&mut bytes, std::slice::from_ref(&command)).unwrap();
    assert_eq!(&bytes[..11], &[1, 0, 0, 0, 20, 3, 0, 0, 0, 1, 1]);
    assert_eq!(
        Input(&bytes).list(MAX_COMMANDS, Input::command).unwrap(),
        vec![command]
    );
    let mut invalid = bytes.clone();
    let end = invalid.len();
    invalid[end - 4..].fill(0);
    assert!(Input(&invalid).list(MAX_COMMANDS, Input::command).is_err());
    invalid = bytes.clone();
    invalid[10] = 2;
    assert!(Input(&invalid).list(MAX_COMMANDS, Input::command).is_err());
    assert!(
        Input(&bytes[..bytes.len() - 1])
            .list(MAX_COMMANDS, Input::command)
            .is_err()
    );
    let invalid_house = Command::MoveWithThreatAvoidance {
        house: HouseId(MAX_PLAYERS),
        entities: vec![entity],
        target: CellCoord { x: 1, y: 2 },
        append: false,
        attack_move: false,
        coefficient: std::num::NonZeroU32::new(1).unwrap(),
    };
    assert!(commands_to(&mut Vec::new(), &[invalid_house]).is_err());
}
