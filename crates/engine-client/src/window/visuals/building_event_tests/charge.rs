// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{presentation::audio::AudioConfig, session::SessionHost};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::Gauge;
use engine_sim::{Command, HouseId, HouseSetup, Position};

#[test]
fn charging_uses_real_work_across_health_variants_and_interruptions() {
    let rules=compile_ini("r","[Entity:B]\nAbilities=Cast\nVitality.MaxHP=100\n[Entity:T]\nVitality.MaxHP=100\n[SearchArea:Here]\nRadius=4\n[Ability:Cast]\nSearchArea=Here\nTriggerMode=Auto\nChargeTime=28\nCooldown=45\nEffects=Eff_DealDamage(Target,20)\n").unwrap();
    let art = "Kind=SHP\nImage=practice.shp\nPalette=practice.pal";
    let mut input = format!("[Visual:B]\n{art}\n[Layer:B:Idle]\n{art}\nSlot=Mode\n");
    for (i, h) in ["Above", "AtMost"].into_iter().enumerate() {
        input += &format!(
            "[Layer:B:Windup{i}]\n{art}\nSlot=Mode\nPriority=1\nWhen.Health{h}=50\nPlayback=Once\nWhen.Charging=Cast\nIdle.Ticks=3\nIdle.Frames=10\n"
        );
    }
    let compile = |text: &str| VisualConfig::compile("v", text, &rules.rules, &rules.symbols);
    for s in [
        "When.Charging=Unknown",
        "When.Charging=Cast\nIdle.TicksByRate=3,3,3,3,3,3",
    ] {
        assert!(compile(&input.replace("When.Charging=Cast", s)).is_err());
    }
    let cfg = compile(&input).unwrap();
    let audio = AudioConfig::compile(
        "a",
        "[Sound:Power]\nAsset=power.wav\nDuration=28\n[Cue:Charge:Cast]\nSound=Power",
        &rules.symbols,
    )
    .unwrap();
    let b = rules.symbols.template("B").unwrap();
    let t = rules.symbols.template("T").unwrap();
    let map = StaticMap::from_cells(
        (0..3)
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
    .unwrap();
    let mut host = SessionHost::new(
        map,
        rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        vec![],
    )
    .unwrap();
    host.enable_presentation();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits(x),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let mut slots = Slots::default();
    for elapsed in 0..25 {
        match elapsed {
            0 => host.step(&[spawn(b, 0, 1 << 31), spawn(t, 1, 5 << 31)]),
            23 => host.step(&[Command::SetAlliance {
                house: HouseId(1),
                alliance: 0,
            }]),
            _ => host.step(&[]),
        }
        .unwrap();
        let scene = host.snapshot();
        let mut tower = *scene
            .entities
            .iter()
            .find(|e| e.template_id == b.0)
            .unwrap();
        tower.health = Some(Gauge {
            current: if elapsed < 15 { 51 } else { 50 },
            maximum: 100,
        });
        let cues = host.presentation_frame().cues;
        assert_eq!(audio.triggers(&cues).len(), usize::from(elapsed == 0));
        slots.begin();
        let p = slots
            .select(
                cfg.layers(b.0),
                &tower,
                Some(&host),
                1000 + elapsed * 3,
                None,
                None,
            )
            .poses;
        slots.finish();
        assert_eq!(p.iter().flatten().count(), 1);
        if elapsed < 23 {
            assert_eq!(
                p[1 + usize::from(elapsed >= 15)],
                Some(VisualPose::Idle {
                    elapsed_frames: elapsed
                })
            );
        } else {
            assert!(p[0].is_some());
        }
    }
}
