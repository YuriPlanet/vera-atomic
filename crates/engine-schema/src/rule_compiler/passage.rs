// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Ordered, observer-relative occupancy decisions for path search.
use super::parse::{Index, Parse, call};
use crate::TagId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassageRelation {
    Any,
    SameHouse,
    Ally,
    Enemy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassageVisibility {
    Any,
    Visible,
    Hidden,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassageDecision {
    Block,
    /// Additional cost in orthogonal step units; existing admission still applies.
    Cost(u32),
    /// Search may anticipate clearance, but actual entry still requires a lease.
    Prospective(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PassageRule {
    pub mover_tag: Option<TagId>,
    pub occupant_tag: Option<TagId>,
    pub relation: PassageRelation,
    pub visibility: PassageVisibility,
    pub decision: PassageDecision,
}

impl Parse for PassageRule {
    fn parse(text: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(text)?;
        let [mover, occupant, relation, visibility, decision] = args.as_slice() else {
            return Err("expected Rule(mover,occupant,relation,visibility,decision)".into());
        };
        if name != "Rule" {
            return Err("expected Rule(mover,occupant,relation,visibility,decision)".into());
        }
        let tag = |s: &str, index: &mut Index| {
            if s == "Any" {
                Ok(None)
            } else {
                TagId::parse(s, index).map(Some)
            }
        };
        let relation = match *relation {
            "Any" => PassageRelation::Any,
            "Self" => PassageRelation::SameHouse,
            "Ally" => PassageRelation::Ally,
            "Enemy" => PassageRelation::Enemy,
            _ => return Err(format!("invalid passage relation {relation}")),
        };
        let visibility = match *visibility {
            "Any" => PassageVisibility::Any,
            "Visible" => PassageVisibility::Visible,
            "Hidden" => PassageVisibility::Hidden,
            _ => return Err(format!("invalid passage visibility {visibility}")),
        };
        let (decision_name, decision_args) = call(decision)?;
        let decision = match (decision_name, decision_args.as_slice()) {
            ("Block", []) if !decision.contains('(') => PassageDecision::Block,
            ("Cost", [value]) => PassageDecision::Cost(u32::parse(value, index)?),
            ("Prospective", [value]) => PassageDecision::Prospective(u32::parse(value, index)?),
            _ => return Err("expected Block, Cost(n), or Prospective(n)".into()),
        };
        Ok(Self {
            mover_tag: tag(mover, index)?,
            occupant_tag: tag(occupant, index)?,
            relation,
            visibility,
            decision,
        })
    }
}
