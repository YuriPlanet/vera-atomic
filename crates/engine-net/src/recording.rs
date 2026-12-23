// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Binary storage for on-map input logs. The format uses little-endian fields.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, QueueManagerId, TemplateId, TileResourceId};
use engine_sim::{
    AbilityTarget, AllianceId, CastId, Command, EntityId, HouseId, HouseSetup, MAX_ENTITIES,
    MAX_PLAYERS, MAX_WAYPOINTS, OperationId, Position, ProductionOrderId, ScopeTarget, SideId,
    SurfaceTarget,
};

use super::{InputLog, Replay, ReplayWorld};

mod command;
mod scene;
use command::commands_to;

const MAGIC: &[u8; 7] = b"VAREPL\0";
pub(crate) const MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_FRAMES: usize = 1_000_000;
const MAX_COMMANDS: usize = MAX_ENTITIES + MAX_PLAYERS as usize;
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(crate) fn setup_bytes(
    houses: usize,
    scene: &engine_sim::InitialScene,
    commands: &[Command],
) -> io::Result<u64> {
    let mut encoded = Vec::new();
    count_to(&mut encoded, houses, MAX_PLAYERS as usize)?;
    commands_to(&mut encoded, commands)?;
    scene::write(&mut encoded, scene)?;
    let total = (encoded.len() + MAGIC.len() + 16 + houses * 8 + 4) as u64;
    if total > MAX_BYTES {
        return Err(invalid("setup exceeds recording byte limit"));
    }
    Ok(total)
}

pub(crate) fn frame_bytes(commands: &[Command]) -> io::Result<u64> {
    if commands.is_empty() {
        return Ok(12);
    }
    let mut encoded = Vec::new();
    commands_to(&mut encoded, commands)?;
    Ok(encoded.len() as u64 + 8)
}

impl Replay {
    pub fn write_file(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let world = self
            .world
            .as_ref()
            .ok_or_else(|| invalid("only on-map replays have a file representation"))?;
        let frames = self.frame_count();
        if frames == 0 || frames != world.expected.len() || frames > MAX_FRAMES {
            return Err(invalid("invalid replay frame count"));
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        u64_to(&mut bytes, self.rules_fingerprint);
        u64_to(&mut bytes, world.map_fingerprint);
        count_to(&mut bytes, world.houses.len(), MAX_PLAYERS as usize)?;
        for house in &world.houses {
            u32_to(&mut bytes, house.side);
            u32_to(&mut bytes, house.alliance);
        }
        scene::write(&mut bytes, &world.scene)?;
        write_input(&mut bytes, &self.input, &world.expected)?;
        publish(path.as_ref(), &bytes)
    }

    pub fn read_file(path: impl AsRef<Path>) -> io::Result<Self> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("recording exceeds the byte limit"));
        }
        let mut input = Input(bytes.as_slice());
        if &input.take::<7>()? != MAGIC {
            return Err(invalid("invalid replay signature"));
        }
        let rules_fingerprint = input.u64()?;
        let map_fingerprint = input.u64()?;
        let houses = input.list(MAX_PLAYERS as usize, |r| {
            Ok(HouseSetup {
                side: r.u32()?,
                alliance: r.u32()?,
            })
        })?;
        if houses.is_empty() {
            return Err(invalid("recording has no player slots"));
        }
        let scene = scene::read(&mut input)?;
        let (commands, expected) = input.log()?;
        if !input.0.is_empty() {
            return Err(invalid("trailing replay bytes"));
        }
        Ok(Self {
            rules_fingerprint,
            house_count: houses.len() as u32,
            input: commands,
            world: Some(ReplayWorld {
                map_fingerprint,
                houses,
                scene,
                expected,
            }),
        })
    }
}

fn write_input(bytes: &mut Vec<u8>, input: &InputLog, hashes: &[u64]) -> io::Result<()> {
    commands_to(bytes, &input.setup)?;
    count_to(bytes, input.frames.len(), MAX_FRAMES)?;
    for (commands, &hash) in input.frames.iter().zip(hashes) {
        commands_to(bytes, commands)?;
        u64_to(bytes, hash);
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("recording exceeds the byte limit"));
        }
    }
    Ok(())
}

fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let id = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
    let staging = directory.join(format!("vera-recording-{}-{id}.part", std::process::id()));
    let mut file = File::create_new(&staging)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    // Linking the complete file publishes it atomically without replacing an existing recording.
    let result = written.and_then(|()| fs::hard_link(&staging, path));
    let cleanup = fs::remove_file(staging);
    result.and(cleanup)
}

fn u32_to(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn u64_to(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn count_to(out: &mut Vec<u8>, value: usize, maximum: usize) -> io::Result<()> {
    if value > maximum {
        return Err(invalid("replay list exceeds its limit"));
    }
    u32_to(out, value as u32);
    Ok(())
}
struct Input<'a>(&'a [u8]);

impl Input<'_> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let (bytes, remaining) = self
            .0
            .split_first_chunk()
            .ok_or_else(|| invalid("truncated replay"))?;
        self.0 = remaining;
        Ok(*bytes)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.take()?))
    }
    fn bool(&mut self) -> io::Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid("invalid replay boolean")),
        }
    }
    fn count(&mut self, maximum: usize) -> io::Result<usize> {
        let count = self.u32()? as usize;
        if count > maximum {
            return Err(invalid("replay list exceeds its limit"));
        }
        Ok(count)
    }
    fn list<T>(
        &mut self,
        maximum: usize,
        mut value: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<Vec<T>> {
        let count = self.count(maximum)?;
        let mut values = Vec::new();
        for _ in 0..count {
            values.push(value(self)?);
        }
        Ok(values)
    }
    fn house(&mut self) -> io::Result<HouseId> {
        let house = self.u32()?;
        if house >= MAX_PLAYERS {
            return Err(invalid("replay player slot exceeds capacity"));
        }
        Ok(HouseId(house))
    }
    fn handle(&mut self) -> io::Result<EntityId> {
        EntityId::from_wire(self.u64()?).ok_or_else(|| invalid("invalid replay entity reference"))
    }
    fn cell(&mut self) -> io::Result<CellCoord> {
        Ok(CellCoord {
            x: i32::from_le_bytes(self.take()?),
            y: i32::from_le_bytes(self.take()?),
        })
    }
    fn log(&mut self) -> io::Result<(InputLog, Vec<u64>)> {
        let setup = self.list(MAX_COMMANDS, Self::command)?;
        let count = self.count(MAX_FRAMES)?;
        if count == 0 {
            return Err(invalid("recording has no input frames"));
        }
        let mut frames = Vec::new();
        let mut hashes = Vec::new();
        for _ in 0..count {
            frames.push(self.list(MAX_COMMANDS, Self::command)?);
            hashes.push(self.u64()?);
        }
        Ok((InputLog { setup, frames }, hashes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_commands_round_trip_and_reject_out_of_range_references() {
        let house = HouseId(MAX_PLAYERS - 1);
        let entity = EntityId::from_wire((4u64 << 32) | (MAX_ENTITIES as u64 - 1)).unwrap();
        let destination = CellCoord { x: -5, y: 9 };
        let mut commands = vec![
            Command::Spawn {
                template: TemplateId(3),
                house,
                position: Position {
                    x: SimFixed::from_int(-5),
                    y: SimFixed::from_int(9),
                },
            },
            Command::Despawn { entity },
            Command::SetAlliance {
                house,
                alliance: 87,
            },
            Command::Move {
                house,
                entities: vec![entity],
                target: destination,
                append: false,
            },
            Command::Patrol {
                house,
                entities: vec![entity],
                points: vec![destination],
                append: true,
            },
        ];
        for target in [
            ScopeTarget::Entity(entity),
            ScopeTarget::House(house),
            ScopeTarget::Ally(AllianceId(87)),
            ScopeTarget::Side(SideId(13)),
            ScopeTarget::Global,
        ] {
            commands.push(Command::AddCounter {
                target,
                counter: CounterId(7),
                delta: -19,
            });
        }
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(encoded[..13], [10, 0, 0, 0, 0, 3, 0, 0, 0, 31, 0, 0, 0]);
        assert_eq!(
            Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
            commands
        );
        assert!(
            commands_to(
                &mut Vec::new(),
                &[Command::SetAlliance {
                    house: HouseId(MAX_PLAYERS),
                    alliance: 0
                }]
            )
            .is_err()
        );
        assert!(EntityId::from_wire(MAX_ENTITIES as u64).is_none());
    }

    #[test]
    fn v3_commands_round_trip_opaque_id_bytes() {
        let wire = 9u64 << 32 | 1;
        let entity = EntityId::from_wire(wire).unwrap();
        let commands = [Command::Despawn { entity }];
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(&encoded[5..], &wire.to_le_bytes());
        assert_eq!(frame_bytes(&commands).unwrap(), encoded.len() as u64 + 8);
        assert_eq!(
            Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
            commands
        );
        let mut invalid = vec![1];
        invalid.extend_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
        assert!(Input(&invalid).command().is_err());
    }

    #[test]
    fn production_commands_keep_little_endian_opaque_ids_and_validate_player_slots() {
        let house = HouseId(MAX_PLAYERS - 1);
        let factory = EntityId::from_wire(4u64 << 32 | 1).unwrap();
        let request = Command::RequestAbility {
            house,
            caster: factory.into(),
            ability: AbilityId(12),
        };
        let cancel = Command::CancelOperation {
            house,
            operation: OperationId::EntityProduction {
                entity: factory,
                order: ProductionOrderId(u64::MAX - 3),
            },
        };
        let commands = [request, cancel];
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(encoded[4], 6);
        assert_eq!(encoded[22], 7);
        assert_eq!(encoded[27], 0);
        assert_eq!(&encoded[36..], &(u64::MAX - 3).to_le_bytes());
        assert_eq!(
            Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
            commands
        );
        encoded[23..27].copy_from_slice(&MAX_PLAYERS.to_le_bytes());
        assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());
        encoded[23..27].copy_from_slice(&house.0.to_le_bytes());
        encoded.pop();
        assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());
    }

    #[test]
    fn house_production_cancel_has_explicit_manager_and_order_encoding() {
        let command = Command::CancelOperation {
            house: HouseId(3),
            operation: OperationId::HouseProduction {
                manager: QueueManagerId(0x0102_0304),
                order: ProductionOrderId(0x0102_0304_0506_0708),
            },
        };
        let mut encoded = Vec::new();
        commands_to(&mut encoded, std::slice::from_ref(&command)).unwrap();
        let mut expected = vec![1, 0, 0, 0, 7, 3, 0, 0, 0, 2];
        expected.extend_from_slice(&0x0102_0304u32.to_le_bytes());
        expected.extend_from_slice(&0x0102_0304_0506_0708u64.to_le_bytes());
        assert_eq!(encoded, expected);
        assert_eq!(
            Input(&encoded).list(MAX_COMMANDS, Input::command).unwrap(),
            vec![command]
        );
        encoded[9] = 3;
        assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());
        encoded[9] = 2;
        encoded.pop();
        assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());
    }

    #[test]
    fn ability_target_and_cancel_layout_and_validation() {
        let house = HouseId(MAX_PLAYERS - 1);
        let caster = EntityId::from_wire((4u64 << 32) | 1).unwrap();
        let entity = EntityId::from_wire((2u64 << 32) | 7).unwrap();
        let cast = CastId(0x0102_0304_0506_0708);
        let cases = [
            Command::SelectAbilityTarget {
                stage: 0x0102,
                attempt: 0x0304,
                house,
                caster: caster.into(),
                cast,
                target: AbilityTarget::Entity(entity),
            },
            Command::SelectAbilityTarget {
                stage: 0x0102,
                attempt: 0x0304,
                house,
                caster: engine_sim::AbilityCaster::Entity(caster),
                cast,
                target: AbilityTarget::Cell(CellCoord { x: -5, y: 9 }),
            },
            Command::CancelOperation {
                house,
                operation: OperationId::Cast {
                    caster: caster.into(),
                    cast,
                },
            },
        ];
        for (index, command) in cases.iter().enumerate() {
            let mut encoded = Vec::new();
            commands_to(&mut encoded, std::slice::from_ref(command)).unwrap();
            let mut expected = vec![1, 0, 0, 0, if index == 2 { 7 } else { 8 }];
            expected.extend_from_slice(&house.0.to_le_bytes());
            if index == 2 {
                expected.push(1);
            }
            expected.push(0);
            expected.extend_from_slice(&caster.to_wire().to_le_bytes());
            expected.extend_from_slice(&cast.0.to_le_bytes());
            if index != 2 {
                expected.extend_from_slice(&0x0102_u16.to_le_bytes());
                expected.extend_from_slice(&0x0304_u16.to_le_bytes());
            }
            match index {
                0 => {
                    expected.push(0);
                    expected.extend_from_slice(&entity.to_wire().to_le_bytes());
                }
                1 => {
                    expected.push(1);
                    expected.extend_from_slice(&(-5i32).to_le_bytes());
                    expected.extend_from_slice(&9i32.to_le_bytes());
                }
                _ => {}
            }
            assert_eq!(encoded, expected);
            assert_eq!(
                Input(&encoded)
                    .list(MAX_COMMANDS, Input::command)
                    .unwrap()
                    .as_slice(),
                std::slice::from_ref(command)
            );

            let mut invalid_house = encoded.clone();
            invalid_house[5..9].copy_from_slice(&MAX_PLAYERS.to_le_bytes());
            assert!(
                Input(&invalid_house)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
            let mut invalid_caster = encoded.clone();
            let caster_offset = if index == 2 { 11 } else { 10 };
            invalid_caster[caster_offset..caster_offset + 8]
                .copy_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
            assert!(
                Input(&invalid_caster)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
            let mut truncated = encoded.clone();
            truncated.pop();
            assert!(
                Input(&truncated)
                    .list(MAX_COMMANDS, Input::command)
                    .is_err()
            );
        }
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &cases[..1]).unwrap();
        let mut bad_opcode = encoded.clone();
        bad_opcode[4] = 255;
        assert!(
            Input(&bad_opcode)
                .list(MAX_COMMANDS, Input::command)
                .is_err()
        );
        let mut bad_subject = encoded.clone();
        bad_subject[9] = 4;
        assert!(
            Input(&bad_subject)
                .list(MAX_COMMANDS, Input::command)
                .is_err()
        );
        let mut bad_tag = encoded.clone();
        bad_tag[30] = 2;
        assert!(Input(&bad_tag).list(MAX_COMMANDS, Input::command).is_err());
        encoded[31..39].copy_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
        assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());

        let invalid_house = Command::CancelOperation {
            house: HouseId(MAX_PLAYERS),
            operation: OperationId::Cast {
                caster: caster.into(),
                cast,
            },
        };
        assert!(commands_to(&mut Vec::new(), &[invalid_house]).is_err());
        let invalid_house = Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(MAX_PLAYERS),
            caster: caster.into(),
            cast,
            target: AbilityTarget::Entity(entity),
        };
        assert!(commands_to(&mut Vec::new(), &[invalid_house]).is_err());
    }

    #[test]
    fn surface_ability_target_round_trips_and_rejects_cross_cell_points() {
        let house = HouseId(2);
        let caster = EntityId::from_wire((3u64 << 32) | 9).unwrap();
        let cast = CastId(17);
        let target = AbilityTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: CellCoord { x: -2, y: 5 },
            },
            position: Position {
                x: SimFixed::from_bits((-2i64 << 32) + (1 << 30)),
                y: SimFixed::from_bits((5i64 << 32) + (3 << 30)),
            },
        });
        let commands = [
            Command::SelectAbilityTarget {
                stage: 1,
                attempt: 0x0304,
                house,
                caster: caster.into(),
                cast,
                target,
            },
            Command::ForceAttack {
                house,
                entities: vec![caster],
                target,
            },
            Command::DispatchAbility {
                house,
                entities: vec![caster],
                ability: AbilityId(7),
                target: Some(target),
            },
        ];
        let mut select_bytes = Vec::new();
        commands_to(&mut select_bytes, &commands[..1]).unwrap();
        let select = select_bytes.as_slice();
        assert_eq!(&select[..5], &[1, 0, 0, 0, 8]);
        assert_eq!(&select[26..28], &1u16.to_le_bytes());
        assert_eq!(&select[28..30], &0x0304u16.to_le_bytes());
        assert_eq!(select[30], 2);
        assert_eq!(&select[31..33], &7u16.to_le_bytes());
        assert_eq!(&select[33..37], &(-2i32).to_le_bytes());
        assert_eq!(&select[37..41], &5i32.to_le_bytes());
        assert_eq!(&select[41..49], &((-2i64 << 32) + (1 << 30)).to_le_bytes());
        assert_eq!(&select[49..57], &((5i64 << 32) + (3 << 30)).to_le_bytes());
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(
            Input(&encoded)
                .list(MAX_COMMANDS, Input::command)
                .unwrap()
                .as_slice(),
            &commands
        );

        let mut outside = encoded.clone();
        outside[41..49].copy_from_slice(&(-3i64 << 32).to_le_bytes());
        assert!(Input(&outside).list(MAX_COMMANDS, Input::command).is_err());
        let mut bad_subject = encoded.clone();
        bad_subject[9] = 4;
        assert!(
            Input(&bad_subject)
                .list(MAX_COMMANDS, Input::command)
                .is_err()
        );
        let mut bad_tag = encoded.clone();
        bad_tag[30] = 3;
        assert!(Input(&bad_tag).list(MAX_COMMANDS, Input::command).is_err());
        assert!(
            Input(&encoded[..encoded.len() - 1])
                .list(MAX_COMMANDS, Input::command)
                .is_err()
        );
    }
    #[test]
    fn player_cast_wire_identity_must_match_issuer() {
        let house = HouseId(3);
        let caster = engine_sim::AbilityCaster::House(house);
        let cast = CastId(21);
        let operation = OperationId::Cast { caster, cast };
        let commands = [
            Command::RequestAbility {
                house,
                caster,
                ability: engine_schema::AbilityId(5),
            },
            Command::SelectAbilityTarget {
                house,
                caster,
                cast,
                stage: 2,
                attempt: 4,
                target: AbilityTarget::Cell(CellCoord { x: 8, y: 9 }),
            },
            Command::SetOperationHold {
                house,
                operation,
                held: true,
            },
            Command::CancelOperation { house, operation },
        ];
        for cmd in commands {
            let mut encoded = Vec::new();
            commands_to(&mut encoded, std::slice::from_ref(&cmd)).unwrap();
            let mut input = Input(&encoded);
            assert_eq!(input.list(MAX_COMMANDS, Input::command).unwrap(), [cmd]);
            assert!(input.0.is_empty());
            encoded[5] = 1;
            assert!(Input(&encoded).list(MAX_COMMANDS, Input::command).is_err());
        }
    }
}
