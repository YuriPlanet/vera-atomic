// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn spawn(symbols: &Symbols, name: &str, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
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
                .collect(),
        )
        .unwrap(),
    )
}

#[test]
fn birth_filter_and_transform_use_effective_template_tags() {
    let fixture = include_str!("../fixtures/auto_name_tag.ini");
    for enabled in [true, false] {
        let input = if enabled {
            fixture.to_owned()
        } else {
            fixture.replace("AutoNameTag=yes", "AutoNameTag=no")
        };
        let compiled = compile_ini("auto-name-tag.ini", &input).unwrap();
        let symbols = compiled.symbols;
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        sim.step(&[spawn(&symbols, "Target", 1), spawn(&symbols, "Probe", 2)])
            .unwrap();
        let old = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Target"))
            .unwrap();
        let target_tag = symbols.tag("Target").unwrap();
        assert_eq!(sim.has_tag(ScopeTarget::Entity(old), target_tag), enabled);
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(old), symbols.tag("Found").unwrap()),
            enabled
        );
        assert_eq!(sim.health(old).unwrap().0, 50);
        sim.step(&[]).unwrap();
        let replacement = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Replacement"))
            .unwrap();
        assert_ne!(old, replacement);
        assert_eq!(sim.health(replacement).unwrap().0, 100);
        assert!(sim.has_tag(ScopeTarget::Entity(replacement), target_tag));
        assert!(!sim.has_tag(
            ScopeTarget::Entity(replacement),
            symbols.tag("Replacement").unwrap()
        ));
        // The replacement's manually configured Target tag also passes the filter.
        sim.step(&[spawn(&symbols, "Probe", 3)]).unwrap();
        assert!(sim.has_tag(
            ScopeTarget::Entity(replacement),
            symbols.tag("Found").unwrap()
        ));
    }
}
