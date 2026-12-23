// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Explicit permissions on the source -> child edge. Each bit enables a
/// single family of external orders. No implicit reverse or transitive grant.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LinkOrders(pub(crate) u8);

impl LinkOrders {
    pub const MOVE: Self = Self(1);
    pub const PATROL: Self = Self(2);
    pub const ATTACK_MOVE: Self = Self(4);
    pub const STOP: Self = Self(8);
    pub const GUARD: Self = Self(16);
    pub const ATTACK: Self = Self(32);
    pub const FORCE_ATTACK: Self = Self(64);
    pub const DISPATCH: Self = Self(128);

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub fn permits(self, order: Self) -> bool {
        self.0 & order.0 != 0
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DataLinkDef {
    pub forward: LinkOrders,
    pub on_source_lost: Option<SourceLost>,
    pub transfer_filter: Option<FilterId>,
    /// A birth retains one place in this source-local queue until the link ends.
    pub retain_queue: Option<QueueManagerId>,
    pub reuse_delay: u32,
    pub conditions: Vec<ConditionOp>,
    pub apply_to_child: Vec<EffectOp>,
}
impl Default for QueueManagerDef {
    fn default() -> Self {
        Self {
            scope: Scope::Entity,
            concurrency: 1,
            capacity: 1,
            exit_offsets: Vec::new(),
            service: None,
            rally_offset: None,
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueueManagerDef {
    pub scope: Scope,
    pub concurrency: u16,
    pub capacity: u16,
    pub exit_offsets: Vec<(i32, i32)>,
    pub service: Option<ServiceDef>,
    pub rally_offset: Option<(i32, i32)>,
}

impl DataLinkDef {
    pub fn valid_retention(&self, queues: &[QueueManagerDef]) -> bool {
        match self.retain_queue {
            None => self.reuse_delay == 0,
            Some(id) => {
                self.transfer_filter.is_none()
                    && self.on_source_lost != Some(SourceLost::Transfer)
                    && queues
                        .get(id.0 as usize)
                        .is_some_and(|q| q.scope == Scope::Entity && q.service.is_none())
            }
        }
    }
}

impl AbilityDef {
    pub fn valid_retained_birth(&self, links: &[DataLinkDef]) -> bool {
        let mut retained = false;
        for &id in &self.data_links {
            let Some(link) = links.get(id.0 as usize) else {
                return false;
            };
            if let Some(queue) = link.retain_queue {
                if retained
                    || self.queue_manager != Some(queue)
                    || self.produce_entity.is_none()
                    || self.burst != 1
                {
                    return false;
                }
                retained = true;
            }
        }
        true
    }
}

/// The key is an identity, never a recursive reference to another duration.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Cooldown {
    #[default]
    None,
    Local(i64),
    Shared(i64, AbilityId),
}
impl Cooldown {
    pub fn frames(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Local(n) | Self::Shared(n, _) => n,
        }
    }
    pub fn key(self, id: AbilityId) -> AbilityId {
        match self {
            Self::Shared(_, key) => key,
            _ => id,
        }
    }
}
