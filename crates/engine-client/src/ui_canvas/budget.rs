// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A shared, bounded allowance for one HUD frame.

use super::NodeId;

/// Maximum generated HUD quads in a frame, including a conservative glyph allowance.
pub const MAX_HUD_QUADS: usize = 65_536;

#[derive(Clone, Debug)]
pub struct HudBudget {
    remaining: usize,
    current: Option<NodeId>,
    exceeded: Option<NodeId>,
}

impl Default for HudBudget {
    fn default() -> Self {
        Self::new(MAX_HUD_QUADS)
    }
}

impl HudBudget {
    pub fn new(limit: usize) -> Self {
        Self {
            remaining: limit,
            current: None,
            exceeded: None,
        }
    }

    pub fn enter(&mut self, node: NodeId) {
        self.current = Some(node);
    }

    pub fn remaining(&self) -> usize {
        self.remaining
    }

    /// Reserve up to `requested` units before allocating or expanding the primitives.
    pub fn take(&mut self, requested: usize) -> usize {
        let granted = requested.min(self.remaining);
        self.remaining -= granted;
        if granted < requested && self.exceeded.is_none() {
            self.exceeded = self.current;
        }
        granted
    }

    pub fn exceeded(&self) -> Option<NodeId> {
        self.exceeded
    }

    /// Limit text before glyph rasterization; CJK fonts use at most 24×22 pixels.
    pub fn text(&mut self, value: &str) -> String {
        let mut output = String::new();
        for ch in value.chars() {
            let cost = if ch.is_ascii() { 21 } else { 528 };
            if self.take(cost) != cost {
                break;
            }
            output.push(ch);
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhaustion_preserves_first_responsible_node() {
        let mut budget = HudBudget::new(3);
        budget.enter(NodeId(2));
        assert_eq!(budget.take(2), 2);
        budget.enter(NodeId(7));
        assert_eq!(budget.take(4), 1);
        budget.enter(NodeId(8));
        assert_eq!(budget.take(1), 0);
        assert_eq!(budget.exceeded(), Some(NodeId(7)));
    }
}
