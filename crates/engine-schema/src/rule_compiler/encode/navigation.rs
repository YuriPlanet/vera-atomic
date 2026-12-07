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

/// All C fields are serialized for transport. For the simulation fingerprint,
/// threat sources are irrelevant until an entity coefficient enables sampling;
/// an active command override binds the separately exported sources fingerprint.
pub(super) fn encode(tables: &TypedTables, out: &mut Vec<u8>, transport: bool) {
    let include_threat = transport
        || tables
            .entities
            .iter()
            .any(|entity| entity.threat_avoidance_coefficient != 0);
    let threat_count = if include_threat {
        tables
            .entities
            .iter()
            .filter(|entity| configured(entity))
            .count()
    } else {
        0
    };
    let path = &tables.pathfinding;
    if threat_count == 0
        && path.passage_rules.is_empty()
        && path.following_trail_multiplier == 0
        && path.outside_playable_tag.is_none()
        && !path.corridor_retry
    {
        return;
    }
    out.extend_from_slice(b"NAVIGATION\0");
    u32::try_from(threat_count)
        .expect("entity count exceeds u32")
        .encode(out);
    if include_threat {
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
    }
    path.passage_rules.encode(out);
    path.following_trail_multiplier.encode(out);
    path.outside_playable_tag.encode(out);
    path.corridor_retry.encode(out);
}

/// Canonical, separately domain-separated source digest for active overrides.
pub(super) fn threat_sources_fingerprint(tables: &TypedTables) -> u64 {
    let mut bytes = b"THREAT-SOURCES\0".to_vec();
    let count = tables
        .entities
        .iter()
        .filter(|entity| entity.threat_strength != 0 || entity.threat_range != 0)
        .count();
    u32::try_from(count)
        .expect("entity count exceeds u32")
        .encode(&mut bytes);
    for (id, entity) in tables
        .entities
        .iter()
        .enumerate()
        .filter(|(_, entity)| entity.threat_strength != 0 || entity.threat_range != 0)
    {
        u32::try_from(id)
            .expect("entity ID exceeds u32")
            .encode(&mut bytes);
        entity.threat_strength.encode(&mut bytes);
        entity.threat_range.encode(&mut bytes);
    }
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}
