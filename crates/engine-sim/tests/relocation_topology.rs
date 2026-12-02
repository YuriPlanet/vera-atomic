// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{HouseSetup, RuntimeUnsupported, Sim};
use std::sync::Arc;

#[test]
fn relocation_requires_a_later_sequence_for_topology_changes() {
    let input = "\
[Entity:Caster]
Abilities=Cast
[Entity:New]
[Ability:Cast]
TriggerMode=Active
CastSteps=Capture,Land
[CastStep:Capture]
Input=Cell
CaptureArea=Group
[CastStep:Land]
Input=Cell
Effects=Eff_Relocate(TargetGroup,TargetCell),Eff_TransformEntity(Self,New)
[SearchArea:Group]
Radius=1
IndexTag=Caster";
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let compiled = compile_ini("mixed-relocation.ini", input).unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let error = match Sim::try_new_on_map(compiled.rules, houses.clone(), Arc::clone(&map)) {
        Ok(_) => panic!("mixed immediate topology accepted"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Entity(caster))
    );

    let sequenced = input.replace("Eff_TransformEntity(Self,New)", "Later")
        + "\n[Effect:Later]\nSequence=Morph\n[Effect:Morph]\nOp=Eff_TransformEntity(Self,New)\n";
    let compiled = compile_ini("sequenced-relocation.ini", &sequenced).unwrap();
    assert!(Sim::try_new_on_map(compiled.rules, houses, map).is_ok());
}
