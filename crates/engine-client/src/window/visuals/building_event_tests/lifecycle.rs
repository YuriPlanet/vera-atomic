// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[test]
fn removal_by_bound_ability_plays_one_non_pickable_reverse_strip() {
    use super::super::{animation::Animation, runtime_tests::Practice};
    use crate::{sprite::SpriteScene, visuals::VisualAssets};
    let c = compile_ini("r", "[Entity:B]\nAbilities=Undo\n[Ability:Undo]\n").unwrap();
    let visual = VISUAL.replace("Kind=SHP", "Kind=SHP\nRemap=House");
    let text = format!(
        "{visual}ReverseOnAbility=Undo\n[House:0]\nColors={}\n[House:1]\nColors={}\n",
        ["ff0000"; 16].join(","),
        ["00ff00"; 16].join(",")
    );
    let cfg = VisualConfig::compile("v", &text, &c.rules, &c.symbols).unwrap();
    let mut assets = VisualAssets::load(&cfg, &Practice, Default::default()).unwrap();
    let mut e = entity(1, 0, 0, 0);
    e.identity = engine_render_proto::Identity::trusted(1);
    let mut anim = Animation::default();
    anim.sample(&cfg, e, 1, None);
    let mut cue = placement(2, 1, 0);
    cue.kind = CueKind::EntityDestroyed {
        contact_source: None,
        entity: e.handle,
        template: 0,
        pose: Some(Pose {
            position: Point { x: 0, y: 0, z: 0 },
            surface_id: 0,
            layer: Layer::Ground,
        }),
        ability: Some(c.symbols.ability("Undo").unwrap().0),
        warhead: None,
    };
    let index = cfg.exit_layer(&cue.kind).unwrap();
    anim.capture(&cfg, &cue, 2, true, None, None);
    for now in 2..=5 {
        anim.begin(now, Some(&cfg));
        let mut scene = SpriteScene::default();
        anim.append_deaths(&cfg, &mut assets, &mut scene, now, None, None)
            .unwrap();
        assert_eq!(scene.instances.len(), usize::from(now < 5));
        if now < 5 {
            let inst = &scene.instances[0];
            assert!(!inst.pickable && inst.pick_through);
            let expected = assets
                .resolve_layer(
                    &cfg,
                    &e,
                    index,
                    VisualPose::Idle {
                        elapsed_frames: 4 - now,
                    },
                )
                .unwrap();
            assert!(std::sync::Arc::ptr_eq(&inst.frame, &expected.frame));
        }
    }
    anim.sample(&cfg, e, 6, None);
    cue.frame = 7;
    anim.capture(&cfg, &cue, 7, true, None, None);
    let mut new = entity(2, 0, 0, 0);
    for (tick, pending) in [(7, true), (8, false)] {
        new.blueprint_pending = pending;
        anim.begin(tick, Some(&cfg));
        anim.index_targets(&packet(tick, &[new]), None, None, &[]);
        let mut scene = SpriteScene::default();
        anim.append_deaths(&cfg, &mut assets, &mut scene, tick, None, None)
            .unwrap();
        assert_eq!(scene.instances.len(), usize::from(pending));
    }
    if let CueKind::EntityDestroyed {
        ref mut ability, ..
    } = cue.kind
    {
        *ability = None;
    }
    assert!(cfg.exit_layer(&cue.kind).is_none());
}

#[test]
fn product_placement_restarts_only_the_actual_producer_and_switches_damage_in_phase() {
    check_placement_clock("ProductPlaced", 5, 1);
}

#[test]
fn unit_delivery_uses_only_the_factory_clock() {
    check_placement_clock("UnitProduced", 5, 1);
}

#[test]
fn blueprint_placement_shares_the_same_variant_clock() {
    check_placement_clock("BlueprintPlaced", 1, 5);
}

fn check_placement_clock(event: &str, placed: u64, factory_id: u64) {
    use engine_render_proto::Gauge;
    let c = compile_ini("r", "[Entity:B]").unwrap();
    let base = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let work = |name: &str, health: &str| {
        format!(
            "[Layer:B:{name}]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=4\nWhen.Event={event}\nPlayback=OnceThenHide\nWhen.Health{health}=50\n"
        )
    };
    let cfg = VisualConfig::compile(
        "v",
        &format!("{base}{}{}", work("Well", "Above"), work("Hurt", "AtMost")),
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let layers = cfg.layers(0);
    let mut producer = entity(1, 0, 0, 0);
    let mut other = entity(2, 0, 2, 2);
    let mut slots = Slots::default();
    for now in 0..=8 {
        producer.health = Some(Gauge {
            current: if now < 2 { 60 } else { 40 },
            maximum: 100,
        });
        other.health = producer.health;
        let mut cue = placement(now, placed, 0);
        if let CueKind::BlueprintPlaced {
            ref mut factory, ..
        } = cue.kind
        {
            *factory = Some(Handle(factory_id));
        }
        if event == "UnitProduced"
            && let CueKind::BlueprintPlaced {
                entity,
                template,
                pose,
                ..
            } = cue.kind
        {
            cue.kind = CueKind::UnitProduced {
                entity,
                template,
                pose,
                factory: Handle(factory_id),
            };
        }
        let p = packet(now, &[producer, other]);
        slots.begin();
        slots.observe_cues(
            Some(&cfg),
            &p,
            if now == 1 || now == 4 {
                std::slice::from_ref(&cue)
            } else {
                &[]
            },
        );
        assert!(
            slots
                .select(layers, &other, None, now, None, None)
                .poses
                .iter()
                .all(Option::is_none)
        );
        let active = slots.select(layers, &producer, None, now, None, None);
        let played: Vec<_> = active
            .poses
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.as_ref().map(|v| (&layers[i].name, v)))
            .collect();
        if (1..8).contains(&now) {
            assert_eq!(played.len(), 1);
            assert_eq!(played[0].0, if now < 2 { "Well" } else { "Hurt" });
            assert!(
                matches!(played[0].1,VisualPose::Idle{elapsed_frames} if *elapsed_frames==now-if now>=4{4}else{1})
            );
        } else {
            assert!(played.is_empty());
        }
        slots.finish();
    }
}

#[test]
fn changing_rate_preserves_once_and_loop_layer_positions() {
    let c = compile_ini("r", "[Entity:B]").unwrap();
    let sheet = "Kind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let layer = format!("{sheet}Idle.Frames=4\nIdle.TicksByRate=1,1,1,1,1,2\n");
    let text = format!(
        "[Visual:B]\n{sheet}[Layer:B:A]\n{layer}Playback=Once\n[Layer:B:B]\n{layer}[Layer:B:Stagger]\n{layer}When.Variant=0,1,2\n"
    );
    let cfg = VisualConfig::compile("v", &text, &c.rules, &c.symbols).unwrap();
    let mut slots = Slots::default();
    let e = entity(1, 0, 0, 0);
    let mut stagger = None;
    for (now, rate, expected) in [(0, 2, 0), (2, 2, 2), (2, 5, 2), (3, 5, 2), (4, 5, 3)] {
        slots.retime(&cfg, now, Some(rate));
        slots.rate = Some(rate);
        slots.begin();
        let frame = slots.select(cfg.layers(0), &e, None, now, None, None);
        assert_eq!(frame.poses.len(), 3);
        if now == 2 {
            let Some(VisualPose::Idle { elapsed_frames }) = frame.poses[2] else {
                panic!("missing staggered loop")
            };
            assert_eq!(*stagger.get_or_insert(elapsed_frames), elapsed_frames);
        }
        for pose in &frame.poses[..2] {
            assert!(
                matches!(pose, Some(VisualPose::Idle{elapsed_frames}) if *elapsed_frames==expected),
                "{now} at {rate}"
            );
        }
        slots.finish();
    }
}
