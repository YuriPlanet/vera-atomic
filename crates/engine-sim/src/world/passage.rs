// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only, budgeted per-occupant passage rule observation.
use super::*;
use engine_schema::{PassageDecision, PassageRelation, PassageVisibility};

impl Sim {
    /// Resolve the first authored match. A decision is advisory to path search;
    /// entry still requires the normal lease and event transactions.
    pub fn resolve_path_passage(
        &self,
        mover: EntityId,
        occupant: EntityId,
        budget: &mut usize,
    ) -> Result<Option<PassageDecision>, VisibilityError> {
        let mover = self
            .registry
            .get(mover)
            .filter(|&slot| self.is_alive_slot(slot))
            .ok_or(VisibilityError::InvalidObserverOrEntity)?;
        let occupant = self
            .registry
            .get(occupant)
            .filter(|&slot| self.is_alive_slot(slot))
            .ok_or(VisibilityError::InvalidObserverOrEntity)?;
        self.resolve_path_passage_slot(mover, occupant, budget)
    }

    /// Match authored rules in order for already validated live slots.
    pub(crate) fn resolve_path_passage_slot(
        &self,
        mover: SlotHandle,
        occupant: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<PassageDecision>, VisibilityError> {
        let source_house = self.entities.owners[mover.slot as usize];
        let target_house = self.entities.owners[occupant.slot as usize];
        let relation = if source_house == target_house {
            PassageRelation::SameHouse
        } else if self.house_setup[source_house.0 as usize].alliance
            == self.house_setup[target_house.0 as usize].alliance
        {
            PassageRelation::Ally
        } else {
            PassageRelation::Enemy
        };
        let mut visibility = None;
        for rule in &self.rules.pathfinding.passage_rules {
            spatial::spend(budget).map_err(|()| VisibilityError::BudgetExceeded)?;
            if rule.relation != PassageRelation::Any && rule.relation != relation {
                continue;
            }
            if rule
                .mover_tag
                .is_some_and(|tag| !self.has_tag_slot(SlotTarget::Entity(mover), tag))
                || rule
                    .occupant_tag
                    .is_some_and(|tag| !self.has_tag_slot(SlotTarget::Entity(occupant), tag))
            {
                continue;
            }
            if rule.visibility != PassageVisibility::Any {
                let visible = match visibility {
                    Some(value) => value,
                    None => {
                        let value = self
                            .visible_to_slot(source_house, occupant, budget)
                            .map_err(|()| VisibilityError::BudgetExceeded)?;
                        visibility = Some(value);
                        value
                    }
                };
                if visible != (rule.visibility == PassageVisibility::Visible) {
                    continue;
                }
            }
            return Ok(Some(rule.decision));
        }
        Ok(None)
    }

    /// Prospective entry is actionable only when the mover can receive OnContact.
    pub(crate) fn prospective_contact_allowed(
        &self,
        mover: SlotHandle,
        occupant: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, VisibilityError> {
        if !self.event_rules.listens(
            Bucket::Contact,
            self.entities.templates[mover.slot as usize],
        ) {
            return Ok(false);
        }
        Ok(matches!(
            self.resolve_path_passage_slot(mover, occupant, budget)?,
            Some(PassageDecision::Prospective(_))
        ))
    }

    /// Check current occupants immediately before entering a node. Only an
    /// authored Block prevents entry; a lease is still required separately.
    pub(crate) fn passage_entry_blocked(
        &self,
        mover: SlotHandle,
        node: engine_map::SurfaceNode,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.rules.pathfinding.passage_rules.is_empty() {
            return Ok(false);
        }
        let exclusive = self.actual_ground_occupants_node(node);
        for target in exclusive
            .into_iter()
            .flatten()
            .chain(self.nonexclusive.entries(node).iter().copied())
        {
            if target == mover || !self.is_alive_slot(target) {
                continue;
            }
            *budget = budget.checked_sub(1).ok_or(())?;
            if matches!(
                self.resolve_path_passage_slot(mover, target, budget)
                    .map_err(|_| ())?,
                Some(PassageDecision::Block)
            ) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    #[test]
    fn prospective_requires_a_matching_rule_and_contact_subscription() {
        let base = "[Entity:Opener]\nEvents=Open\n[Entity:Silent]\n[Entity:Gate]\n[Event:Open]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
        let authored =
            format!("{base}\n[Pathfinding]\nPassageRules=Rule(Any,Gate,Self,Any,Prospective(2))\n");
        let rules = compile_ini("gate-authored.ini", &authored).unwrap();
        let terrain = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let map = Arc::new(
            StaticMap::from_cells((0..3).map(|x| (CellCoord { x, y: 0 }, terrain)).collect())
                .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            rules.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let spawn = |name, x| Command::Spawn {
            template: rules.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        };
        sim.step(&[spawn("Opener", 0), spawn("Silent", 1), spawn("Gate", 2)])
            .unwrap();
        let ids: Vec<_> = sim
            .entities()
            .map(|id| sim.registry.get(id).unwrap())
            .collect();
        assert!(
            sim.prospective_contact_allowed(ids[0], ids[2], &mut 100)
                .unwrap()
        );
        assert!(
            !sim.prospective_contact_allowed(ids[1], ids[2], &mut 100)
                .unwrap()
        );
        assert!(
            !sim.prospective_contact_allowed(ids[0], ids[1], &mut 100)
                .unwrap()
        );
    }

    #[test]
    fn passage_uses_house_tags_visibility_order_and_budget() {
        let base = "[Tag:Cloaked]\n[Tag:Detector]\n[Entity:Mover]\n[Entity:Target]\nTags=Cloaked\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\n[Entity:Sensor]\nTags=Detector\nVisibility.DetectorArea=Detection\n[SearchArea:Detection]\nRadius=8\n";
        let ini = format!(
            "{base}\n[Pathfinding]\nPassageRules=Rule(Mover,Target,Self,Any,Cost(1)),Rule(Mover,Target,Ally,Any,Cost(2)),Rule(Mover,Target,Enemy,Hidden,Prospective(3)),Rule(Mover,Target,Enemy,Visible,Block)\n"
        );
        let authored = compile_ini("authored", &ini).unwrap();
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ];
        let cells = (0..10)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect();
        let map = Arc::new(StaticMap::from_cells(cells).unwrap());
        let mut sim = Sim::try_new_on_map(authored.rules, houses, map).unwrap();
        let mover = authored.symbols.template("Mover").unwrap();
        let target = authored.symbols.template("Target").unwrap();
        let sensor = authored.symbols.template("Sensor").unwrap();
        let spawn = |template, house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        };
        sim.step(&[
            spawn(mover, 0, 0),
            spawn(target, 0, 1),
            spawn(target, 1, 2),
            spawn(target, 2, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let query = |sim: &Sim, target| {
            sim.resolve_path_passage(ids[0], target, &mut 10_000)
                .unwrap()
        };
        let before = sim.state_hash();
        assert_eq!(query(&sim, ids[1]), Some(PassageDecision::Cost(1)));
        assert_eq!(query(&sim, ids[2]), Some(PassageDecision::Cost(2)));
        assert_eq!(query(&sim, ids[3]), Some(PassageDecision::Prospective(3)));
        assert_eq!(
            sim.resolve_path_passage(ids[0], ids[3], &mut 0),
            Err(VisibilityError::BudgetExceeded)
        );
        assert_eq!(
            sim.resolve_path_passage(ids[0], ids[3], &mut 3),
            Err(VisibilityError::BudgetExceeded)
        );
        assert_eq!(before, sim.state_hash());
        sim.step(&[spawn(sensor, 0, 4)]).unwrap();
        let sensor_id = sim
            .entities()
            .find(|&entity| sim.template(entity) == Some(sensor))
            .unwrap();
        assert_eq!(query(&sim, sensor_id), None);
        assert_eq!(query(&sim, ids[3]), Some(PassageDecision::Block));
    }
}
