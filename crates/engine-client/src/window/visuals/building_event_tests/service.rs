// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_render_proto::{Identity, RenderFramePacket};
use engine_schema::{RuleSources, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialEntitySpawn, InitialScene,
    ScopeTarget,
};

const PLAYER: HouseId = HouseId(0);

#[test]
fn service_layers_require_a_known_tag_and_an_independent_matching_clock() {
    let c = compile_ini("rules", "[Entity:Site]\n[Tag:Working]").unwrap();
    let compile = |fields: &str| {
        let text = format!(
            "[Visual:Site]\nKind=SHP\nImage=b.shp\nPalette=p.pal\n[Layer:Site:Arm]\nKind=SHP\nImage=a.shp\nPalette=p.pal\nIdle.Frames=3\nWhen.ServiceClient={fields}\n"
        );
        VisualConfig::compile("views", &text, &c.rules, &c.symbols)
    };
    for good in [
        "Working,Begin\nPlayback=OnceThenHide",
        "Working,Active",
        "Working,End\nPlayback=OnceThenHide",
    ] {
        compile(good).unwrap();
    }
    for bad in [
        "Missing,Active",
        "Working",
        "Working,Begin",
        "Working,End\nPlayback=Once",
        "Working,Active\nPlayback=OnceThenHide",
        "Working,Start",
        "Working,Active,extra",
        "Working,Active\nWhen.Servicing=yes",
        "Working,Active\nFrameSync=Body",
        "Working,Begin\nPlayback=OnceThenHide\nWhen.Event=Notice(Working)",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

struct Visit {
    host: SessionHost,
    config: VisualConfig,
    bay: EntityId,
    guest: EntityId,
    arm_slot: &'static str,
}

impl Visit {
    fn new(name: &str, damaged: bool, hp: i64, funds: i64) -> Self {
        let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
        let src = RuleSources::read(&pack.join("rules.ini")).unwrap();
        let c = compile_layers(&src.layers().collect::<Vec<_>>()).unwrap();
        let text = VisualConfig::read(pack.join("visuals.ini")).unwrap();
        let config = VisualConfig::compile("pack", &text, &c.rules, &c.symbols).unwrap();
        let marine = matches!(name, "GAYARD" | "NAYARD" | "YAYARD");
        let cell = TerrainCell {
            ramp: 0,
            height: 0,
            edges: 15,
            blocked: false,
            land_type: 0,
        };
        let map = StaticMap::from_cells(
            (0..32)
                .flat_map(|y| {
                    (0..32).map(move |x| {
                        let water = marine && x >= 8;
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type: if water { 3 } else { 0 },
                                ..cell
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let site = c.symbols.template(name).unwrap();
        let client = c
            .symbols
            .template(if marine { "HYD" } else { "HTNK" })
            .unwrap();
        let units = [
            (site, 8, 5, damaged.then_some(300)),
            (client, 14, 6, Some(hp)),
        ];
        let initial = InitialScene {
            spawns: units
                .into_iter()
                .map(|(template, x, y, health_override)| InitialEntitySpawn {
                    template,
                    house: PLAYER,
                    cell: CellCoord { x, y },
                    facing: 0,
                    surface_id: 0,
                    health_override,
                })
                .collect(),
            ..Default::default()
        };
        let credit = Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: c.symbols.counter("Economy_Credits").unwrap(),
            delta: funds,
        };
        let mut host = SessionHost::new_shared_with_scene(
            map.into(),
            c,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 6,
                    alliance: 1,
                },
            ],
            initial,
            vec![credit],
        )
        .unwrap();
        host.enable_presentation();
        let id = |kind| {
            host.sim()
                .entities()
                .find(|&id| host.sim().template(id) == Some(kind))
                .unwrap()
        };
        let bay = id(site);
        let guest = id(client);
        let counter = host.symbols().counter("Structure_Placed").unwrap();
        let target = ScopeTarget::Entity(bay);
        if host.sim().counter(target, counter) == Some(0) {
            host.step(&[Command::AddCounter {
                target,
                counter,
                delta: 1,
            }])
            .unwrap();
        }
        for _ in 0..5 {
            host.step(&[]).unwrap();
        }
        let ability = host.symbols().ability("Ability_SeekService").unwrap();
        host.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: guest.into(),
            ability,
        }])
        .unwrap();
        host.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: guest.into(),
            cast: host.sim().cast_sessions(guest)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(bay),
        }])
        .unwrap();
        assert_eq!(host.sim().parked_service_site(guest), None);
        Self {
            host,
            config,
            bay,
            guest,
            arm_slot: if marine {
                "LayerSlot_Work"
            } else {
                "LayerSlot_ServiceArm"
            },
        }
    }

    fn sample(&self, slots: &mut Slots, frame: &RenderFramePacket) -> (String, u32) {
        let hash = self.host.sim().state_hash();
        let site = frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(self.bay.to_wire()))
            .unwrap();
        let layers = self.config.layers(site.template_id);
        slots.begin();
        slots.observe(Some(&self.config), frame);
        if slots.observe_cues(Some(&self.config), frame, &frame.transient_fx.cues) {
            slots.observe_notices(frame, Some(&self.host), |_| {});
        }
        slots.index_deliveries(Some(&self.host), frame, Some(&self.config));
        let result = slots.select(layers, site, Some(&self.host), frame.frame, None, None);
        slots.finish();
        let mut visible = layers.iter().zip(result.poses).filter_map(|(layer, pose)| {
            if layer.state.slot.as_deref() != Some(self.arm_slot) {
                return None;
            }
            let VisualPose::Idle { elapsed_frames } = pose? else {
                panic!("unexpected arm pose")
            };
            Some((
                layer.name.clone(),
                layer.visual.idle.frame(0, elapsed_frames).unwrap(),
            ))
        });
        let current = visible.next().expect("a parked or moving arm");
        assert!(
            visible.next().is_none(),
            "overlapping idle, work or transition"
        );
        assert_eq!(hash, self.host.sim().state_hash());
        current
    }

    fn now(&self, slots: &mut Slots) -> (String, u32) {
        self.sample(slots, &self.host.snapshot_for(PLAYER, None))
    }

    fn hp(&self) -> i64 {
        self.host.sim().health(self.guest).unwrap().0
    }
}

#[test]
fn land_and_naval_bays_play_every_service_strip_in_both_health_bands() {
    // Travel length, work length, ticks per frame, work/retract starts and damage offset.
    for (name, travel, work, ticks, loop_start, retract_start, damage) in [
        ("GADEPT", 10, 20, 4, 0, 0, None),
        ("NADEPT", 22, 6, 2, 22, 28, Some(50)),
        ("CAOUTP", 10, 20, 4, 0, 0, None),
        ("GAYARD", 6, 6, 4, 6, 12, Some(18)),
        ("NAYARD", 6, 6, 4, 6, 12, Some(18)),
        ("YAYARD", 16, 16, 4, 0, 0, Some(16)),
    ] {
        for damaged in [false, true] {
            let mut visit = Visit::new(name, damaged, 319, 100);
            let mut slots = Slots::default();
            // The source arms specify Normalized=no at both ends of the clock.
            slots.rate = Some(if damaged { 5 } else { 0 });
            let mut started = None;
            let mut finished = None;
            let mut counts = [0; 3];
            for _ in 0..410 {
                let now = visit.host.sim().frame();
                if visit.hp() > 319 {
                    started.get_or_insert(now);
                }
                if visit.hp() == 400 {
                    finished.get_or_insert(now);
                }
                let (layer, index) = visit.now(&mut slots);
                let duration = travel * ticks;
                let (phase, offset, base, frames) = if let Some(end) = finished {
                    if now - end >= duration {
                        assert!(!layer.starts_with("Layer_Service"));
                        break;
                    }
                    ("Retract", now - end, retract_start, travel)
                } else if let Some(start) = started {
                    assert_eq!(
                        visit.host.sim().parked_service_site(visit.guest),
                        Some(visit.bay)
                    );
                    if now - start < duration {
                        ("Extend", now - start, 0, travel)
                    } else {
                        ("Work", now - start - duration, loop_start, work)
                    }
                } else {
                    assert!(!layer.starts_with("Layer_Service"));
                    visit.host.step(&[]).unwrap();
                    continue;
                };
                let suffix = if damaged { "Damaged" } else { "" };
                assert_eq!(
                    layer,
                    format!("Layer_Service{phase}{suffix}"),
                    "{name} {now}"
                );
                let damaged_offset = if damaged { damage.unwrap_or(frames) } else { 0 };
                assert_eq!(
                    u64::from(index),
                    base + damaged_offset + (offset / ticks) % frames,
                    "{name} {layer} {now}"
                );
                counts[match phase {
                    "Extend" => 0,
                    "Work" => 1,
                    _ => 2,
                }] += 1;
                visit.host.step(&[]).unwrap();
            }
            assert_eq!(
                counts,
                [travel * ticks, 150 - travel * ticks, travel * ticks],
                "{name}"
            );
            assert_eq!(visit.hp(), 400);
            assert_eq!(visit.host.sim().parked_service_site(visit.guest), None);
        }
    }
}

#[test]
fn service_debt_recovery_observation_reset_and_lost_guest_are_separate() {
    let mut v = Visit::new("GADEPT", false, 319, 8);
    let mut slots = Slots::default();
    for _ in 0..200 {
        if v.now(&mut slots).0 == "Layer_ServiceRetract" {
            break;
        }
        v.host.step(&[]).unwrap();
    }
    assert_eq!(v.hp(), 351);
    assert_eq!(v.host.sim().parked_service_site(v.guest), Some(v.bay));
    assert_eq!(v.now(&mut slots), ("Layer_ServiceRetract".to_owned(), 0));
    for _ in 0..8 {
        v.host.step(&[]).unwrap();
    }
    slots = Slots::compatible(&slots, Some(&v.config), Some(&v.config));
    assert_eq!(v.now(&mut slots), ("Layer_ServiceRetract".to_owned(), 2));
    let mut captured = v.host.snapshot_for(PLAYER, None);
    captured
        .entities
        .iter_mut()
        .find(|e| e.handle == Handle(v.bay.to_wire()))
        .unwrap()
        .identity = Identity::trusted(1);
    let mut changed = Slots::compatible(&slots, Some(&v.config), Some(&v.config));
    assert_eq!(v.sample(&mut changed, &captured).0, "Layer_Activity");
    let mut other = v.host.snapshot_for(PLAYER, None);
    other.observer = Some(1);
    other.fog = None;
    assert_eq!(v.sample(&mut slots, &other).0, "Layer_Activity");
    assert_eq!(v.now(&mut slots).0, "Layer_Activity");
    v.host
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: v.host.symbols().counter("Economy_Credits").unwrap(),
            delta: 100,
        }])
        .unwrap();
    for _ in 0..16 {
        if v.hp() > 351 {
            break;
        }
        assert_eq!(v.now(&mut slots).0, "Layer_Activity");
        v.host.step(&[]).unwrap();
    }
    assert_eq!(v.hp(), 359);
    let mut masked = v.host.snapshot_for(PLAYER, None);
    masked.observer = Some(1);
    masked.fog = None;
    let guest = masked
        .entities
        .iter_mut()
        .find(|e| e.handle == Handle(v.guest.to_wire()))
        .unwrap();
    guest.identity = Identity::Appearance {
        house: None,
        manual_attack: false,
    };
    assert_eq!(v.sample(&mut Slots::default(), &masked).0, "Layer_Activity");
    assert_eq!(v.now(&mut slots).0, "Layer_ServiceExtend");
    for _ in 0..42 {
        v.host.step(&[]).unwrap();
    }
    assert_eq!(v.now(&mut slots).0, "Layer_ServiceWork");
    v.host
        .step(&[Command::Despawn { entity: v.guest }])
        .unwrap();
    assert_eq!(v.host.sim().parked_service_site(v.guest), None);
    assert_eq!(v.now(&mut slots).0, "Layer_ServiceRetract");
}

#[test]
fn a_single_payment_plays_the_sites_receipted_start_once_after_departure() {
    let mut v = Visit::new("GADEPT", false, 399, 2);
    let mut slots = Slots::default();
    for _ in 0..160 {
        if v.hp() == 400 {
            break;
        }
        assert_eq!(v.now(&mut slots).0, "Layer_Activity");
        v.host.step(&[]).unwrap();
    }
    assert_eq!(v.hp(), 400);
    assert_eq!(v.host.sim().parked_service_site(v.guest), None);
    let mut other = v.host.snapshot_for(PLAYER, None);
    other.observer = Some(1);
    other.fog = None;
    assert_eq!(v.sample(&mut Slots::default(), &other).0, "Layer_Activity");
    for _ in 0..2 {
        assert_eq!(v.now(&mut slots), ("Layer_ServiceExtend".to_owned(), 0));
    }
    v.host.step(&[]).unwrap();
    assert_eq!(v.now(&mut slots), ("Layer_ServiceRetract".to_owned(), 0));
}
