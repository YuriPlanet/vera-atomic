// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use engine_map::CellCoord;
use engine_render_proto::Gauge;
use engine_schema::{RuleKind, RuleSources, UiBindingId, compile_layers};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, ScopeTarget};

const PLAYER: HouseId = HouseId(0);

#[test]
fn public_timer_rejects_private_sources_invalid_thresholds_and_conflicting_clocks() {
    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let src = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let c = compile_layers(&src.layers().collect::<Vec<_>>()).unwrap();
    let compile = |trigger: &str| {
        let art = "Kind=SHP\nImage=practice.shp\nPalette=practice.pal";
        let text = format!(
            "[Visual:NAMISL]\n{art}\n[Layer:NAMISL:Hatch]\n{art}\nIdle.Frames=4\nWhen.PublicTimer={trigger}"
        );
        VisualConfig::compile("test", &text, &c.rules, &c.symbols)
    };
    for arg in [
        "Nuke_Clock,0,Active",
        "Nuke_Clock,8999,Begin\nPlayback=OnceThenHide",
        "Nuke_Clock,900,End\nPlayback=ReverseThenHide",
    ] {
        compile(arg).unwrap();
    }
    for arg in [
        "NukeSpecial,900,Active",
        "Nuke_Clock,9000,Active",
        "Nuke_Clock,-1,Active",
        "Nuke_Clock,900,Middle",
        "Nuke_Clock,900,Active,Extra",
        "Nuke_Clock,900,End",
        "Nuke_Clock,900,Begin\nPlayback=Reverse",
        "Nuke_Clock,900,Active\nPlayback=OnceThenHide",
        "Nuke_Clock,900,Active\nWhen.ServiceClient=Structure_ServiceStarted,Active",
        "Nuke_Clock,900,Active\nWhen.Event=BlueprintPlaced",
    ] {
        assert!(compile(arg).is_err(), "{arg}");
    }
}

struct Device {
    host: SessionHost,
    config: VisualConfig,
    site: EntityId,
    clock: UiBindingId,
    slots: Slots,
}

impl Device {
    fn new(name: &str, yard: &str, side: u32, clock: &str) -> Self {
        let (mut host, config, site) = placed_building(name, yard, side);
        let clock = UiBindingId(
            host.symbols()
                .iter()
                .find(|s| s.kind == RuleKind::UiBinding && s.name == clock)
                .unwrap()
                .id,
        );
        host.step(&[Command::AddCounter {
            counter: host.symbols().counter("Power_Supply").unwrap(),
            target: ScopeTarget::House(PLAYER),
            delta: 1200,
        }])
        .unwrap();
        Self {
            host,
            config,
            site,
            clock,
            slots: Slots::default(),
        }
    }

    fn clock(&self) -> (u64, u64, bool) {
        self.host.sim().public_timers(self.clock)[0].expect("placed source")
    }

    fn step(&mut self, frames: u64) {
        for _ in 0..frames {
            self.host.step(&[]).unwrap();
        }
    }

    fn request(&mut self, name: &str) {
        self.host
            .step(&[Command::RequestAbility {
                house: PLAYER,
                caster: self.site.into(),
                ability: self.host.symbols().ability(name).unwrap(),
            }])
            .unwrap();
    }

    fn sample(&mut self, hp: i64) -> (String, u32) {
        let hash = self.host.sim().state_hash();
        let packet = self.host.snapshot_for(PLAYER, None);
        let mut site = *packet
            .entities
            .iter()
            .find(|e| e.handle == Handle(self.site.to_wire()))
            .unwrap();
        site.health = Some(Gauge {
            current: hp,
            maximum: 100,
        });
        let layers = self.config.layers(site.template_id);
        self.slots.begin();
        self.slots.observe(Some(&self.config), &packet);
        self.slots
            .observe_cues(Some(&self.config), &packet, &packet.transient_fx.cues);
        let visible = self
            .slots
            .select(layers, &site, Some(&self.host), packet.frame, None, None);
        self.slots.finish();
        assert_eq!(hash, self.host.sim().state_hash());
        if layers
            .iter()
            .any(|l| l.state.replace_body && l.state.activity.is_some())
        {
            let backing = if hp > 50 {
                "Layer_Backplate"
            } else {
                "Layer_BackplateDamaged"
            };
            assert!(
                layers
                    .iter()
                    .zip(&visible.poses)
                    .any(|(l, p)| l.name == backing && p.is_some())
            );
            let Some(i) = visible.replacement else {
                assert!(hp > 50);
                let body = self.config.definition(site.template_id).unwrap();
                return ("Layer_Standby".to_owned(), body.idle.frame(0, 0).unwrap());
            };
            let VisualPose::Idle { elapsed_frames } = visible.poses[i].unwrap() else {
                panic!("expected body clip")
            };
            return (
                layers[i].name.clone(),
                layers[i].visual.idle.frame(0, elapsed_frames).unwrap(),
            );
        }
        let mut stages = layers
            .iter()
            .zip(visible.poses)
            .filter_map(|(layer, pose)| {
                if layer.state.slot.as_deref() != Some("LayerSlot_Charge") {
                    return None;
                }
                let VisualPose::Idle { elapsed_frames } = pose? else {
                    panic!("expected mounted strip")
                };
                Some((
                    layer.name.clone(),
                    layer.visual.idle.frame(0, elapsed_frames).unwrap(),
                ))
            });
        let result = stages.next().expect("no charge art");
        assert!(stages.next().is_none(), "two stages overlap");
        result
    }

    fn reset(&mut self, fire: bool) {
        if fire {
            self.step(self.clock().0);
            assert_eq!(self.clock().0, 0);
            assert_eq!(self.sample(100).0, "Layer_Ready");
            self.request("NukeSpecial");
            self.host
                .step(&[Command::SelectAbilityTarget {
                    house: PLAYER,
                    caster: self.site.into(),
                    cast: self.host.sim().cast_sessions(self.site)[0].id,
                    stage: 0,
                    attempt: 0,
                    target: AbilityTarget::Cell(CellCoord { x: 24, y: 24 }),
                }])
                .unwrap();
        } else {
            self.host
                .step(&[Command::AddCounter {
                    counter: self
                        .host
                        .symbols()
                        .counter("Specialist_Intrusions")
                        .unwrap(),
                    target: ScopeTarget::Entity(self.site),
                    delta: 1,
                }])
                .unwrap();
        }
        assert!(self.clock().0 > 900);
    }
}

#[test]
fn public_clock_freezes_on_power_loss_and_does_not_replay_after_lost_sight() {
    let mut site = Device::new("NAIRON", "NACNST", 5, "IronCurtain_Clock");
    site.step(12);
    site.step(site.clock().0 - 901);
    assert_eq!(site.sample(100).0, "Layer_Standby");
    site.step(1);
    assert_eq!(site.sample(100), ("Layer_Open".into(), 0));
    site.step(8);
    site.request("Structure_TogglePower");
    let stopped = site.clock();
    assert!(stopped.2);
    let pose = site.sample(100);
    assert_eq!(pose, ("Layer_Open".into(), 2));
    site.step(60);
    assert_eq!(site.clock(), stopped);
    assert_eq!(site.sample(100), pose);
    site.request("Structure_TogglePower");
    assert!(!site.clock().2);
    assert_eq!(site.sample(100), pose);
    site.step(4);
    assert_eq!(site.sample(100), ("Layer_Open".into(), 3));
    // A packet where the site is absent drops both the transition and its clock.
    site.slots.begin();
    site.slots.finish();
    site.step(1);
    assert_eq!(site.sample(100).0, "Layer_Ready");
    site.slots.begin();
    site.slots.finish();
    site.reset(false);
    assert_eq!(site.sample(100).0, "Layer_Standby");
}

#[test]
fn six_public_clocks_drive_real_open_hold_reset_and_close_strips() {
    // Opening count, damaged opening start, closing count. The weather machine
    // reuses its first strip in reverse, including the separate damage band.
    for (name, yard, side, clock, open, damage, close) in [
        ("NAIRON", "NACNST", 5, "IronCurtain_Clock", 11, 21, 12),
        ("GACSPH", "GACNST", 0, "ChronoSphere_Clock", 12, 12, 15),
        ("YAGNTC", "YACNST", 9, "GeneticConverter_Clock", 31, 31, 31),
        ("YAPPET", "YACNST", 9, "PsychicDominator_Clock", 19, 19, 19),
        ("GAWEAT", "GACNST", 0, "LightningStorm_Clock", 12, 12, 12),
        ("NAMISL", "NACNST", 5, "Nuke_Clock", 16, 16, 16),
    ] {
        let mut site = Device::new(name, yard, side, clock);
        site.step(12);
        let (left, _, paused) = site.clock();
        assert!(!paused, "{name}");
        site.step(left - 901);
        assert_eq!(site.clock().0, 901, "{name}");
        assert_eq!(site.sample(100).0, "Layer_Standby", "{name}");
        let damaged_closed = site.sample(50);
        if name == "NAMISL" {
            assert_eq!(damaged_closed, ("Layer_DamagedBody".into(), 1));
        } else {
            assert_eq!(damaged_closed.0, "Layer_StandbyDamaged", "{name}");
        }
        site.step(1);
        for i in 0..open {
            let damaged = i >= open / 2;
            let layer = if damaged {
                "Layer_OpenDamaged"
            } else {
                "Layer_Open"
            };
            let hp = if damaged { 50 } else { 51 };
            let expected = (layer.to_string(), if damaged { damage + i } else { i });
            assert_eq!(site.sample(hp), expected, "{name} {i}");
            assert_eq!(site.sample(hp), expected, "duplicate {name} {i}");
            site.step(4);
        }
        assert_eq!(site.sample(100).0, "Layer_Ready", "{name}");
        assert!(site.clock().0 > 0);
        site.reset(name == "NAMISL");
        for i in 0..close {
            let index = if name == "GAWEAT" { close - 1 - i } else { i };
            assert_eq!(
                site.sample(50),
                ("Layer_CloseDamaged".into(), close + index),
                "{name} {i}"
            );
            site.step(4);
        }
        assert_eq!(site.sample(100).0, "Layer_Standby", "{name}");
        assert_eq!(site.sample(50).0, damaged_closed.0, "{name}");
    }
}
