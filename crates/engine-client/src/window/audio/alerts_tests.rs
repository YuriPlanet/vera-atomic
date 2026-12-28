// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    observed_tests::run,
    pack_tests::{actor, session},
    *,
};
use crate::{
    visuals::VisualConfig,
    window::{
        controls::EventHistory,
        display::{Alert, attack_class},
        minimap::Minimap,
    },
};
use engine_map::CellCoord;
use engine_math::SimFixed;
use engine_render_proto::{
    Layer, TerrainPacket,
    fx::{Hit, Pose},
};
use engine_sim::{AbilityTarget, HouseId, Position};

mod intelligence;

fn style(host: &SessionHost) -> crate::visuals::TacticalStyle {
    VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/visuals.ini"),
        )
        .unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap()
    .tactical
    .unwrap()
}

#[test]
fn unannounced_abilities_private_sites_and_wrong_audiences_are_not_bindable() {
    let (host, cfg, _) = session();
    let compile = |event: &str| {
        AudioConfig::compile_bound(
            "audio.ini",
            &format!(
                "[Sound:Message]\nChannel=EVA\nAsset=voice\nDuration=3\n[Event:{event}]\nSound=Message\n"
            ),
            host.symbols(),
            host.rules(),
        )
    };
    for good in [
        "Broadcast:NukeSpecial",
        "Activated:SpyPlaneSpecial",
        "Discovered:GAWEAT",
        "ConditionEntered:Technology_FundsAdvisory",
    ] {
        compile(good).unwrap();
    }
    for bad in [
        "Activated:NukeSpecial",
        "Broadcast:SpyPlaneSpecial",
        "Discovered:BRUTE",
        "Discovered",
        "ConditionEntered:Missing",
        "ConditionExited:Specialist_SatelliteCoverage]\nRepeatTicks=1\n[Invalid",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
    let count = |matches: fn(AudioEvent) -> bool| {
        cfg.events
            .keys()
            .filter(|(event, _)| matches(*event))
            .count()
    };
    assert_eq!(count(|e| matches!(e, AudioEvent::Discovered)), 6);
    // The sixth activation uses three Dummy entries in the retail voice table.
    assert_eq!(count(|e| matches!(e, AudioEvent::Broadcast(_))), 5);
}

#[test]
fn pack_owner_collector_and_ally_share_suppression_without_disclosing_allied_units() {
    let (mut host, cfg, mut feed) = session();
    let style = style(&host);
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(&[]).unwrap();
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let template = |name: &str| host.symbols().template(name).unwrap().0;
    assert_eq!(style.base_suppress_ticks, 600);
    for name in ["HARV", "CMIN", "SMIN", "YAREFN"] {
        assert_eq!(
            attack_class(host.rules(), template(name), false, Some(&style)),
            Some(Alert::Collector)
        );
    }
    assert_eq!(
        attack_class(host.rules(), template("SLAV"), false, Some(&style)),
        Some(Alert::Combat)
    );
    let pose = Pose {
        position: CENTER,
        layer: Layer::Ground,
        surface_id: 0,
    };
    for (name, ally, expected) in [
        ("GACNST", false, &["cyur054", "ubase"][..]),
        ("GACNST", true, &["cyur045", "ubase"][..]),
        ("YAREFN", false, &["cyur037"][..]),
        ("SMIN", true, &[][..]),
        ("SLAV", true, &[][..]),
    ] {
        let hit = Cue {
            frame: after.frame,
            sequence: 0,
            kind: CueKind::DamageApplied {
                entity: Handle(1),
                template: template(name),
                pose: Some(pose),
                hit: Hit {
                    alerts_owner: !ally,
                    alerts_ally: ally,
                    warhead: None,
                    previous: 10,
                    current: 8,
                    maximum: 10,
                },
            },
        };
        let alerts = feed.triggers(&cfg, &host, &before, &after, &[hit], Some(&style));
        let samples: Vec<_> = alerts
            .iter()
            .map(|a| cfg.sound(a.sound).unwrap().asset.as_str())
            .collect();
        assert_eq!(samples, expected, "{name} ally={ally}");
    }
    let shot = Cue {
        frame: after.frame,
        sequence: 0,
        kind: CueKind::Emitted {
            entity: Handle(1),
            template: template("Support_SurveySnapshot"),
            pose,
        },
    };
    let heard = cfg.triggers(&[shot]);
    assert_eq!(heard.len(), 1);
    assert_eq!(cfg.sound(heard[0].sound).unwrap().asset, "vspysnap");
}

pub(super) fn spawn(host: &SessionHost, house: HouseId, name: &str, x: i32, y: i32) -> Command {
    let half = |i: i32| SimFixed::from_bits((i64::from(i) << 32) + (1 << 31));
    Command::Spawn {
        house,
        template: host.symbols().template(name).unwrap(),
        position: Position {
            x: half(x),
            y: half(y),
        },
    }
}

#[test]
fn pack_site_requires_completed_nonlocal_placement_and_only_foes_trigger_voice() {
    for allied in [false, true] {
        // Diplomacy disallows forming a last alliance with no remaining enemy.
        let (mut host, cfg, mut feed) = pack_tests::with_allies(
            None,
            &[engine_sim::HouseSetup {
                side: 3,
                alliance: 0,
            }],
        );
        let style = style(&host);
        assert_eq!(style.site_color, Some([255, 255, 0]));
        let owner = HouseId(if allied { 2 } else { 1 });
        assert_eq!(
            host.sim().houses_are_allied(LOCAL_HOUSE, owner),
            Some(allied)
        );
        let commands = [spawn(&host, owner, "AMCV", 11, 11)];
        run(&mut host, &cfg, &mut feed, &commands);
        let request = |host: &SessionHost, name: &str, action: &str| Command::RequestAbility {
            house: owner,
            caster: actor(host, name).into(),
            ability: host.symbols().ability(action).unwrap(),
        };
        let deploy = request(&host, "AMCV", "AMCV_Deploy");
        run(&mut host, &cfg, &mut feed, &[deploy]);
        let cmd = spawn(&host, owner, "NAMISL", 15, 10);
        let seen = run(&mut host, &cfg, &mut feed, &[cmd]);
        assert!(!seen.iter().any(|s| s == "cyur001"));
        let order = request(&host, "NAMISL", "Ability_PlaceBuilding");
        run(&mut host, &cfg, &mut feed, &[order]);
        let id = actor(&host, "NAMISL");
        let place = Command::SelectAbilityTarget {
            house: owner,
            caster: id.into(),
            cast: host.sim().cast_sessions(id)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Cell(CellCoord { x: 15, y: 10 }),
        };
        let heard = run(&mut host, &cfg, &mut feed, &[place]);
        assert_eq!(host.sim().is_blueprint_pending(id), Some(false));
        assert_eq!(
            heard.iter().filter(|s| *s == "cyur001").count(),
            usize::from(!allied)
        );
        let mut history = EventHistory::default();
        let mut map = Minimap::new(&TerrainPacket::default());
        let frame = host.snapshot_for(LOCAL_HOUSE, None);
        map.observe_signals(&mut history, &host, &frame, &style);
        assert!(history.cycle(std::time::Instant::now()).is_some());
        let later = run(&mut host, &cfg, &mut feed, &[]);
        assert!(!later.iter().any(|s| s == "cyur001"));
    }
}
