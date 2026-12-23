// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};

use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;
#[test]
fn preview_local_and_targeted_placement_share_surface_policy() {
    for exclusive in [false, true] {
        for (policy, legal) in [
            ("", false),
            ("\nFootprint.Surfaces=Ground", false),
            ("\nFootprint.Surfaces=Ground|Water", true),
        ] {
            for targeted in [false, true] {
                let placement = if targeted {
                    "CastSteps=Pick\n[CastStep:Pick]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)"
                } else {
                    "Effects=Eff_PlaceBlueprint(Self)"
                };
                let ini = format!(
                    "[Entity:Plan]\nOccupiesCell={exclusive}\nFootprint=Rect(2,1){policy}\nBlueprint=yes\nAbilities=Place\n[Ability:Place]\nTriggerMode=Active\n{placement}\n"
                );
                let compiled = compile_ini("shore.ini", &ini).unwrap();
                let cells = (0..2)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                land_type: if x == 0 { 0 } else { 3 },
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect();
                let map = Arc::new(StaticMap::from_cells(cells).unwrap());
                let mut sim = Sim::try_new_on_map(
                    compiled.rules,
                    vec![HouseSetup {
                        side: 0,
                        alliance: 0,
                    }],
                    map,
                )
                .unwrap();
                let house = HouseId(0);
                let anchor = CellCoord { x: 0, y: 0 };
                sim.step(&[Command::Spawn {
                    house,
                    template: compiled.symbols.template("Plan").unwrap(),
                    position: Position {
                        x: engine_math::SimFixed::from_bits(1 << 31),
                        y: engine_math::SimFixed::from_bits(1 << 31),
                    },
                }])
                .unwrap();
                let caster = sim.entities().next().unwrap();
                assert_eq!(
                    sim.preview_blueprint_at(house, caster, anchor)
                        .unwrap()
                        .valid,
                    legal
                );
                sim.step(&[Command::RequestAbility {
                    house,
                    caster: caster.into(),
                    ability: compiled.symbols.ability("Place").unwrap(),
                }])
                .unwrap();
                if targeted {
                    let cast = sim.cast_sessions(caster)[0].id;
                    sim.step(&[Command::SelectAbilityTarget {
                        stage: 0,
                        attempt: 0,
                        house,
                        caster: caster.into(),
                        cast,
                        target: AbilityTarget::Cell(anchor),
                    }])
                    .unwrap();
                }
                assert_eq!(sim.is_blueprint_pending(caster), Some(!legal), "{ini}");
            }
        }
    }
}
