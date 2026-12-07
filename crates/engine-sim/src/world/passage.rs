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
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    #[test]
    fn passage_uses_house_tags_visibility_order_and_budget() {
        let base = "[Tag:Cloaked]\n[Tag:Detector]\n[Entity:Mover]\n[Entity:Target]\nTags=Cloaked\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\n[Entity:Sensor]\nTags=Detector\nVisibility.DetectorArea=Detection\n[SearchArea:Detection]\nRadius=8\n";
        let ini = format!(
            "{base}\n[Pathfinding]\nPassageRules=Rule(Mover,Target,Self,Any,Cost(1)),Rule(Mover,Target,Ally,Any,Cost(2)),Rule(Mover,Target,Enemy,Hidden,Prospective(3)),Rule(Mover,Target,Enemy,Visible,Block)\n"
        );
        let ordinary = compile_ini("ordinary", base).unwrap();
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
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect();
        let map = Arc::new(StaticMap::from_cells(cells).unwrap());
        assert!(Sim::try_new_on_map(authored.rules.clone(), houses.clone(), map.clone()).is_err());
        let mut sim = Sim::try_new_on_map(ordinary.rules, houses, map).unwrap();
        let mover = ordinary.symbols.template("Mover").unwrap();
        let target = ordinary.symbols.template("Target").unwrap();
        let sensor = ordinary.symbols.template("Sensor").unwrap();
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
        // Runtime activation is deliberately gated until canonical rule encoding lands.
        sim.rules = authored.rules;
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
