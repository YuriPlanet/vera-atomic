// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared read-only predicates for artwork of already observed entities.
use crate::session::SessionHost;
use engine_render_proto::Entity;
use engine_schema::{CounterId, TagId};
use engine_sim::{EntityId, HouseId, ScopeTarget};

/// Offset from a live anchor, applied after sub-frame interpolation or preview placement.
pub(in crate::window) fn center_delta(sim: &engine_sim::Sim, id: EntityId) -> [f32; 2] {
    let Some((p, c)) = sim.position(id).zip(sim.footprint_center_position(id)) else {
        return [0.; 2];
    };
    let delta = |a: i64, b: i64| ((a - b) as f64 / crate::Q32) as f32;
    [
        delta(c.x.to_bits(), p.x.to_bits()),
        delta(c.y.to_bits(), p.y.to_bits()),
    ]
}

pub(super) fn has_tag(host: Option<&SessionHost>, entity: &Entity, tag: TagId) -> bool {
    entity.identity.identified()
        && host
            .zip(EntityId::from_wire(entity.handle.0))
            .is_some_and(|(host, id)| host.sim().has_tag(ScopeTarget::Entity(id), tag))
}

pub(super) fn owner_counter(
    host: Option<&SessionHost>,
    entity: &Entity,
    counter: CounterId,
) -> Option<i64> {
    host?.sim().counter(
        ScopeTarget::House(HouseId(entity.identity.known_house()?)),
        counter,
    )
}
