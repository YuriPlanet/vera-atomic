//! Binary storage for on-map input logs. Both formats use little-endian fields.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use engine_map::CellCoord;
use engine_math::SimFixed;
use engine_schema::{CounterId, TemplateId};
use engine_sim::{
    AllianceId, Command, EntityId, HouseId, HouseSetup, LegacyEntityRef, MAX_ENTITIES, MAX_PLAYERS,
    MAX_WAYPOINTS, Position, ScopeTarget, SideId,
};

use super::{InputLog, InputVersion, Replay, ReplayWorld};

const MAGIC_V1: &[u8; 8] = b"VAREPL\0\x01";
const MAGIC_V2: &[u8; 8] = b"VAREPL\0\x02";
pub(crate) const MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_FRAMES: usize = 1_000_000;
const MAX_COMMANDS: usize = MAX_ENTITIES + MAX_PLAYERS as usize;
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

trait WireEntity: Copy {
    fn decode(bits: u64) -> Option<Self>;
    fn encode(self) -> u64;
}

impl WireEntity for EntityId {
    fn decode(bits: u64) -> Option<Self> {
        Self::from_wire(bits)
    }
    fn encode(self) -> u64 {
        self.to_wire()
    }
}

impl WireEntity for LegacyEntityRef {
    fn decode(bits: u64) -> Option<Self> {
        let slot = bits as u32;
        ((slot as usize) < MAX_ENTITIES).then_some(Self {
            slot,
            generation: (bits >> 32) as u32,
        })
    }

    fn encode(self) -> u64 {
        (u64::from(self.generation) << 32) | u64::from(self.slot)
    }
}

pub(crate) fn setup_bytes(houses: usize, commands: &[Command]) -> io::Result<u64> {
    let mut encoded = Vec::new();
    count_to(&mut encoded, houses, MAX_PLAYERS as usize)?;
    commands_to(&mut encoded, commands)?;
    let total = (encoded.len() + MAGIC_V2.len() + 16 + houses * 8 + 4) as u64;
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
        bytes.extend_from_slice(match &self.input {
            InputVersion::Legacy(_) => MAGIC_V1,
            InputVersion::Opaque(_) => MAGIC_V2,
        });
        u64_to(&mut bytes, self.rules_fingerprint);
        u64_to(&mut bytes, world.map_fingerprint);
        count_to(&mut bytes, world.houses.len(), MAX_PLAYERS as usize)?;
        for house in &world.houses {
            u32_to(&mut bytes, house.side);
            u32_to(&mut bytes, house.alliance);
        }
        match &self.input {
            InputVersion::Legacy(input) => write_input(&mut bytes, input, &world.expected)?,
            InputVersion::Opaque(input) => write_input(&mut bytes, input, &world.expected)?,
        }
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
        let legacy = match &input.take::<8>()? {
            MAGIC_V1 => true,
            MAGIC_V2 => false,
            _ => return Err(invalid("unsupported replay format")),
        };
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
        let (commands, expected) = if legacy {
            let (log, hashes) = input.log()?;
            (InputVersion::Legacy(log), hashes)
        } else {
            let (log, hashes) = input.log()?;
            (InputVersion::Opaque(log), hashes)
        };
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
                expected,
            }),
        })
    }
}

fn write_input<E: WireEntity>(
    bytes: &mut Vec<u8>,
    input: &InputLog<Command<E>>,
    hashes: &[u64],
) -> io::Result<()> {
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
fn cell_to(out: &mut Vec<u8>, value: CellCoord) {
    out.extend_from_slice(&value.x.to_le_bytes());
    out.extend_from_slice(&value.y.to_le_bytes());
}

fn target_to<E: WireEntity>(out: &mut Vec<u8>, target: ScopeTarget<E>) {
    match target {
        ScopeTarget::Entity(handle) => {
            out.push(0);
            u64_to(out, handle.encode());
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

fn handles_to<E: WireEntity>(out: &mut Vec<u8>, handles: &[E]) -> io::Result<()> {
    count_to(out, handles.len(), MAX_ENTITIES)?;
    for &handle in handles {
        u64_to(out, handle.encode());
    }
    Ok(())
}

fn commands_to<E: WireEntity>(out: &mut Vec<u8>, commands: &[Command<E>]) -> io::Result<()> {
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
                u64_to(out, entity.encode());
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
        }
        if out.len() as u64 > MAX_BYTES {
            return Err(invalid("recording exceeds the byte limit"));
        }
    }
    Ok(())
}

fn validate_references<E: WireEntity>(command: &Command<E>) -> io::Result<()> {
    let bad_house = |house: &HouseId| house.0 >= MAX_PLAYERS;
    let bad_handle = |entity: &E| E::decode(entity.encode()).is_none();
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
        } => bad_house(house) || entities.iter().any(bad_handle),
    };
    if bad {
        Err(invalid("invalid replay player or entity reference"))
    } else {
        Ok(())
    }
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
    fn handle<E: WireEntity>(&mut self) -> io::Result<E> {
        E::decode(self.u64()?).ok_or_else(|| invalid("invalid replay entity reference"))
    }
    fn cell(&mut self) -> io::Result<CellCoord> {
        Ok(CellCoord {
            x: i32::from_le_bytes(self.take()?),
            y: i32::from_le_bytes(self.take()?),
        })
    }
    fn target<E: WireEntity>(&mut self) -> io::Result<ScopeTarget<E>> {
        match self.u8()? {
            0 => Ok(ScopeTarget::Entity(self.handle()?)),
            1 => Ok(ScopeTarget::House(self.house()?)),
            2 => Ok(ScopeTarget::Ally(AllianceId(self.u32()?))),
            3 => Ok(ScopeTarget::Side(SideId(self.u32()?))),
            4 => Ok(ScopeTarget::Global),
            _ => Err(invalid("unknown replay scope")),
        }
    }
    fn command<E: WireEntity>(&mut self) -> io::Result<Command<E>> {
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
            _ => Err(invalid("unknown replay command")),
        }
    }

    fn log<E: WireEntity>(&mut self) -> io::Result<(InputLog<Command<E>>, Vec<u64>)> {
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
    fn v1_commands_round_trip_and_reject_out_of_range_references() {
        let house = HouseId(MAX_PLAYERS - 1);
        let entity = LegacyEntityRef {
            slot: (MAX_ENTITIES - 1) as u32,
            generation: 4,
        };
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
            Input(&encoded)
                .list(MAX_COMMANDS, Input::command::<LegacyEntityRef>)
                .unwrap(),
            commands
        );
        assert!(
            commands_to(
                &mut Vec::new(),
                &[Command::<LegacyEntityRef>::SetAlliance {
                    house: HouseId(MAX_PLAYERS),
                    alliance: 0
                }]
            )
            .is_err()
        );
        assert!(
            commands_to(
                &mut Vec::new(),
                &[Command::Despawn {
                    entity: LegacyEntityRef {
                        slot: MAX_ENTITIES as u32,
                        generation: 0
                    }
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn v2_commands_round_trip_opaque_id_bytes() {
        let wire = 9u64 << 32 | 1;
        let entity = EntityId::from_wire(wire).unwrap();
        let commands = [Command::Despawn { entity }];
        let mut encoded = Vec::new();
        commands_to(&mut encoded, &commands).unwrap();
        assert_eq!(&encoded[5..], &wire.to_le_bytes());
        assert_eq!(frame_bytes(&commands).unwrap(), encoded.len() as u64 + 8);
        assert_eq!(
            Input(&encoded)
                .list(MAX_COMMANDS, Input::command::<EntityId>)
                .unwrap(),
            commands
        );
        let mut invalid = vec![1];
        invalid.extend_from_slice(&(MAX_ENTITIES as u64).to_le_bytes());
        assert!(Input(&invalid).command::<EntityId>().is_err());
    }
}
