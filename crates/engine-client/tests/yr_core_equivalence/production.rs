// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared fixtures for real production queues. Every command still passes
//! through Match::step and all three canonical state hashes.
use super::*;
use std::collections::BTreeSet;
pub(super) const PLAYER: HouseId = HouseId(0);

pub(super) fn arena(input: Compilation, size: i32, rival: u32) -> Sim {
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..size)
        .flat_map(|y| (0..size).map(move |x| (CellCoord { x, y }, ground)))
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let houses = [0, rival, 9]
        .into_iter()
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect::<Vec<_>>();
    Sim::try_start_on_map(input.rules, houses, map, &InitialScene::default(), &[]).unwrap()
}

pub(super) fn cash(sim: &Sim, s: &Symbols) -> i64 {
    sim.counter(
        ScopeTarget::House(PLAYER),
        s.counter("Economy_Credits").unwrap(),
    )
    .unwrap()
}

// A failed placement is not a search primitive. Preview the actual blueprint,
// then confirm the same cell on all three independently loaded worlds.
pub(super) fn place_existing(m: &mut Match, s: &Symbols, id: EntityId) {
    let target = (4..32)
        .step_by(2)
        .flat_map(|y| (4..32).step_by(2).map(move |x| CellCoord { x, y }))
        .find(|&at| {
            m.sims[0]
                .preview_blueprint_at(PLAYER, id, at)
                .unwrap()
                .valid
        })
        .expect("no legal blueprint anchor near the yards");
    for sim in &m.sims {
        assert!(sim.preview_blueprint_at(PLAYER, id, target).unwrap().valid);
    }
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: id.into(),
        ability: s.ability("Ability_PlaceBuilding").unwrap(),
    }]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: id.into(),
        cast: m.sims[0].cast_sessions(id)[0].id,
        target: AbilityTarget::Cell(target),
    }]);
    for sim in &m.sims {
        assert_eq!(sim.is_blueprint_pending(id), Some(false));
        assert_eq!(sim.position(id).unwrap().cell_floor(), target);
    }
}

pub(super) fn place_blueprint(m: &mut Match, s: &Symbols, name: &str) -> EntityId {
    let before: BTreeSet<_> = m.sims[0].entities().collect();
    m.step(&[spawn(s, PLAYER, name, 2, 2)]);
    let sim = &m.sims[0];
    let id = sim
        .entities()
        .find(|e| !before.contains(e) && sim.template(*e) == s.template(name))
        .unwrap_or_else(|| panic!("missing blueprint {name}"));
    place_existing(m, s, id);
    id
}

pub(super) fn produce(
    m: &mut Match,
    s: &Symbols,
    factory: EntityId,
    ability: &str,
    product: &str,
    expected_cost: i64,
) -> EntityId {
    let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
    let cash_before = cash(&m.sims[0], s);
    let ability_id = s.ability(ability).unwrap();
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: factory.into(),
        ability: ability_id,
    }]);
    for sim in &m.sims {
        let orders = sim.production_queue(factory);
        assert_eq!(
            orders.iter().filter(|o| o.ability == ability_id).count(),
            1,
            "{ability} must be queued exactly once"
        );
    }
    let prod_t = s.template(product).unwrap();
    for _ in 0..6000 {
        m.step(&[]);
        if let Some(found) = m.sims[0]
            .entities()
            .find(|e| !before.contains(e) && m.sims[0].template(*e) == Some(prod_t))
        {
            for sim in &m.sims {
                assert_eq!(sim.template(found), Some(prod_t));
                assert_eq!(sim.owner(found), Some(PLAYER));
                assert_eq!(
                    cash_before - cash(sim, s),
                    expected_cost,
                    "{ability} exact cost charged"
                );
            }
            return found;
        }
    }
    panic!("{ability} timed out producing {product}");
}
