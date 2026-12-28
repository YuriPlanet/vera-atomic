// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use crate::window::visuals::runtime_tests::{entity, packet};
use engine_math::SimFixed;
use engine_sim::{Command, HouseId, HouseSetup, Position};

fn host() -> SessionHost {
    host_with("")
}

fn host_with(extra: &str) -> SessionHost {
    let rules = compile_ini(
        "r",
        &format!(
            "[Tag:Earned]\n[Entity:Tank]\n{extra}\nAbilities=Earn\nStatuses=Marked\n\
         [Status:Marked]\nDuration=20\n[Entity:Shell]\n\
         [Ability:Earn]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Earned,true)\n"
        ),
    )
    .unwrap();
    let template = rules.symbols.template("Tank").unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        height: 0,
                        ramp: 0,
                        blocked: false,
                        edges: 15,
                        land_type: if x == 1 {
                            engine_schema::LandType::Water as u8
                        } else {
                            0
                        },
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let center = SimFixed::from_bits(1_i64 << 31);
    let mut host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            house: HouseId(0),
            template,
            position: Position {
                x: center,
                y: center,
            },
        }],
    )
    .unwrap();
    host.step(&[]).unwrap();
    host
}

#[test]
fn flash_only_tag_needs_no_dummy_clip_and_reuses_the_building_light() {
    let mut host = host_with("Footprint=Rect(1,1)");
    let text = "[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nDepthMode=Building\n\
        [AnimationBinding:Fuse]\nTrigger=TagEntered\nSubject=Earned\nFlashTicks=13\n";
    let compile = |v: &str| VisualConfig::compile("v", v, host.rules(), host.symbols());
    for invalid in [
        text.replace("FlashTicks=13", ""),
        text.replace("FlashTicks=13", "FlashTicks=0"),
        text.replace("FlashTicks=13", "FlashTicks=3601"),
        text.replace("TagEntered", "Notice"),
        format!("{text}Follow=yes\n"),
        format!("{text}AnimList=Missing\n"),
    ] {
        assert!(compile(&invalid).is_err(), "{invalid}");
    }
    let config = compile(text).unwrap();
    assert!(config.animations.clips.is_empty());
    let mut view = SceneVisuals::load(config.clone(), &Source, host.map().bounds()).unwrap();
    let mut new_view = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let before = host.snapshot();
    view.update_with_terrain(&before, &[], &[], None, Some(&host))
        .unwrap();
    let caster = host.sim().entities().next().unwrap().into();
    let ability = host.symbols().ability("Earn").unwrap();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability,
    }])
    .unwrap();
    let first = host.sim().frame();
    for age in 0..=17 {
        let frame = host.snapshot();
        assert_eq!(frame.frame, first + age);
        for (scene, continuous) in [(&mut view, true), (&mut new_view, false)] {
            for _ in 0..2 {
                assert_eq!(
                    scene
                        .update_with_terrain(&frame, &[], &[], None, Some(&host))
                        .unwrap(),
                    0
                );
                assert_eq!(scene.animation_pool.len(), 0);
                for base in [0.8, 1.5, 1.8] {
                    let mut sprites = scene.sprites.clone();
                    assert_eq!(sprites.instances.len(), 1);
                    sprites.instances[0].lighting[3] = base;
                    scene.apply_flashes(&frame, &Default::default(), false, &mut sprites);
                    let on = continuous && ((13_u64.saturating_sub(age) & 2) != 0);
                    let expected = if on {
                        if base > 1.5 { base - 0.5 } else { base + 0.5 }
                    } else {
                        base
                    };
                    assert_eq!(
                        sprites.instances[0].lighting[3], expected,
                        "age={age} seen={continuous}"
                    );
                }
            }
        }
        host.step(&[]).unwrap();
    }
}

fn fill(pool: &mut Pool, now: u64, expiring: usize) {
    for i in 0..MAX_ANIMATIONS {
        assert_eq!(
            pool.emit(0, now - u64::from(i < expiring), [0.; 3], i as u32),
            0
        );
    }
}

#[test]
fn wake_and_tag_take_only_slots_retired_before_this_observation() {
    for open in 0..=2 {
        let mut host = host();
        let text = format!(
            "{CONFIG}[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nWake=Hit\nWake.Entry=Hit\n[AnimationBinding:Award]\nTrigger=TagEntered\nSubject=Earned\nAnimList=Hit\nFollow=yes\n"
        );
        let config = VisualConfig::compile("v", &text, host.rules(), host.symbols()).unwrap();
        let mut view = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
        let dry = host.snapshot();
        fill(&mut view.animation_pool, dry.frame, open);
        assert_eq!(
            view.update_with_terrain(&dry, &[], &[], None, Some(&host))
                .unwrap(),
            0
        );
        assert_eq!(view.animation_pool.take_sounds().len(), MAX_ANIMATIONS);
        let caster = host.sim().entities().next().unwrap().into();
        let ability = host.symbols().ability("Earn").unwrap();
        host.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster,
            ability,
        }])
        .unwrap();
        // Move only the observed pose over water. The tag is a real committed ability.
        let mut wet = host.snapshot();
        wet.entities[0].x += 1 << 32;
        let lost = view
            .update_with_terrain(&wet, &[], &[], None, Some(&host))
            .unwrap();
        assert_eq!(lost, 2 - open, "retiring {open}");
        let pool = &mut view.animation_pool;
        assert_eq!(pool.len(), MAX_ANIMATIONS);
        let mut started = pool.instances.iter().filter(|i| i.start == wet.frame);
        if open > 0 {
            assert_eq!(started.next().unwrap().owner, None);
        }
        if open > 1 {
            assert_eq!(
                started.next().unwrap().owner,
                Some(wet.entities[0].observed_key())
            );
        }
        assert!(started.next().is_none());
        let sounds = pool.take_sounds();
        assert_eq!(sounds.iter().filter(|s| s.start).count(), open);
        assert_eq!(sounds.iter().filter(|s| !s.start).count(), open);
        assert_eq!(
            view.update_with_terrain(&wet, &[], &[], None, Some(&host))
                .unwrap(),
            0
        );
        assert!(view.animation_pool.take_sounds().is_empty());
        host.step(&[]).unwrap();
        let mut next = host.snapshot();
        next.entities[0].x = wet.entities[0].x;
        assert_eq!(
            view.update_with_terrain(&next, &[], &[], None, Some(&host))
                .unwrap(),
            0
        );
        assert_eq!(
            view.animation_pool.len(),
            open,
            "one-shot requests cannot replay"
        );
    }
}

#[test]
fn spent_footprint_cells_never_count_as_pool_refusals() {
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=EntityDestroyed\nSubject=Tank\nFootprint=yes\nDelayStep=1",
    );
    let (config, mut assets, bounds, _, tank) = fixture(&text);
    let cue = destroyed(4, tank, 2, None);
    for (now, expected) in [(2, 2), (4, 1), (5, 0)] {
        let mut pool = Pool::default();
        fill(&mut pool, now, 0);
        let mut scene = SpriteScene::default();
        let frame = packet(now, &[]);
        let observation = pool.begin(&config, &frame, None);
        let refused = pool
            .update(
                &config,
                &mut assets,
                &mut scene,
                Input {
                    observation,
                    cues: &[cue],
                    muzzles: &BTreeMap::new(),
                    bounds: Some(bounds),
                },
            )
            .unwrap();
        assert_eq!(refused, expected, "now={now}");
        assert_eq!(scene.instances.len(), MAX_ANIMATIONS);
        assert!(!pool.replaces(&cue));
    }
}

#[test]
fn status_gate_requires_the_rendered_tick_before_charging_capacity() {
    let host = host();
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=Attached\nSubject=Tank\nWhen.Status=Marked",
    );
    let cfg = VisualConfig::compile("v", &text, host.rules(), host.symbols()).unwrap();
    let mut assets = VisualAssets::load(&cfg, &Source, AssetLimits::default()).unwrap();
    let now = host.sim().frame();
    let original = host.snapshot();
    let mut pending = original.clone();
    pending.entities[0].blueprint_pending = true;
    let mut appearance = original.clone();
    appearance.entities[0].identity = engine_render_proto::Identity::Appearance {
        house: None,
        manual_attack: false,
    };
    let mut stale = original.clone();
    stale.frame += 1;
    let mut update = |pool: &mut Pool, frame: &RenderFramePacket| {
        let observation = pool.begin(&cfg, frame, Some(host.sim()));
        pool.update(
            &cfg,
            &mut assets,
            &mut SpriteScene::default(),
            Input {
                observation,
                cues: &[],
                muzzles: &BTreeMap::new(),
                bounds: host.map().bounds(),
            },
        )
        .unwrap()
    };
    for (frame, expected) in [(&original, 1), (&pending, 0), (&appearance, 0), (&stale, 0)] {
        let mut pool = Pool::default();
        fill(&mut pool, now, 0);
        assert_eq!(update(&mut pool, frame), expected);
    }
    let mut pool = Pool::default();
    assert_eq!(update(&mut pool, &original), 0);
    assert_eq!(pool.len(), 1);
    assert_eq!(update(&mut pool, &stale), 0);
    assert_eq!(pool.len(), 0);
}

fn destroyed(id: u64, template: u32, frame: u64, ability: Option<u32>) -> Cue {
    Cue {
        frame,
        sequence: id as u32,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability,
            entity: Handle(id),
            template,
            pose: Some(pose(0, 0)),
            warhead: None,
        },
    }
}

// Independent death and reverse-removal strips have their own 512-clip budget.
const DEATH_LIMIT: u64 = 512;

fn strips() -> (VisualConfig, VisualAssets, CellBounds, u32, u32) {
    fixture(&format!(
        "[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nSequence=Death\nRemap=House\n\
    [Sequence:Death]\nInfDeath.Start=0\nInfDeath.Frames=2\nInfDeath.Ticks=1\n\
    [Visual:Shell]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\n\
    [Layer:Tank:Build]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nIdle.Frames=2\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Event=BlueprintPlaced\nReverseOnAbility=Gun\n\
    [House:0]\nColors={}\n",
        ["ff0000"; 16].join(",")
    ))
}

#[test]
fn independent_deaths_charge_only_drawable_requests_and_expire_at_the_limit() {
    use crate::window::visuals::animation::Animation;
    let (cfg, mut assets, _, shell, tank) = strips();
    let mut clips = Animation::default();
    clips.begin(3, Some(&cfg));
    for id in 1..=DEATH_LIMIT + 1 {
        clips.sample(&cfg, entity(id, tank, 0, 0), 2, None);
        assert_eq!(
            clips.capture(&cfg, &destroyed(id, tank, 3, None), 3, true, None, None),
            usize::from(id > DEATH_LIMIT)
        );
    }
    let mut scene = SpriteScene::default();
    clips
        .append_deaths(&cfg, &mut assets, &mut scene, 3, None, None)
        .unwrap();
    assert_eq!(scene.instances.len(), DEATH_LIMIT as usize);
    assert!(
        scene
            .instances
            .iter()
            .all(|item| !item.pickable && !item.pick_through)
    );
    // An absent remap owner and an absent action are both ineligible.
    for template in [tank, shell] {
        assert_eq!(
            clips.capture(
                &cfg,
                &destroyed(700, template, 3, None),
                3,
                true,
                None,
                None
            ),
            0
        );
    }
    for (frame, on_map) in [(1, true), (3, false), (4, true)] {
        clips.sample(&cfg, entity(701, tank, 0, 0), 2, None);
        assert_eq!(
            clips.capture(
                &cfg,
                &destroyed(701, tank, frame, None),
                3,
                on_map,
                None,
                None
            ),
            0
        );
    }
    for (now, expected) in [(4, 1), (5, 0)] {
        clips.begin(now, Some(&cfg));
        clips.sample(&cfg, entity(702, tank, 0, 0), now - 1, None);
        assert_eq!(
            clips.capture(
                &cfg,
                &destroyed(702, tank, now, None),
                now,
                true,
                None,
                None
            ),
            expected
        );
    }
    scene.instances.clear();
    clips
        .append_deaths(&cfg, &mut assets, &mut scene, 5, None, None)
        .unwrap();
    assert_eq!(scene.instances.len(), 1);
    assert_eq!(scene.instances[0].entity, Handle(702));
}

#[test]
fn occupied_exit_strip_frees_capacity_only_for_an_observed_body_on_the_same_surface() {
    let reverse = compile_ini("r", RULES)
        .unwrap()
        .symbols
        .ability("Gun")
        .unwrap()
        .0;
    for incoming in [false, true] {
        for (show, pending, surface, retire) in [
            (false, false, 0, false),
            (true, true, 0, false),
            (true, false, 1, false),
            (true, false, 0, true),
        ] {
            let (cfg, _, bounds, shell, tank) = strips();
            let mut view = SceneVisuals::load(cfg, &Source, Some(bounds)).unwrap();
            let (cfg, _) = view.assets.as_ref().unwrap();
            for id in 1..=DEATH_LIMIT - u64::from(incoming) {
                view.animation.sample(cfg, entity(id, tank, 0, 0), 1, None);
                let ability = (id == DEATH_LIMIT).then_some(reverse);
                assert_eq!(
                    view.animation.capture(
                        cfg,
                        &destroyed(id, tank, 2, ability),
                        2,
                        true,
                        None,
                        None
                    ),
                    0
                );
            }
            view.animation.sample(cfg, entity(600, tank, 0, 0), 2, None);
            let mut replacement = entity(601, shell, 0, 0);
            replacement.blueprint_pending = pending;
            replacement.surface_id = surface;
            let occupants = if show { vec![replacement] } else { Vec::new() };
            let current = packet(3, &occupants);
            let mut cues = Vec::new();
            if incoming {
                // The exit itself may also arrive just as an observed body occupies it.
                view.animation
                    .sample(cfg, entity(DEATH_LIMIT, tank, 0, 0), 2, None);
                cues.push(destroyed(DEATH_LIMIT, tank, 3, Some(reverse)));
            }
            cues.push(destroyed(600, tank, 3, None));
            assert_eq!(
                view.update(&current, &cues, &[]).unwrap(),
                usize::from(!retire)
            );
            let drawn = |id| {
                view.sprites
                    .instances
                    .iter()
                    .any(|i| i.entity == Handle(id) && !i.pickable)
            };
            assert_eq!(drawn(DEATH_LIMIT), !retire);
            assert_eq!(drawn(600), retire);
        }
    }
}
