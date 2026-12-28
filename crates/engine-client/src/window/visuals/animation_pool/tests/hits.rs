// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{Gauge, fx::Hit};

fn binding() -> String {
    CONFIG.replace("Trigger=ProjectileArrived\nSubject=Shell",
      "Trigger=DamageApplied\nSubject=Tank\nWarhead=Blast\nCrossBelow=50,25\nFootprint=yes\nFollow=yes\nScatterRadius=96\nChance=100")
}

#[test]
fn impact_requires_a_live_crossing_and_stops_on_repair_or_handle_reuse() {
    let (config, mut assets, bounds, _, tank) = fixture(&binding());
    let compiled = compile_ini("rules.ini", RULES).unwrap();
    let blast = compiled
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Warhead)
        .unwrap()
        .id;
    for (prev, hp, warhead, count) in [
        (51, 50, Some(blast), 0),
        (50, 49, Some(blast), 2),
        (26, 25, Some(blast), 0),
        (25, 24, Some(blast), 2),
        (75, 1, Some(blast), 2),
        (75, 0, Some(blast), 0),
        (50, 49, None, 0),
        (49, 26, Some(blast), 0),
    ] {
        for reason in ["reuse", "healed", "masked"] {
            let mut pool = Pool::default();
            let mut entity = crate::window::visuals::runtime_tests::entity(4, tank, 0, 0);
            entity.health = Some(Gauge {
                current: hp,
                maximum: 100,
            });
            let mut frame = RenderFramePacket {
                frame: 2,
                entities: vec![entity],
                ..Default::default()
            };
            let event = Cue {
                frame: 2,
                sequence: 0,
                kind: CueKind::DamageApplied {
                    entity: Handle(4),
                    template: tank,
                    pose: Some(pose(0, 0)),
                    hit: Hit {
                        alerts_owner: true,
                        alerts_ally: false,
                        previous: prev,
                        current: hp,
                        maximum: 100,
                        warhead,
                    },
                },
            };
            let mut run = |f: &RenderFramePacket, cues: &[Cue]| {
                let mut scene = SpriteScene::default();
                let observation = pool.begin(&config, f, None);
                assert_eq!(
                    pool.update(
                        &config,
                        &mut assets,
                        &mut scene,
                        Input {
                            observation,
                            cues,
                            muzzles: &BTreeMap::new(),
                            bounds: Some(bounds)
                        }
                    )
                    .unwrap(),
                    0
                );
                scene.instances
            };
            let visible = run(&frame, &[event]);
            assert_eq!(visible.len(), count, "{prev}->{hp}");
            for (index, item) in visible.iter().enumerate() {
                let [x, y, _] = item.position;
                assert!(((x - index as f32).hypot(y) - 96. / 256.).abs() < 0.001);
                assert!(!item.frame.writes_depth());
            }
            frame.frame += 1;
            match reason {
                "reuse" => frame.entities[0].handle = Handle((1 << 32) | 4),
                "healed" => frame.entities[0].health.as_mut().unwrap().current = 50,
                _ => {
                    frame.entities[0].identity = engine_render_proto::Identity::Appearance {
                        house: Some(0),
                        manual_attack: true,
                    }
                }
            }
            assert!(run(&frame, &[]).is_empty());
        }
    }
}
#[test]
fn impact_constraints_are_checked_at_compile_time() {
    let rules = compile_ini("rules.ini", RULES).unwrap();
    for (key, value) in [
        ("50,25", "50,50"),
        ("50,25", "25,50"),
        ("50,25", "101"),
        ("50,25", "0"),
        ("Chance=100", "Chance=0"),
        ("Chance=100", "Chance=101"),
        ("ScatterRadius=96", "ScatterRadius=128"),
        ("Blast", "Unknown"),
        ("DamageApplied", "EntityDestroyed"),
    ] {
        assert!(
            VisualConfig::compile(
                "visuals.ini",
                &binding().replace(key, value),
                &rules.rules,
                &rules.symbols
            )
            .is_err(),
            "{value}"
        );
    }
}

#[test]
fn shared_damage_animation_filters_on_warhead_without_requiring_a_template_list() {
    let text = CONFIG.replace(
        "ProjectileArrived\nSubject=Shell",
        "DamageApplied\nSubject=*\nWarhead=Blast",
    );
    let (config, mut assets, bounds, shell, tank) = fixture(&text);
    let mut pool = animation_pool::Pool::default();
    let mut scene = SpriteScene::default();
    let frame = RenderFramePacket {
        frame: 4,
        ..Default::default()
    };
    let (&warhead, _) = config
        .animations
        .by_damage_warhead
        .first_key_value()
        .unwrap();
    let cues = [(shell, Some(warhead)), (tank, Some(warhead)), (tank, None)]
        .into_iter()
        .enumerate()
        .map(|(i, (template, wh))| Cue {
            frame: 4,
            sequence: i as u32,
            kind: CueKind::DamageApplied {
                entity: Handle(i as u64),
                template,
                pose: Some(pose(i as i64, 0)),
                hit: engine_render_proto::fx::Hit {
                    alerts_owner: true,
                    alerts_ally: false,
                    warhead: wh,
                    previous: 10,
                    current: 5,
                    maximum: 10,
                },
            },
        })
        .collect::<Vec<_>>();
    let observation = pool.begin(&config, &frame, None);
    pool.update(
        &config,
        &mut assets,
        &mut scene,
        Input {
            observation,
            cues: &cues,
            muzzles: &BTreeMap::new(),
            bounds: Some(bounds),
        },
    )
    .unwrap();
    assert_eq!(scene.instances.len(), 2);
    let rules = compile_ini("rules.ini", RULES).unwrap();
    for invalid in [
        text.replace("Warhead=Blast", ""),
        text.replace("Subject=*", "Subject=*\nFootprint=yes"),
        text.replace("DamageApplied", "EntityDestroyed"),
    ] {
        assert!(VisualConfig::compile("bad.ini", &invalid, &rules.rules, &rules.symbols).is_err());
    }
}
