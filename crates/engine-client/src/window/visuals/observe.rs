// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared read-only predicates for artwork of already observed entities.
use crate::session::SessionHost;
use engine_render_proto::Entity;
use engine_schema::{CounterId, TagId};
use engine_sim::{EntityId, HouseId, ScopeTarget};

pub(super) fn has_tag(host: Option<&SessionHost>, entity: &Entity, tag: TagId) -> bool {
    host.zip(EntityId::from_wire(entity.handle.0))
        .is_some_and(|(host, id)| host.sim().has_tag(ScopeTarget::Entity(id), tag))
}

pub(super) fn owner_counter(
    host: Option<&SessionHost>,
    entity: &Entity,
    counter: CounterId,
) -> Option<i64> {
    host?
        .sim()
        .counter(ScopeTarget::House(HouseId(entity.house)), counter)
}
