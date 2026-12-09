// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim};

fn balanced_sum(depth: usize) -> String {
    if depth == 0 {
        "1".to_owned()
    } else {
        let child = balanced_sum(depth - 1);
        format!("Add({child},{child})")
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..2)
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

fn spawn(template: TemplateId, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

#[test]
fn rejected_value_work_cannot_spend_sibling_placement_budget_after_rename() {
    // A depth-five balanced expression has 63 operations. Repeated evaluations
    // exceed the per-frame effect work budget by less than one expression.
    let expression = balanced_sum(5);
    let value_count = engine_sim::MAX_FRAME_EFFECT_WORK / 63 + 1;
    let values = std::iter::repeat_n("Eff_AddCounter(Self,C,Expensive)", value_count)
        .collect::<Vec<_>>()
        .join(",");
    // If these sibling writes are collected before value work rejects the
    // bucket, they exhaust placement work and starve the later independent root.
    let placements = std::iter::repeat_n(
        "Eff_ApplyTileEffect(Self,Field)",
        engine_sim::TILE_PLACEMENTS_PER_FRAME,
    )
    .collect::<Vec<_>>()
    .join(",");

    for (tile_event, value_event) in [("Alpha", "Zulu"), ("Zulu", "Alpha")] {
        let input = format!(
            "[Tag:Committed]\n\
[Counter:C]\nScope=Entity\nMin=0\nMax=100000\nInitial=0\n\
[ValueExpr:Expensive]\nExpr={expression}\n\
[TileEffect:Field]\nDuration=4\nInterval=2\nSignal=Pulse\n\
[Entity:Compete]\nEvents={tile_event},{value_event}\nCounters=C\n\
[Entity:Probe]\nEvents=ProbeEvent\n\
[Event:{tile_event}]\nEvent=OnSpawn\nEffect={placements}\n\
[Event:{value_event}]\nEvent=OnSpawn\nEffect=Eff_SetTag(Self,Committed,true),{values}\n\
[Event:ProbeEvent]\nEvent=OnSpawn\nEffect=Eff_ApplyTileEffect(Self,Field)\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nGlobal=yes\n"
        );
        let compiled = compile_ini("value-budget-rename.ini", &input).unwrap();
        assert_eq!(compiled.rules.value_exprs[0].ops.len(), 63);
        let compete = compiled.symbols.template("Compete").unwrap();
        let probe = compiled.symbols.template("Probe").unwrap();
        let counter = compiled.symbols.counter("C").unwrap();
        let committed = compiled.symbols.tag("Committed").unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        sim.step(&[spawn(compete, 0), spawn(probe, 1)]).unwrap();
        let host = sim.entities().next().unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(host), counter), Some(0));
        assert!(!sim.has_tag(ScopeTarget::Entity(host), committed));
        assert_eq!(sim.active_tile_effects(), 1, "tile event {tile_event}");
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::EffectWorkLimit),
            "missing value work failure for tile event {tile_event}"
        );
        assert!(
            sim.diagnostics()
                .iter()
                .all(|d| d.kind != DiagnosticKind::TilePlacementLimit),
            "later root lost placement work for tile event {tile_event}"
        );
    }
}
