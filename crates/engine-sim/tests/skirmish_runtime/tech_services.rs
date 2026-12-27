// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};

const INI: &str = r#"
[Tag:InfantryTechAccess]
[Status:TechInfantryRegen]
Period=50
Pulse=TechInfantryPulse
[Event:TechInfantryPulse]
Event=OnCustomSignal(TechInfantryPulse)
Condition=Cond_HasTag(OwnerHouse,InfantryTechAccess),Cond_ValueLT(HP(Self),MaxHP(Self))
Effect=Eff_Heal(Self,20)
[Entity:Provider]
Events=Grant
[Event:Grant]
Event=OnSpawn
Effect=Eff_SetTag(OwnerHouse,InfantryTechAccess,true)
[Entity:Patient]
Vitality.MaxHP=100
Statuses=TechInfantryRegen
Events=Wound
[Event:Wound]
Event=OnSpawn
Effect=Eff_DealDamage(Self,50)
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..6).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn pos(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

#[test]
fn tech_hospital_pulse_heals_only_when_the_house_holds_access() {
    let compiled = compile_ini("tech-services.ini", INI).unwrap();
    let s = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: s.template("Patient").unwrap(),
        house: HouseId(0),
        position: pos(2, 2),
    }])
    .unwrap();
    let patient = sim.entities().next().unwrap();
    assert_eq!(sim.health(patient).unwrap().0, 50);
    for _ in 0..60 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(patient).unwrap().0, 50, "no provider, no heal");
    sim.step(&[Command::Spawn {
        template: s.template("Provider").unwrap(),
        house: HouseId(0),
        position: pos(4, 4),
    }])
    .unwrap();
    for _ in 0..60 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(patient).unwrap().0, 70);
}
