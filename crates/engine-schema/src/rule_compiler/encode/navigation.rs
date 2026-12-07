// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional navigation extension, shared by transport and simulation fingerprints.
use super::{Encode, TypedTables};
use crate::{PassageDecision, PassageRelation, PassageRule, PassageVisibility};

struct ThreatRecord {
    entity_id: u32,
    strength: u32,
    range: u16,
    avoidance_coefficient: u32,
}

impl Encode for ThreatRecord {
    fn encode(&self, out: &mut Vec<u8>) {
        self.entity_id.encode(out);
        self.strength.encode(out);
        self.range.encode(out);
        self.avoidance_coefficient.encode(out);
    }
}

impl Encode for PassageRelation {
    fn encode(&self, out: &mut Vec<u8>) {
        let code: u8 = match self {
            Self::Any => 0,
            Self::SameHouse => 1,
            Self::Ally => 2,
            Self::Enemy => 3,
        };
        code.encode(out);
    }
}

impl Encode for PassageVisibility {
    fn encode(&self, out: &mut Vec<u8>) {
        let code: u8 = match self {
            Self::Any => 0,
            Self::Visible => 1,
            Self::Hidden => 2,
        };
        code.encode(out);
    }
}

impl Encode for PassageDecision {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Block => 0_u8.encode(out),
            Self::Cost(value) => {
                1_u8.encode(out);
                value.encode(out);
            }
            Self::Prospective(value) => {
                2_u8.encode(out);
                value.encode(out);
            }
        }
    }
}

impl Encode for PassageRule {
    fn encode(&self, out: &mut Vec<u8>) {
        self.mover_tag.encode(out);
        self.occupant_tag.encode(out);
        self.relation.encode(out);
        self.visibility.encode(out);
        self.decision.encode(out);
    }
}

fn configured(entity: &super::EntityDef) -> bool {
    entity.threat_strength != 0
        || entity.threat_range != 0
        || entity.threat_avoidance_coefficient != 0
}

/// Append only when at least one C navigation field is non-default. Entity
/// records are ID ordered; passage rules preserve authored precedence. All
/// fields are included even if no currently authored unit consumes threat.
/// The transport version will change together with the B/C integration.
pub(super) fn encode(tables: &TypedTables, out: &mut Vec<u8>) {
    let threat_count = tables
        .entities
        .iter()
        .filter(|entity| configured(entity))
        .count();
    let passages = &tables.pathfinding.passage_rules;
    let trail = tables.pathfinding.following_trail_multiplier;
    if threat_count == 0 && passages.is_empty() && trail == 0 {
        return;
    }
    out.extend_from_slice(b"NAVIGATION\0");
    u32::try_from(threat_count)
        .expect("entity count exceeds u32")
        .encode(out);
    for (id, entity) in tables
        .entities
        .iter()
        .enumerate()
        .filter(|(_, entity)| configured(entity))
    {
        ThreatRecord {
            entity_id: u32::try_from(id).expect("entity ID exceeds u32"),
            strength: entity.threat_strength,
            range: entity.threat_range,
            avoidance_coefficient: entity.threat_avoidance_coefficient,
        }
        .encode(out);
    }
    passages.encode(out);
    trail.encode(out);
}
