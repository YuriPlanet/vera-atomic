// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Two real visits to the same Soviet repair bay, including an allied customer.
//! Check the sprites submitted from the facility owner's observed frame.
use super::*;
use crate::visuals::VisualPose;
use engine_sim::ScopeTarget;
use std::sync::Arc;

const UNINVOLVED: HouseId = HouseId(2);

// Non-normalized source rates are expressed in frames per minute.
fn light_ticks(damaged: bool) -> u32 {
    900 / if damaged { 350 } else { 220 }
}

fn step(w: &mut World, commands: &[Command]) {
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

fn damage(w: &mut World, gunner: EntityId, target: EntityId, limit: i64) {
    let order = Command::ForceAttack {
        house: PLAYER,
        entities: vec![gunner],
        target: AbilityTarget::Entity(target),
    };
    let mut fired = false;
    for tick in 0..1600 {
        let commands = if tick == 0 {
            std::slice::from_ref(&order)
        } else {
            &[]
        };
        step(w, commands);
        fired |= w.frame.transient_fx.cues.iter().any(|cue|
            matches!(cue.kind, CueKind::WeaponFired { source, .. } if source == Handle(gunner.to_wire())));
        if w.host.sim().health(target).unwrap().0 <= limit {
            assert!(fired);
            step(
                w,
                &[Command::Stop {
                    house: PLAYER,
                    entities: vec![gunner],
                }],
            );
            return;
        }
    }
    panic!("no damage to {target:?} from {gunner:?}");
}

// artmd.ini NADEPT_B/BD and NADEPT_C1..6. Resolve reference frames only.
// They are never submitted to the scene or to its audit recorder.
struct Part {
    damage: bool,
    stage: &'static str,
    index: u32,
    image: Arc<sprite::SpriteFrame>,
}

fn references(w: &mut World, bay: EntityId) -> Vec<Part> {
    let e = w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == Handle(bay.to_wire()))
        .unwrap();
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let layers = cfg.layers(e.template_id);
    let mut frames = Vec::new();
    for damage in [false, true] {
        for (stage, start, count, ticks) in [
            (
                "Activity",
                if damage { 10 } else { 0 },
                10,
                light_ticks(damage),
            ),
            ("ServiceExtend", if damage { 50 } else { 0 }, 22, 2),
            ("ServiceWork", if damage { 72 } else { 22 }, 6, 2),
            ("ServiceRetract", if damage { 78 } else { 28 }, 22, 2),
        ] {
            let name = format!("Layer_{stage}{}", if damage { "Damaged" } else { "" });
            let i = layers.iter().position(|l| l.name == name).unwrap();
            let layer = &layers[i];
            assert_eq!(layer.state.slot.as_deref(), Some("LayerSlot_ServiceArm"));
            let strip = layer.visual.idle;
            assert_eq!(
                (strip.start, strip.frames, strip.ticks_per_frame),
                (start, count, ticks)
            );
            for index in 0..count {
                let pose = VisualPose::Idle {
                    elapsed_frames: u64::from(index * ticks),
                };
                let image = assets.resolve_layer(cfg, e, i, pose).unwrap();
                assert_eq!(image.frame_index, start + index);
                frames.push(Part {
                    damage,
                    stage,
                    index,
                    image: image.frame,
                });
            }
        }
    }
    frames
}

fn visible<'a>(w: &World, bay: EntityId, parts: &'a [Part]) -> (usize, &'a Part) {
    let mut shown = w
        .visuals
        .sprites
        .instances
        .iter()
        .enumerate()
        .filter(|(_, sprite)| sprite.entity == Handle(bay.to_wire()))
        .filter_map(|(i, sprite)| {
            parts
                .iter()
                .find(|p| Arc::ptr_eq(&sprite.frame, &p.image))
                .map(|p| (i, p))
        });
    let current = shown
        .next()
        .unwrap_or_else(|| panic!("missing service slot at {}", w.frame.frame));
    assert!(
        shown.next().is_none(),
        "overlapping arms or lights at {}",
        w.frame.frame
    );
    current
}

fn checkpoint(w: &mut World, index: usize, name: &str) {
    let pixels = w.render_scene();
    capture::png(
        "depot-cycle",
        name,
        w.camera.size.map(|x| x as u32),
        &pixels,
    );
    // Isolate the part's own contribution on this frozen tick. The negative
    // control is neither captured nor counted as an observed game frame.
    let recorder = w.visuals.audit.take();
    let part = w.visuals.sprites.instances.remove(index);
    let without = w.render_scene();
    w.visuals.sprites.instances.insert(index, part);
    let restored = w.render_scene();
    w.visuals.audit = recorder;
    assert!(pixels == restored, "unstable control at {name}");
    assert!(pixels != without, "{name} hidden at {}", w.frame.frame);
}

struct Visit {
    owner: HouseId,
    damaged: bool,
    guest: EntityId,
    bay: EntityId,
    pad: CellCoord,
}

impl Visit {
    fn receipts(&self, w: &World, first: bool, last: bool) {
        for (name, due) in [
            ("Structure_ServiceStarted", first),
            ("Structure_ServicePaidInFull", last),
        ] {
            let tag = w.host.symbols().tag(name).unwrap();
            for viewer in [PLAYER, OPPONENT, UNINVOLVED] {
                let received = w
                    .host
                    .sim()
                    .notices(viewer)
                    .filter(|n| n.anchor == self.bay && n.tag == tag)
                    .count();
                assert_eq!(
                    received,
                    usize::from(due && viewer == PLAYER),
                    "{name} for {viewer:?} at {}",
                    w.frame.frame
                );
            }
        }
        if first || last {
            let hidden = w.host.snapshot_for(UNINVOLVED, None);
            assert!(
                !hidden
                    .entities
                    .iter()
                    .any(|e| e.handle == Handle(self.bay.to_wire())
                        || e.handle == Handle(self.guest.to_wire()))
            );
        }
    }

    fn run(&self, w: &mut World, parts: &[Part]) {
        let sim = w.host.sim();
        let ability = w.host.symbols().ability("Ability_SeekService").unwrap();
        assert_eq!(
            sim.context_cast(self.owner, self.guest, self.bay),
            Some(ability)
        );
        assert_eq!(sim.context_cast(UNINVOLVED, self.guest, self.bay), None);
        let credit = w.host.symbols().counter("Economy_Credits").unwrap();
        let funds = |w: &World, h| w.host.sim().counter(ScopeTarget::House(h), credit).unwrap();
        let initial = funds(w, self.owner);
        let site_funds = funds(w, PLAYER);
        let (mut hp, max) = sim.health(self.guest).unwrap();
        assert_eq!(max, 400);
        assert!(hp <= 350);
        let duration = u64::from(light_ticks(self.damaged));
        let request_at = 10 * duration;
        let mut parked = None;
        let mut started = None;
        let mut finished = None;
        let mut paid = 0;
        let mut idle = BTreeSet::new();
        let mut restored = BTreeSet::new();
        let mut active = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut last_light = None;
        let mut last_change = None;
        let condition = if self.damaged { "damaged" } else { "normal" };
        for tick in 0..640 {
            let order = if tick == request_at {
                Some(Command::RequestAbility {
                    house: self.owner,
                    caster: self.guest.into(),
                    ability,
                })
            } else if tick == request_at + 1 {
                Some(Command::SelectAbilityTarget {
                    house: self.owner,
                    caster: self.guest.into(),
                    cast: w.host.sim().cast_sessions(self.guest)[0].id,
                    stage: 0,
                    attempt: 0,
                    target: AbilityTarget::Entity(self.bay),
                })
            } else {
                None
            };
            step(w, order.as_slice());
            let sim = w.host.sim();
            let now = w.frame.frame;
            let position = sim.position(self.guest).unwrap().cell_floor();
            if let Some(site) = sim.parked_service_site(self.guest) {
                assert_eq!(site, self.bay);
                assert_eq!(position, self.pad);
                parked.get_or_insert(now);
            }
            let next = sim.health(self.guest).unwrap().0;
            let first = next > hp && started.is_none();
            let last = hp < max && next == max;
            self.receipts(w, first, last);
            if next != hp {
                assert_eq!(position, self.pad);
                assert_eq!(next, (hp + 8).min(max));
                let start = *started.get_or_insert(now);
                assert_eq!(
                    start,
                    parked.expect("the client must enter before payment") + 4
                );
                assert_eq!(now, start + 15 * paid);
                paid += 1;
                if last {
                    finished = Some(now);
                }
                hp = next;
            }
            assert_eq!(initial - funds(w, self.owner), 2 * paid as i64);
            if self.owner != PLAYER {
                assert_eq!(funds(w, PLAYER), site_funds);
            }
            let (part_index, part) = visible(w, self.bay, parts);
            assert_eq!(part.damage, self.damaged, "health variant at {now}");
            let (stage, age) = if let Some(end) = finished {
                if now - end < 44 {
                    ("ServiceRetract", now - end)
                } else {
                    ("Activity", now - end - 44)
                }
            } else if let Some(start) = started {
                assert_eq!(sim.parked_service_site(self.guest), Some(self.bay));
                if now - start < 44 {
                    ("ServiceExtend", now - start)
                } else {
                    ("ServiceWork", now - start - 44)
                }
            } else {
                ("Activity", tick)
            };
            assert_eq!(part.stage, stage, "frame {now}");
            if stage == "Activity" {
                if let Some(previous) = last_light.replace(part.index)
                    && part.index != previous
                {
                    assert_eq!(part.index, (previous + 1) % 10, "lights at {now}");
                    if let Some(change) = last_change.replace(now) {
                        assert_eq!(now - change, duration, "light cadence at {now}");
                    }
                }
            } else {
                last_light = None;
                last_change = None;
            }
            let label = match stage {
                "Activity" if finished.is_some() => {
                    restored.insert(part.index);
                    "restored"
                }
                "Activity" => {
                    idle.insert(part.index);
                    "lights"
                }
                "ServiceWork" => {
                    assert_eq!(u64::from(part.index), age / 2 % 6);
                    active.insert(part.index);
                    "work"
                }
                _ => {
                    assert_eq!(u64::from(part.index), age / 2);
                    stage
                }
            };
            let probe = match stage {
                "Activity" => 9,
                "ServiceWork" => 4,
                _ => 11,
            };
            if part.index == probe && seen.insert(label) {
                checkpoint(w, part_index, &format!("{condition}-{label}"));
            }
            if restored.len() == 10 && w.host.sim().movement_status(self.guest).unwrap().ready {
                assert_eq!((idle.len(), active.len(), seen.len()), (10, 6, 5));
                assert_eq!(hp, 400);
                // NADEPT has a 4 x 3 footprint and a service slot at (2, 1).
                assert!(
                    !(-2..2).contains(&(position.x - self.pad.x))
                        || !(-1..2).contains(&(position.y - self.pad.y)),
                    "guest stopped inside the footprint at {position:?}"
                );
                assert_eq!(w.host.sim().parked_service_site(self.guest), None);
                assert_ne!(
                    w.host.sim().context_cast(self.owner, self.guest, self.bay),
                    Some(ability)
                );
                return;
            }
        }
        panic!(
            "incomplete {condition} visit, parked {parked:?}, paid {paid}, finished {finished:?}"
        );
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_animation_depot_charges_owner_then_ally_and_restores_the_lights() {
    // The third house keeps a real opposing view after the second house joins.
    let mut w = World::map_view(
        "xmp03t4.map",
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=2\nFogOfWar=Yes\n[HouseHandicaps]\nMulti2=1\nMulti3=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    beams::place(&mut w, "NAPOWR", [-3, 0]);
    let bay = beams::place(&mut w, "NADEPT", [4, 3]);
    let origin = w.host.sim().position(bay).unwrap().cell_floor();
    let pad = cell(origin.x + 2, origin.y + 1);
    w.camera.center = project_cell(pad.x, pad.y, w.index.height(pad.x, pad.y));
    w.camera.center[1] -= 32.;
    for _ in 0..85 {
        step(&mut w, &[]);
    }
    let gunner = beams::spawn(&mut w, "HTNK", PLAYER, [11, 4]);
    let parts = references(&mut w, bay);
    for (owner, damaged) in [(PLAYER, false), (OPPONENT, true)] {
        if damaged {
            damage(&mut w, gunner, bay, 600);
            let alliance = w.host.houses()[PLAYER.0 as usize].alliance;
            step(
                &mut w,
                &[Command::SetAlliance {
                    house: owner,
                    alliance,
                }],
            );
            assert_eq!(w.host.sim().houses_are_allied(PLAYER, owner), Some(true));
        }
        let guest = beams::spawn(&mut w, "HTNK", owner, [10, 4]);
        damage(&mut w, gunner, guest, 350);
        Visit {
            owner,
            damaged,
            guest,
            bay,
            pad,
        }
        .run(&mut w, &parts);
    }
}
