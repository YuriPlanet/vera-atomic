// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived payer membership and counter-specific waiting lists.

use crate::operation_store::{OperationHandle, PayerAccount};
use crate::storage::DenseSparseSet;
use crate::{CounterId, SlotHandle};

#[derive(Default)]
struct Account {
    generation: u32,
    live: Option<OperationHandle>,
    funds: Option<u32>,
}

#[derive(Default)]
struct Node {
    children: [Option<u32>; 2],
    head: Option<OperationHandle>,
}

#[derive(Default)]
struct Links {
    generation: u32,
    live_attached: bool,
    live_prev: Option<OperationHandle>,
    live_next: Option<OperationHandle>,
    wait_prev: Option<OperationHandle>,
    wait_next: Option<OperationHandle>,
    waiting: Option<(PayerAccount, CounterId)>,
}

/// Accounts are slot-addressed. Counter groups form a bounded-depth binary
/// radix tree: memory grows with groups actually used, not all counter IDs.
#[derive(Default)]
pub(crate) struct PayerIndex {
    houses: Vec<Account>,
    entities: DenseSparseSet<Account>,
    nodes: Vec<Node>,
    free: Vec<u32>,
    links: Vec<Links>,
    counter_bits: u32,
}

impl PayerIndex {
    pub(crate) fn new(counter_count: usize) -> Self {
        let bits = usize::BITS - counter_count.saturating_sub(1).leading_zeros();
        Self {
            counter_bits: bits.min(32),
            ..Self::default()
        }
    }
    fn account(&self, payer: PayerAccount) -> Option<&Account> {
        match payer {
            PayerAccount::House(house) => self.houses.get(house.0 as usize),
            PayerAccount::Entity(entity) => self
                .entities
                .get(entity.slot)
                .filter(|account| account.generation == entity.generation),
        }
    }

    fn ensure_account(&mut self, payer: PayerAccount) -> &mut Account {
        match payer {
            PayerAccount::House(house) => {
                self.houses.resize_with(
                    (house.0 as usize + 1).max(self.houses.len()),
                    Account::default,
                );
                &mut self.houses[house.0 as usize]
            }
            PayerAccount::Entity(entity) => {
                if self.entities.get(entity.slot).is_none() {
                    self.entities.insert(
                        entity.slot,
                        Account {
                            generation: entity.generation,
                            ..Account::default()
                        },
                    );
                }
                let row = self.entities.get_mut(entity.slot).expect("payer account");
                assert_eq!(row.generation, entity.generation);
                row
            }
        }
    }

    fn row_mut(&mut self, payer: PayerAccount) -> &mut Account {
        match payer {
            PayerAccount::House(house) => &mut self.houses[house.0 as usize],
            PayerAccount::Entity(entity) => {
                let row = self.entities.get_mut(entity.slot).expect("payer account");
                assert_eq!(row.generation, entity.generation);
                row
            }
        }
    }

    fn remove_empty_account(&mut self, payer: PayerAccount) {
        if let PayerAccount::Entity(entity) = payer
            && self
                .account(payer)
                .is_some_and(|row| row.live.is_none() && row.funds.is_none())
        {
            self.entities.remove(entity.slot);
        }
    }

    fn alloc_node(&mut self) -> u32 {
        if let Some(index) = self.free.pop() {
            self.nodes[index as usize] = Node::default();
            index
        } else {
            let index = u32::try_from(self.nodes.len()).expect("payer index exhausted");
            self.nodes.push(Node::default());
            index
        }
    }

    fn leaf(&self, payer: PayerAccount, counter: CounterId) -> Option<u32> {
        let mut node = self.account(payer)?.funds?;
        for bit in (0..self.counter_bits).rev() {
            node = self.nodes[node as usize].children[((counter.0 >> bit) & 1) as usize]?;
        }
        Some(node)
    }

    fn ensure_leaf(&mut self, payer: PayerAccount, counter: CounterId) -> u32 {
        let root = self.ensure_account(payer).funds;
        let mut node = match root {
            Some(node) => node,
            None => {
                let node = self.alloc_node();
                self.row_mut(payer).funds = Some(node);
                node
            }
        };
        for bit in (0..self.counter_bits).rev() {
            let branch = ((counter.0 >> bit) & 1) as usize;
            node = match self.nodes[node as usize].children[branch] {
                Some(next) => next,
                None => {
                    let next = self.alloc_node();
                    self.nodes[node as usize].children[branch] = Some(next);
                    next
                }
            };
        }
        node
    }

    fn prune(&mut self, payer: PayerAccount, counter: CounterId) {
        let Some(root) = self.account(payer).and_then(|row| row.funds) else {
            return;
        };
        let mut path = [(0_u32, 0_usize); 32];
        let mut node = root;
        for (depth, bit) in (0..self.counter_bits).rev().enumerate() {
            let branch = ((counter.0 >> bit) & 1) as usize;
            path[depth] = (node, branch);
            let Some(next) = self.nodes[node as usize].children[branch] else {
                return;
            };
            node = next;
        }
        if self.nodes[node as usize].head.is_some() {
            return;
        }
        self.free.push(node);
        for &(parent, branch) in path[..self.counter_bits as usize].iter().rev() {
            self.nodes[parent as usize].children[branch] = None;
            if self.nodes[parent as usize]
                .children
                .iter()
                .any(Option::is_some)
            {
                return;
            }
            self.free.push(parent);
        }
        self.row_mut(payer).funds = None;
        self.remove_empty_account(payer);
    }

    pub(crate) fn register(&mut self, handle: OperationHandle, payer: Option<PayerAccount>) {
        self.links.resize_with(
            (handle.slot as usize + 1).max(self.links.len()),
            Links::default,
        );
        self.links[handle.slot as usize] = Links {
            generation: handle.generation,
            ..Links::default()
        };
        let Some(payer @ PayerAccount::Entity(_)) = payer else {
            return;
        };
        let head = self.ensure_account(payer).live;
        let links = &mut self.links[handle.slot as usize];
        links.live_attached = true;
        links.live_next = head;
        if let Some(head) = head {
            self.links[head.slot as usize].live_prev = Some(handle);
        }
        self.row_mut(payer).live = Some(handle);
    }

    pub(crate) fn unregister(&mut self, handle: OperationHandle, payer: Option<PayerAccount>) {
        self.unblock(handle);
        let Some(payer @ PayerAccount::Entity(_)) = payer else {
            return;
        };
        let links = &self.links[handle.slot as usize];
        assert_eq!(links.generation, handle.generation);
        if !links.live_attached {
            return;
        }
        let (prev, next) = (links.live_prev, links.live_next);
        if let Some(prev) = prev {
            self.links[prev.slot as usize].live_next = next;
        } else {
            self.row_mut(payer).live = next;
        }
        if let Some(next) = next {
            self.links[next.slot as usize].live_prev = prev;
        }
        let links = &mut self.links[handle.slot as usize];
        links.live_attached = false;
        links.live_prev = None;
        links.live_next = None;
        self.remove_empty_account(payer);
    }

    /// Detach the retiring generation even if a final commit still owns its
    /// operation. Its later release must not touch a replacement account.
    pub(crate) fn detach_entity(
        &mut self,
        entity: SlotHandle,
        mut visit: impl FnMut(OperationHandle),
    ) {
        let payer = PayerAccount::Entity(entity);
        while let Some(handle) = self.account(payer).and_then(|row| row.live) {
            self.unregister(handle, Some(payer));
            visit(handle);
        }
    }

    pub(crate) fn visit_entity(&self, entity: SlotHandle, mut visit: impl FnMut(OperationHandle)) {
        let mut current = self
            .account(PayerAccount::Entity(entity))
            .and_then(|row| row.live);
        while let Some(handle) = current {
            visit(handle);
            current = self.links[handle.slot as usize].live_next;
        }
    }

    pub(crate) fn block(
        &mut self,
        handle: OperationHandle,
        payer: PayerAccount,
        counter: CounterId,
    ) {
        let links = &self.links[handle.slot as usize];
        assert_eq!(links.generation, handle.generation);
        assert!(!matches!(payer, PayerAccount::Entity(_)) || links.live_attached);
        if links.waiting == Some((payer, counter)) {
            return;
        }
        self.unblock(handle);
        let leaf = self.ensure_leaf(payer, counter);
        let head = self.nodes[leaf as usize].head;
        let links = &mut self.links[handle.slot as usize];
        links.waiting = Some((payer, counter));
        links.wait_next = head;
        if let Some(head) = head {
            self.links[head.slot as usize].wait_prev = Some(handle);
        }
        self.nodes[leaf as usize].head = Some(handle);
    }

    pub(crate) fn unblock(&mut self, handle: OperationHandle) {
        let links = &self.links[handle.slot as usize];
        assert_eq!(links.generation, handle.generation);
        let Some((payer, counter)) = links.waiting else {
            return;
        };
        let (prev, next) = (links.wait_prev, links.wait_next);
        if let Some(prev) = prev {
            self.links[prev.slot as usize].wait_next = next;
        } else {
            let leaf = self.leaf(payer, counter).expect("waiting group");
            self.nodes[leaf as usize].head = next;
        }
        if let Some(next) = next {
            self.links[next.slot as usize].wait_prev = prev;
        }
        let links = &mut self.links[handle.slot as usize];
        links.wait_prev = None;
        links.wait_next = None;
        links.waiting = None;
        self.prune(payer, counter);
    }

    pub(crate) fn take_funds(
        &mut self,
        payer: PayerAccount,
        counter: CounterId,
        result: &mut Vec<OperationHandle>,
    ) {
        let Some(leaf) = self.leaf(payer, counter) else {
            return;
        };
        let mut current = self.nodes[leaf as usize].head.take();
        while let Some(head) = current {
            let links = &mut self.links[head.slot as usize];
            current = links.wait_next;
            links.wait_prev = None;
            links.wait_next = None;
            links.waiting = None;
            result.push(head);
        }
        self.prune(payer, counter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HouseId;

    fn op(slot: u32, generation: u32) -> OperationHandle {
        OperationHandle { slot, generation }
    }

    fn take(
        index: &mut PayerIndex,
        payer: PayerAccount,
        counter: CounterId,
    ) -> Vec<OperationHandle> {
        let mut result = Vec::new();
        index.take_funds(payer, counter, &mut result);
        result
    }

    #[test]
    fn accounts_and_counter_groups_are_independent_and_reused() {
        let mut index = PayerIndex::new(4);
        let entity = SlotHandle {
            slot: 7,
            generation: 2,
        };
        let payer = PayerAccount::Entity(entity);
        let house = PayerAccount::House(HouseId(1));
        let first = op(0, 0);
        let second = op(1, 0);
        let third = op(2, 0);
        index.register(first, Some(payer));
        index.register(second, Some(payer));
        index.register(third, Some(house));
        index.block(first, payer, CounterId(1));
        index.block(second, payer, CounterId(2));
        index.block(third, house, CounterId(1));
        assert_eq!(take(&mut index, payer, CounterId(1)), vec![first]);
        assert_eq!(take(&mut index, house, CounterId(1)), vec![third]);
        index.unregister(first, Some(payer));
        let mut live = Vec::new();
        index.visit_entity(entity, |handle| live.push(handle));
        assert_eq!(live, vec![second]);
        index.unregister(second, Some(payer));
        assert!(take(&mut index, payer, CounterId(2)).is_empty());
        let replacement = PayerAccount::Entity(SlotHandle {
            slot: 7,
            generation: 3,
        });
        let reused = op(1, 1);
        index.register(reused, Some(replacement));
        index.block(reused, replacement, CounterId(2));
        assert!(take(&mut index, payer, CounterId(2)).is_empty());
        assert_eq!(take(&mut index, replacement, CounterId(2)), vec![reused]);
        index.unregister(reused, Some(replacement));
        index.unregister(third, Some(house));
    }

    #[test]
    fn retiring_payer_detaches_before_new_generation_and_late_release() {
        let mut index = PayerIndex::new(2);
        let old = SlotHandle {
            slot: 7,
            generation: 2,
        };
        let new = SlotHandle {
            slot: 7,
            generation: 3,
        };
        let old_payer = PayerAccount::Entity(old);
        let new_payer = PayerAccount::Entity(new);
        let completing = op(0, 0);
        let waiting = op(1, 0);
        let replacement = op(2, 0);
        index.register(completing, Some(old_payer));
        index.register(waiting, Some(old_payer));
        index.block(waiting, old_payer, CounterId(1));

        let mut detached = Vec::new();
        index.detach_entity(old, |handle| detached.push(handle));
        detached.sort_unstable();
        assert_eq!(detached, vec![completing, waiting]);
        assert!(take(&mut index, old_payer, CounterId(1)).is_empty());

        index.register(replacement, Some(new_payer));
        index.block(replacement, new_payer, CounterId(1));
        index.unregister(completing, Some(old_payer));
        index.unregister(waiting, Some(old_payer));
        assert_eq!(take(&mut index, new_payer, CounterId(1)), vec![replacement]);
        let mut live = Vec::new();
        index.visit_entity(new, |handle| live.push(handle));
        assert_eq!(live, vec![replacement]);
        index.unregister(replacement, Some(new_payer));
    }
}
