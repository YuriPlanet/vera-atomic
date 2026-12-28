// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires installed retail art and an offscreen GPU"]
fn retail_skirmish_repair_cursors_use_distinct_rows() {
    let mut w = World::alamo();
    w.camera.size = [170., 146.];
    w.camera.center[1] -= 46.;
    let base = w.draw("tool-pointer", "empty");
    let start = Instant::now();
    let mut samples = vec![];
    for (ability, denied, label, start_frame) in [
        ("Structure_Repair", false, "button", 170),
        ("Engineer_Repair", false, "engineer", 150),
        ("Structure_Repair", true, "denied", 190),
        ("Engineer_Defuse", false, "disarm", 369),
    ] {
        let id = w.host.symbols().ability(ability).unwrap();
        let cfg = w.visuals.config().unwrap();
        let state = if denied {
            cfg.cursors.denied[&id.0]
        } else {
            cfg.ability_cursor(id).unwrap()
        };
        let clip = &cfg.cursors.clips[&state];
        assert_eq!(clip.start, start_frame);
        let count = clip.frames;
        let mut sequence = Vec::new();
        for n in 0..=count {
            let pixels = w.render_view(
                true,
                None,
                Some((state, start + Duration::from_millis(64 * u64::from(n)))),
            );
            if n == count {
                assert_eq!(&pixels, &sequence[0], "wrong wrap: {label}");
                break;
            }
            assert_ne!(&pixels, &base, "missing pointer: {label} {n}");
            capture::png(
                "tool-pointer",
                &format!("{label}-{n:02}"),
                w.camera.size.map(|v| v as u32),
                &pixels,
            );
            sequence.push(pixels);
        }
        if label == "disarm" {
            assert_eq!(count, 1, "zero-rate cursor must stay on its first frame");
        } else if !denied {
            assert!(
                sequence.iter().skip(1).any(|p| p != &sequence[0]),
                "static {label}"
            );
        }
        samples.push(sequence.remove(0));
    }
    assert_ne!(samples[0], samples[1]);
    assert_ne!(samples[0], samples[2]);
    assert_ne!(samples[1], samples[3]);
}

#[test]
#[ignore = "requires installed retail art and an offscreen GPU"]
fn retail_skirmish_power_and_repair_markers_reflow() {
    // Two viewers become allies mid-test. Keep a third opponent in a legal start slot.
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    beams::place(&mut w, "NAPOWR", [-3, 0]);
    let radar = beams::place(&mut w, "NARADR", [5, 4]);
    for _ in 0..85 {
        w.host.step(&[]).unwrap();
    }
    let opponent = beams::spawn(&mut w, "HTNK", OPPONENT, [10, 4]);
    let initial = w.host.sim().health(radar).unwrap().0;
    let credit = w.host.symbols().counter("Economy_Credits").unwrap();
    w.host
        .step(&[
            Command::AddCounter {
                target: engine_sim::ScopeTarget::House(PLAYER),
                counter: credit,
                delta: 500,
            },
            Command::Attack {
                house: OPPONENT,
                entities: vec![opponent],
                target: radar,
            },
        ])
        .unwrap();
    for _ in 0..150 {
        w.host.step(&[]).unwrap();
        if w.host.sim().health(radar).unwrap().0 < initial {
            break;
        }
    }
    assert!(w.host.sim().health(radar).unwrap().0 < initial);
    w.host
        .step(&[Command::Despawn { entity: opponent }])
        .unwrap();
    for _ in 0..38 {
        w.host.step(&[]).unwrap();
    }
    assert!(w.host.sim().radar_enabled(PLAYER));
    w.camera.size = [368., 260.];
    w.camera.zoom = 2.;
    let mut marker_counts = vec![];
    for tick in 0..60 {
        let action = match tick {
            7 | 37 => Some("Structure_TogglePower"),
            21 | 51 => Some("Structure_Repair"),
            _ => None,
        };
        let order = action.map(|a| Command::RequestAbility {
            house: PLAYER,
            caster: radar.into(),
            ability: w.host.symbols().ability(a).unwrap(),
        });
        w.host.step(order.as_slice()).unwrap();
        w.frame = w.host.snapshot_for(PLAYER, None);
        let entity = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(radar.to_wire()))
            .unwrap();
        let x = crate::entity_xy(entity);
        w.camera.center = crate::project(x[0], x[1], entity.z as f32 / crate::Q32 as f32);
        w.camera.center[1] -= 26.;
        let pixels = w.draw("tool-power", &format!("{tick:02}"));
        let off = (7..37).contains(&tick);
        assert_eq!(w.host.sim().radar_enabled(PLAYER), !off);
        check_ring(&pixels, off, tick);
        // SHP sheets have a 55 x 43 canvas but store cropped frames.
        // Match an actual displayed part to its own decoded sequence.
        let entity = w
            .frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(radar.to_wire()))
            .unwrap();
        let (config, assets) = w.visuals.assets.as_mut().unwrap();
        let mut positions = Vec::new();
        for (key, expected) in [
            ("Layer_RepairIcon", (21..51).contains(&tick)),
            ("Layer_PowerIcon", off),
        ] {
            let index = config
                .layers(entity.template_id)
                .iter()
                .position(|layer| layer.name == key)
                .unwrap();
            let frames = (0..7)
                .map(|index_in_clip| {
                    assets
                        .resolve_layer(
                            config,
                            entity,
                            index,
                            crate::visuals::VisualPose::Frame {
                                index: index_in_clip,
                            },
                        )
                        .unwrap()
                        .frame
                })
                .collect::<Vec<_>>();
            let found = w
                .visuals
                .sprites
                .instances
                .iter()
                .filter(|p| {
                    p.entity == entity.handle
                        && frames.iter().any(|f| {
                            std::sync::Arc::ptr_eq(&p.frame, f) || f.rgba() == p.frame.rgba()
                        })
                })
                .collect::<Vec<_>>();
            assert_eq!(found.len(), usize::from(expected), "{key} frame {tick}");
            if let Some(p) = found.first() {
                assert!(!p.pickable);
                assert!(p.frame.unlit, "world lighting applied to {key}");
                positions.push(crate::project(p.position[0], p.position[1], p.position[2]));
            }
        }
        if positions.len() == 2 {
            for (a, b) in positions[0].iter().zip(positions[1]) {
                assert!(((a - b).abs() - 25.).abs() < 0.01);
            }
        }
        if marker_counts.last() != Some(&positions.len()) {
            marker_counts.push(positions.len());
        }
    }
    assert_eq!(marker_counts, [0, 1, 2, 1, 0]);
    // Same simulation tick, two real observers. The permission check must
    // happen before layout so the ally's sole marker never moves sideways.
    let alliance = w.host.houses()[PLAYER.0 as usize].alliance;
    w.host
        .step(&[Command::SetAlliance {
            house: OPPONENT,
            alliance,
        }])
        .unwrap();
    assert_eq!(w.host.sim().houses_are_allied(PLAYER, OPPONENT), Some(true));
    let request = |key| Command::RequestAbility {
        house: PLAYER,
        caster: radar.into(),
        ability: w.host.symbols().ability(key).unwrap(),
    };
    let commands = [
        request("Structure_TogglePower"),
        request("Structure_Repair"),
    ];
    let mut center = None;
    for tick in 0..16 {
        let controls = match tick {
            0 => commands.as_slice(),
            8 => &commands[..1],
            _ => &[],
        };
        w.host.step(controls).unwrap();
        for (viewer, group) in [(PLAYER, "tool-owner"), (OPPONENT, "tool-ally")] {
            w.frame = w.host.snapshot_for(viewer, None);
            let pixels = w.draw(group, &format!("{tick:02}"));
            let parts = w
                .visuals
                .sprites
                .instances
                .iter()
                .filter(|part| part.entity == Handle(radar.to_wire()) && part.frame.unlit)
                .collect::<Vec<_>>();
            let both = tick < 8 && viewer == PLAYER;
            assert_eq!(
                parts.len(),
                if both { 2 } else { 1 },
                "viewer {viewer:?} at {tick}"
            );
            check_ring(&pixels, both, tick);
            if !both {
                let wrench = parts[0];
                assert_eq!(*center.get_or_insert(wrench.position), wrench.position);
                assert!(
                    wrench
                        .frame
                        .rgba()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[3] > 0 && p[1] >= 240 && p[2] >= 240)
                );
            }
        }
    }

    fn check_ring(pixels: &[u8], expected: bool, tick: usize) {
        // At native 2x zoom even the darkest phase must retain the red ring.
        let red = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|c| c[0] >= 130 && c[1] < 25 && c[2] < 16)
            .count();
        assert_eq!(red >= 500, expected, "frame {tick} has {red} ring pixels");
    }
}
