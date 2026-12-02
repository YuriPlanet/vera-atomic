// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::EntityId;

#[derive(Clone, Debug)]
pub enum Order {
    Move {
        entities: Vec<Handle>,
        target: (i32, i32),
        append: bool,
    },
    Patrol {
        entities: Vec<Handle>,
        points: Vec<(i32, i32)>,
        append: bool,
    },
}

impl Order {
    pub(super) fn command(self) -> io::Result<Command> {
        let house = HouseId(0);
        let handles = |values: Vec<Handle>| -> io::Result<Vec<EntityId>> {
            values
                .into_iter()
                .map(|handle| {
                    EntityId::from_wire(handle.0)
                        .ok_or_else(|| io::Error::other("invalid entity ID"))
                })
                .collect()
        };
        Ok(match self {
            Self::Move {
                entities,
                target: (x, y),
                append,
            } => Command::Move {
                house,
                entities: handles(entities)?,
                target: CellCoord { x, y },
                append,
            },
            Self::Patrol {
                entities,
                points,
                append,
            } => Command::Patrol {
                house,
                entities: handles(entities)?,
                points: points
                    .into_iter()
                    .map(|(x, y)| CellCoord { x, y })
                    .collect(),
                append,
            },
        })
    }
}
