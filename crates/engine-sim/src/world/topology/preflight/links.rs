// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl Sim {
    pub(super) fn topology_depth(&self, entity: SlotHandle) -> Option<usize> {
        let mut depth = 0usize;
        let mut current = entity;
        while let Some(parent) = self.topology_state(current).parent {
            depth += 1;
            if depth > MAX_TOPOLOGY_DEPTH {
                return None;
            }
            current = match parent {
                Parent::Container(host) | Parent::Attachment(host) => host,
            };
        }
        Some(depth)
    }

    pub(super) fn subtree_depth(&self, entity: SlotHandle) -> Option<usize> {
        let mut max_depth = 0usize;
        let mut stack = vec![(entity, 0usize)];
        while let Some((node, depth)) = stack.pop() {
            if depth > MAX_TOPOLOGY_DEPTH {
                return None;
            }
            max_depth = max_depth.max(depth);
            for &child in self
                .container_children(node)
                .iter()
                .chain(self.attachment_children(node).iter())
            {
                stack.push((child, depth + 1));
            }
        }
        Some(max_depth)
    }

    pub(super) fn is_ancestor(&self, ancestor: SlotHandle, mut node: SlotHandle) -> bool {
        while let Some(parent) = self.topology_state(node).parent {
            let host = match parent {
                Parent::Container(host) | Parent::Attachment(host) => host,
            };
            if host == ancestor {
                return true;
            }
            node = host;
        }
        false
    }

    pub(super) fn can_bind_container_host(&self, child: SlotHandle, host: SlotHandle) -> bool {
        if child == host
            || !self.grounded_pose(child).is_some()
            || self.is_ancestor(child, host)
            || self.topology_depth(host).is_none_or(|depth| {
                self.subtree_depth(child)
                    .is_none_or(|subtree| depth + 1 + subtree > MAX_TOPOLOGY_DEPTH)
            })
        {
            return false;
        }
        let Some(host_surface) = self.accessible_host_surface(host) else {
            return false;
        };
        self.grounded_pose(child)
            .is_some_and(|pose| pose.surface_id == host_surface)
    }

    pub(super) fn can_bind_attach_host(&self, child: SlotHandle, host: SlotHandle) -> bool {
        if child == host
            || self.attachment_children(child).len() > 3
            || self.is_ancestor(child, host)
            || self.is_ancestor(host, child)
        {
            return false;
        }
        let Some(host_pose) = self.grounded_pose(host) else {
            return false;
        };
        let Some(child_pose) = self.grounded_pose(child) else {
            return false;
        };
        if host_pose.surface_id != child_pose.surface_id {
            return false;
        }
        let host_def =
            &self.rules.templates()[self.entities.templates[host.slot as usize].0 as usize];
        let child_def =
            &self.rules.templates()[self.entities.templates[child.slot as usize].0 as usize];
        let foreign_allowed = child_def.attachment_foreign || host_def.sling.is_none();
        if (!foreign_allowed && self.owner_slot(child) != self.owner_slot(host))
            || (host_def.attachment_exclusive && !self.attachment_children(host).is_empty())
        {
            return false;
        }
        let Some(sling) = &host_def.sling else {
            return !self.has_children(child);
        };
        if child_def.cargo_size > sling.size_limit
            || !self.attachment_children(child).is_empty()
            || self.topology_depth(host).is_none_or(|depth| {
                self.subtree_depth(child)
                    .is_none_or(|subtree| depth + 1 + subtree > MAX_TOPOLOGY_DEPTH)
            })
            || !sling
                .require_tags
                .iter()
                .all(|&tag| self.has_tag_slot(SlotTarget::Entity(child), tag))
            || self.topology_state(host).blueprint
        {
            return false;
        }
        if sling.range > 0 {
            let a = host_pose.position.cell_floor();
            let b = child_pose.position.cell_floor();
            if a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) > u32::from(sling.range) {
                return false;
            }
        }
        true
    }

    // The read-only query sees the current load. Commit additionally reserves
    // earlier entries from the same atomic write bucket in Capacities.
    pub(crate) fn can_enter_container(&self, child: SlotHandle, host: SlotHandle) -> bool {
        if !self.can_bind_container_host(child, host) {
            return false;
        }
        let def = &self.rules.templates()[self.entities.templates[host.slot as usize].0 as usize];
        self.cargo_cost(child, def)
            .zip(self.remaining_cargo(host, def))
            .is_some_and(|(cost, free)| cost <= free)
    }
}
