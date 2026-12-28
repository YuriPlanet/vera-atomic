// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{RenderFramePacket, fx::CueKind};
use engine_sim::{Command, HouseId, HouseSetup, Position};

const RULES: &str = "
[Entity:Emitter]
Abilities=Shot
Vitality.MaxHP=100
[Entity:Target]
Vitality.MaxHP=100
[SearchArea:Near]
Radius=5
[Ability:Shot]
SearchArea=Near
TriggerMode=Auto
Cooldown=12
Effects=Eff_DealDamage(Target,10)
[Ability:Second]
SearchArea=Near
TriggerMode=Auto
Cooldown=20
Effects=Eff_DealDamage(Target,10)
[Ability:Other]
Effects=Eff_DealDamage(Self,1)
";

fn text() -> String {
    let art = "Kind=SHP\nImage=test.shp\nPalette=test.pal";
    let mut input = format!("[Visual:Emitter]\n{art}\n[Layer:Emitter:Base]\n{art}\nSlot=Ring\n");
    for index in 1..=3 {
        input += &format!(
            "[Layer:Emitter:Step{index}]\n{art}\nSlot=Ring\nPriority=1\nWhen.RearmStage=Shot|Second,{index},4\n"
        );
    }
    input
}

#[test]
fn rearm_rejects_unknown_non_weapon_and_invalid_stage_lists() {
    let c = engine_schema::compile_ini("rules", RULES).unwrap();
    for bad in [
        "Shot",
        "Shot,0,1",
        "Shot,4,4",
        "Shot,3,4,1",
        "Shot|Shot,1,4",
        "Missing,2,4",
        "Shot|,1,4",
        "Other,1,4",
        "Shot,-1,4",
        "Shot,3,256",
    ] {
        let input = text().replace("Shot|Second,1,4", bad);
        let error = VisualConfig::compile("visuals", &input, &c.rules, &c.symbols).expect_err(bad);
        assert!(error.message.contains("When.RearmStage"), "{bad} {error:?}");
    }
}

fn active(
    slots: &mut Slots,
    host: &SessionHost,
    config: &VisualConfig,
    frame: &RenderFramePacket,
    actor: Option<&Entity>,
) -> Option<usize> {
    slots.begin();
    slots.observe_cues(Some(config), frame, &frame.transient_fx.cues);
    let selected = actor.map(|actor| {
        let poses = slots
            .select(
                config.layers(actor.template_id),
                actor,
                Some(host),
                frame.frame,
                None,
                None,
            )
            .poses;
        assert_eq!(poses.iter().flatten().count(), 1);
        poses.iter().position(Option::is_some).unwrap()
    });
    slots.finish();
    selected
}

#[test]
fn observed_shot_follows_actual_cooldown_without_revealing_an_unseen_release() {
    let c = engine_schema::compile_ini("rules", RULES).unwrap();
    let config = VisualConfig::compile("visuals", &text(), &c.rules, &c.symbols).unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        land_type: 0,
                        edges: 15,
                        blocked: false,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let setup = ["Emitter", "Target"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Command::Spawn {
            template: c.symbols.template(name).unwrap(),
            house: HouseId(i as u32),
            position: Position {
                x: SimFixed::from_bits(((i as i64 * 2) << 32) + (1 << 31)),
                y: SimFixed::from_bits(1 << 31),
            },
        })
        .collect::<Vec<_>>();
    let mut host = SessionHost::new(
        map,
        c,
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
    let mut observed = Slots::default();
    let mut interrupted = Slots::default();
    for age in 0..=12 {
        host.step(if age == 0 { &setup } else { &[] }).unwrap();
        let mut frame = host.snapshot();
        frame.transient_fx = host.presentation_frame();
        let emitter = host.symbols().template("Emitter").unwrap().0;
        let actor = frame
            .entities
            .iter()
            .find(|e| e.template_id == emitter)
            .unwrap();
        let fire = frame.transient_fx.cues.iter().any(|c| {
            matches!(c.kind,
            CueKind::WeaponFired{source, ..} if source == actor.handle)
        });
        assert_eq!(fire, age == 0 || age == 12, "age {age}");
        let expected = match age {
            0..=3 | 12 => 3,
            4..=6 => 2,
            7..=9 => 1,
            _ => 0,
        };
        for _ in 0..2 {
            assert_eq!(
                active(&mut observed, &host, &config, &frame, Some(actor)),
                Some(expected),
                "age {age}"
            );
        }
        if age == 3 {
            observed = Slots::compatible(&observed, Some(&config), Some(&config));
        }
        let visible = (age != 1).then_some(actor);
        assert_eq!(
            active(&mut interrupted, &host, &config, &frame, visible),
            match age {
                0 | 12 => Some(3),
                1 => None,
                _ => Some(0),
            }
        );
        if age == 0 {
            let mut masked = *actor;
            masked.identity = Identity::Appearance {
                house: None,
                manual_attack: false,
            };
            let mut hidden = Slots::default();
            assert_eq!(
                active(&mut hidden, &host, &config, &frame, Some(&masked)),
                Some(0)
            );
            assert_eq!(
                active(&mut hidden, &host, &config, &frame, Some(actor)),
                Some(0)
            );
        }
    }
}
