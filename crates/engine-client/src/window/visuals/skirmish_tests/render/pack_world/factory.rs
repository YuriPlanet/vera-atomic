// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! From a yard order to a second factory on the same footprint.
//! This probe consumes normal player orders and the player's actual render packets.
use super::*;
use crate::visuals::AnimationTrigger;
use engine_render_proto::Entity;
use engine_sim::OperationId;
use std::sync::Arc;

fn request(w: &World, caster: EntityId, ability: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: w.host.symbols().ability(ability).unwrap(),
    }
}

fn observe(w: &mut World, commands: &[Command]) {
    w.host.step(commands).unwrap();
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let lost = w
        .visuals
        .update_with_terrain(
            &w.frame,
            &w.frame.transient_fx.cues,
            &[],
            Some(&w.index),
            Some(&w.host),
        )
        .unwrap();
    assert_eq!(lost, 0, "frame {}", w.frame.frame);
}

fn checkpoint(w: &mut World, name: &str) {
    let pixels = w.render_scene();
    capture::png(
        "factory-cycle",
        name,
        w.camera.size.map(|n| n as u32),
        &pixels,
    );
}

// Skip only quiet queue time. Actual starts, handoffs and removals are observed.
fn wait_before(w: &mut World, due: u64) {
    assert!((w.host.sim().frame()..=w.host.sim().frame() + 2500).contains(&due));
    while w.host.sim().frame() + 2 < due {
        w.host.step(&[]).unwrap();
    }
}

fn blueprint(w: &mut World, yard: EntityId, name: &str) -> EntityId {
    let command = request(w, yard, &format!("{name}_Build"));
    observe(w, &[command]);
    let queue = w.host.sim().production_queue(yard);
    assert_eq!(queue.len(), 1, "{name} could not start");
    wait_before(w, queue[0].due_frame.unwrap());
    for _ in 0..15 {
        observe(w, &[]);
        if let Some(plan) = collect(&w.host, PLAYER, name)
            .into_iter()
            .find(|&id| w.host.sim().is_blueprint_pending(id) == Some(true))
        {
            assert!(
                !w.visuals
                    .sprites
                    .instances
                    .iter()
                    .any(|s| s.entity == Handle(plan.to_wire()) && s.primary)
            );
            return plan;
        }
    }
    panic!("missing {name} blueprint");
}

fn place(w: &mut World, plan: EntityId, preferred: CellCoord, radius: i32) -> CellCoord {
    let assign = request(w, plan, "Ability_PlaceBuilding");
    observe(w, &[assign]);
    let cast = w.host.sim().cast_sessions(plan)[0].id;
    let target = (-radius..=radius)
        .flat_map(|x| (-radius..=radius).map(move |y| cell(preferred.x + x, preferred.y + y)))
        .filter(|&c| {
            w.host
                .sim()
                .preview_blueprint_at(PLAYER, plan, c)
                .is_ok_and(|p| p.valid)
        })
        .min_by_key(|c| (c.x - preferred.x).abs() + (c.y - preferred.y).abs())
        .expect("valid build site");
    observe(
        w,
        &[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: plan.into(),
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Cell(target),
        }],
    );
    assert!(w.frame.transient_fx.cues.iter().any(|cue| {
        matches!(cue.kind, CueKind::BlueprintPlaced { factory:Some(yard),entity,.. }
            if yard==w.yard && entity==Handle(plan.to_wire()))
    }));
    assert_eq!(w.host.sim().is_blueprint_pending(plan), Some(false));
    target
}

fn construction(w: &mut World, factory: EntityId, yard: EntityId, retired: Option<Handle>) {
    let e = actor(w, factory);
    let crane = actor(w, yard);
    assert!(layer(w, crane, "Layer_CraneWorking", 0).is_some());
    let build = w
        .visuals
        .config()
        .unwrap()
        .layers(e.template_id)
        .iter()
        .find(|l| l.name == "Layer_BuildUp")
        .unwrap()
        .visual
        .idle;
    assert_eq!((build.frames, build.ticks_per_frame), (25, 2));
    for age in 0..build.duration() {
        assert!(
            layer(w, e, "Layer_BuildUp", age).is_some_and(|s| s.primary),
            "construction age {age}"
        );
        if let Some(old) = retired {
            assert!(
                !w.visuals.sprites.instances.iter().any(|s| s.entity == old),
                "overlapping reverse strip"
            );
        }
        if age == build.duration() / 2 {
            checkpoint(
                w,
                if retired.is_some() {
                    "reoccupied"
                } else {
                    "building"
                },
            );
        }
        observe(w, &[]);
    }
    assert!(layer(w, e, "Layer_BuildUp", build.duration() - 1).is_none());
    assert!(
        w.visuals
            .sprites
            .instances
            .iter()
            .any(|s| s.entity == e.handle && s.primary)
    );
}

fn deliver(w: &mut World, factory: EntityId, product: &str, damaged: bool) -> EntityId {
    let command = request(w, factory, &format!("{product}_Train"));
    observe(w, &[command]);
    let order = w.host.sim().production_queue(factory)[0];
    let initial = order.due_frame.unwrap();
    if !damaged {
        let manager = w.host.rules().abilities[order.ability.0 as usize]
            .queue_manager
            .unwrap();
        let hold = |held| Command::SetOperationHold {
            house: PLAYER,
            operation: OperationId::HouseProduction {
                manager,
                order: order.id,
            },
            held,
        };
        observe(w, &[hold(true)]);
        for _ in 0..6 {
            assert!(!w.host.sim().production_active(factory));
            assert!(w.host.sim().releasing_product(factory).is_none());
            observe(w, &[]);
        }
        observe(w, &[hold(false)]);
        assert!(w.host.sim().production_active(factory));
    }
    let due = w.host.sim().production_queue(factory)[0].due_frame.unwrap();
    assert_eq!(due > initial, !damaged);
    wait_before(w, due);
    let owner = Handle(factory.to_wire());
    let template = w.host.symbols().template(product).unwrap().0;
    let mut born = None;
    let air = matches!(product, "SHAD" | "ZEP" | "HIND" | "SCHP");
    let (name, other) = if air {
        ("Layer_Roof", "Layer_Exit")
    } else if damaged {
        ("Layer_ExitDamaged", "Layer_Exit")
    } else {
        ("Layer_Exit", "Layer_ExitDamaged")
    };
    assert!(!w.vxl_fxaa);
    let mut opened_once = false;
    let mut released = false;
    while w.host.sim().frame() < due + 200 {
        observe(w, &[]);
        let e = actor(w, factory);
        let now = w.frame.frame;
        let opened = w.host.sim().releasing_product(factory).is_some();
        opened_once |= opened;
        if now <= due + 2 {
            assert_eq!(opened, now == due + 2);
        }
        assert_eq!(
            layer(w, e, name, 0).is_some_and(|s| s.primary),
            opened,
            "{name} tick {now}, due {due}"
        );
        assert_eq!(
            layer(
                w,
                e,
                if air {
                    "Layer_UnderRoof"
                } else {
                    "Layer_UnderDoor"
                },
                u64::from(damaged)
            )
            .is_some(),
            opened,
            "floor at {now}"
        );
        assert!(layer(w, e, other, 0).is_none());
        for cue in &w.frame.transient_fx.cues {
            if let CueKind::UnitProduced {
                factory: source,
                template: actual,
                entity,
                ..
            } = cue.kind
                && source == owner
            {
                assert_eq!(actual, template);
                assert_eq!(now, due + 1);
                assert!(born.replace(entity).is_none());
            }
        }
        let dt = now.saturating_sub(due);
        if let Some(handle) = born {
            let id = EntityId::from_wire(handle.0).unwrap();
            let linked = w.host.sim().exit_tethered(id);
            let unit = actor(w, id);
            assert_eq!(unit.identity.controlled_by(PLAYER.0), !linked);
            let sprite = w
                .visuals
                .sprites
                .instances
                .iter()
                .find(|i| i.entity == handle && i.primary);
            assert_eq!(sprite.is_none(), dt == 1, "{product} frame {dt}");
            if let Some(sprite) = sprite {
                if linked {
                    assert_eq!(
                        sprite.band,
                        crate::sprite::DisplayBand::Ground,
                        "{product} must stay in the producer's depth band until handoff"
                    );
                }
                let screen =
                    crate::project(sprite.position[0], sprite.position[1], sprite.position[2]);
                assert_eq!(crate::project_entity(&unit), screen, "{product} frame {dt}");
            }
            if !linked && !released {
                println!("{product} released at F+{dt}");
                checkpoint(w, &format!("{product}-release"));
                released = true;
            }
        }
        if matches!(
            dt,
            1 | 2 | 42 | 50 | 60 | 70 | 80 | 95 | 105 | 115 | 130 | 145
        ) && now >= due
        {
            checkpoint(w, &format!("{product}-{dt:03}"));
        }
        if opened_once && !opened {
            assert!(released);
            checkpoint(w, &format!("{product}-closed"));
            break;
        }
    }
    assert!(opened_once && released && w.host.sim().releasing_product(factory).is_none());
    let id = one(&w.host, PLAYER, product);
    assert_eq!(born, Some(Handle(id.to_wire())));
    id
}

fn fire(w: &mut World, tank: EntityId, target: EntityId, lethal: bool) {
    let aim = Command::ForceAttack {
        house: PLAYER,
        entities: vec![tank],
        target: AbilityTarget::Entity(target),
    };
    let mut shot = false;
    for tick in 0..2000 {
        observe(
            w,
            if tick == 0 {
                std::slice::from_ref(&aim)
            } else {
                &[]
            },
        );
        shot |= w.frame.transient_fx.cues.iter().any(
            |c| matches!(c.kind,CueKind::WeaponFired{source,..} if source==Handle(tank.to_wire())),
        );
        let Some((hp, max)) = w.host.sim().health(target) else {
            assert!(lethal && shot);
            return;
        };
        if !lethal && hp * 2 <= max {
            assert!(shot);
            observe(
                w,
                &[Command::Stop {
                    house: PLAYER,
                    entities: vec![tank],
                }],
            );
            let e = actor(w, target);
            assert!(layer(w, e, "Layer_DamagedBody", 0).is_some_and(|s| s.primary));
            checkpoint(w, "damaged");
            return;
        }
    }
    panic!("the produced Rhino never reached its damage target");
}

fn repair(w: &mut World, id: EntityId) {
    let start = request(w, id, "Structure_Repair");
    observe(w, &[start]);
    let e = actor(w, id);
    let icon = |w: &mut World| {
        (0..7).any(|stage| {
            layer(w, e, "Layer_RepairIcon", stage).is_some_and(|s| !s.pickable && s.frame.unlit)
        })
    };
    assert!(icon(w));
    let (hp, max) = w.host.sim().health(id).unwrap();
    assert!(hp * 2 <= max);
    let mut recovered = false;
    // With 1,000 HP and eight points per pulse, even a near-total loss has a bounded wait.
    for _ in 0..=125 {
        let (now, _) = w.host.sim().health(id).unwrap();
        if !recovered && now * 2 > max {
            assert!(layer(w, e, "Layer_DamagedBody", 0).is_none());
            recovered = true;
        }
        if now == max {
            assert!(recovered);
            assert!(!icon(w));
            checkpoint(w, "repaired");
            return;
        }
        for _ in 1..14 {
            w.host.step(&[]).unwrap();
        }
        observe(w, &[]);
    }
    panic!("repair did not finish");
}

fn death_clip(w: &mut World, e: Entity) {
    let events=w.frame.transient_fx.cues.iter().filter(|cue|{
        matches!(cue.kind, CueKind::EntityDestroyed { entity, warhead:Some(_), .. } if entity==e.handle)
    }).count();
    assert_eq!(events, 1);
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let animations = &cfg.animations;
    let bindings = &animations.by_key[&(AnimationTrigger::EntityDestroyed, e.template_id)];
    let [id] = bindings.as_slice() else {
        panic!("expected a single footprint binding")
    };
    let b = &animations.bindings[*id];
    assert_eq!((b.footprint.len(), b.delay), (15, 2));
    let starts = b
        .clips
        .iter()
        .map(|&i| assets.resolve_animation(cfg, i, 0).unwrap().frame)
        .collect::<Vec<_>>();
    let tail = b
        .clips
        .iter()
        .map(|&i| animations.clips[i].duration())
        .max()
        .unwrap();
    let delay = u64::from(b.delay);
    let total = (b.footprint.len() - 1) as u64 * delay + tail;
    let anchors = b
        .footprint
        .iter()
        .map(|&(x, y)| ((e.x >> 32) as i32 + x, (e.y >> 32) as i32 + y))
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for age in 0..=total {
        for item in &w.visuals.sprites.instances {
            assert_ne!(item.entity, e.handle, "stale factory at death age {age}");
            if starts.iter().any(|f| Arc::ptr_eq(f, &item.frame)) && !item.pickable {
                let p = (
                    item.position[0].floor() as i32,
                    item.position[1].floor() as i32,
                );
                if anchors.contains(&p) && seen.insert(p) {
                    assert_eq!(age, (seen.len() - 1) as u64 * delay, "staggered footprint");
                }
            }
        }
        if age == 10 {
            checkpoint(w, "destroyed");
        }
        if age < total {
            observe(w, &[]);
        }
    }
    assert_eq!(seen, anchors);
}

// Standard ART YACNST_B / YACNST_C. Finishing a product leaves the
// crane parked at the end of the strip even though its draw depth changes.
#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_yuri_crane_hands_off_to_its_actual_last_frame() {
    let mut w = World::match_view(
        "[Settings]\nSide=9\nColor=6\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "PCV",
        "PCV_Deploy",
        "YACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    let [r, g, b] = w
        .visuals
        .config()
        .unwrap()
        .representative_color(PLAYER.0)
        .unwrap();
    assert!(b > r && r > g, "expected the selected purple remap");
    let yard = one(&w.host, PLAYER, "YACNST");
    let plan = blueprint(&mut w, yard, "YAPOWR");
    let rest = "Layer_Idleanim";
    let work = "Layer_Productionanim";
    let before = actor(&w, yard);
    assert!(layer(&mut w, before, rest, 0).is_some());
    assert!(layer(&mut w, before, work, 0).is_none());
    let preferred = cell(w.anchor.x - 3, w.anchor.y);
    place(&mut w, plan, preferred, 8);
    let mut parked = None;
    for age in 0..=72 {
        let crane = actor(&w, yard);
        let moving = age < 72;
        let frame = layer(&mut w, crane, work, age.min(71)).map(|s| Arc::clone(&s.frame));
        let idle = layer(&mut w, crane, rest, 0).map(|s| Arc::clone(&s.frame));
        assert_eq!(frame.is_some(), moving, "production at {age}");
        assert_eq!(idle.is_some(), !moving, "rest at {age}");
        match age {
            36 => checkpoint(&mut w, "yuri-moving"),
            71 => {
                parked = frame;
                checkpoint(&mut w, "yuri-last");
            }
            72 => {
                let last = parked.take().unwrap();
                let idle = idle.unwrap();
                assert_eq!(
                    (last.offset_x, last.offset_y),
                    (idle.offset_x, idle.offset_y)
                );
                assert!(last.rgba() == idle.rgba());
                checkpoint(&mut w, "yuri-parked");
                break;
            }
            _ => {}
        }
        observe(&mut w, &[]);
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_factory_orders_repair_sell_reoccupy_then_destroy() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    let yard = one(&w.host, PLAYER, "NACNST");
    let origin = w.anchor;
    let at = |x, y| cell(origin.x + x, origin.y + y);
    for (name, x, y) in [("NAPOWR", -3, 0), ("NAHAND", 0, -2), ("NAREFN", -4, 4)] {
        let plan = blueprint(&mut w, yard, name);
        let preferred = at(x, y);
        place(&mut w, plan, preferred, 8);
    }
    let factory = blueprint(&mut w, yard, "NAWEAP");
    let preferred = at(4, 2);
    let site = place(&mut w, factory, preferred, 8);
    w.camera.center = project_cell(site.x + 2, site.y + 1, w.index.height(site.x, site.y));
    w.camera.center[1] -= 32.;
    construction(&mut w, factory, yard, None);
    let tank = deliver(&mut w, factory, "HTNK", false);
    fire(&mut w, tank, factory, false);
    deliver(&mut w, factory, "HTK", true);
    repair(&mut w, factory);

    // Have a real pending product ready before selling to overlap the reverse strip.
    let replacement = blueprint(&mut w, yard, "NAWEAP");
    assert_ne!(replacement, factory);
    let previous = actor(&w, factory);
    let sell = request(&w, factory, "Structure_Sell");
    let sale = w.host.symbols().ability("Structure_Sell").unwrap().0;
    observe(&mut w, &[sell]);
    assert!(w.frame.transient_fx.cues.iter().any(|cue| {
        matches!(cue.kind, CueKind::EntityDestroyed { entity, ability:Some(a), .. }
             if entity==previous.handle && a==sale)
    }));
    assert!(!w.host.sim().is_alive(factory));
    for age in 0..8 {
        let exit = layer(&mut w, previous, "Layer_BuildUp", 49 - age).unwrap();
        assert!(!exit.pickable && !exit.primary && exit.pick_through);
        if age == 5 {
            checkpoint(&mut w, "sold");
        }
        observe(&mut w, &[]);
    }
    assert_eq!(place(&mut w, replacement, site, 0), site);
    construction(&mut w, replacement, yard, Some(previous.handle));
    let subject = actor(&w, replacement);
    fire(&mut w, tank, replacement, true);
    death_clip(&mut w, subject);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_factory_ground_and_vertical_departure() {
    let mut w = World::match_view(
        "[Settings]\nSide=0\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    let yard = one(&w.host, PLAYER, "GACNST");
    let origin = w.anchor;
    let at = |x, y| cell(origin.x + x, origin.y + y);
    for (name, x, y) in [("GAPOWR", -3, 0), ("GAPILE", 0, -2), ("GAREFN", -4, 4)] {
        let plan = blueprint(&mut w, yard, name);
        place(&mut w, plan, at(x, y), 8);
    }
    let factory = blueprint(&mut w, yard, "GAWEAP");
    let site = place(&mut w, factory, at(4, 2), 8);
    w.camera.center = project_cell(site.x + 2, site.y + 1, w.index.height(site.x, site.y));
    w.camera.center[1] -= 32.;
    for _ in 0..60 {
        observe(&mut w, &[]);
    }
    deliver(&mut w, factory, "MTNK", false);
    deliver(&mut w, factory, "SHAD", false);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_factory_airship_and_helicopters() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nCredits=25000\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    let yard = one(&w.host, PLAYER, "NACNST");
    let origin = w.anchor;
    let at = |x, y| cell(origin.x + x, origin.y + y);
    for (name, x, y) in [
        ("NAPOWR", -3, 0),
        ("NAHAND", 0, -2),
        ("NAREFN", -4, 4),
        ("NAWEAP", 4, 2),
        ("NAPOWR", -5, 0),
        ("NARADR", 2, -3),
        ("NAPOWR", -6, -1),
        ("NATECH", 0, 5),
    ] {
        let plan = blueprint(&mut w, yard, name);
        place(&mut w, plan, at(x, y), 12);
    }
    let factory = one(&w.host, PLAYER, "NAWEAP");
    let site = w.host.sim().position(factory).unwrap().cell_floor();
    w.camera.center = project_cell(site.x + 2, site.y + 1, w.index.height(site.x, site.y));
    w.camera.center[1] -= 48.;
    for product in ["ZEP", "SCHP", "HIND"] {
        deliver(&mut w, factory, product, false);
    }
}
