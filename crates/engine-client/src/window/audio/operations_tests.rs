// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    alerts_tests::spawn,
    observed_tests::{run, submit},
    pack_tests::{actor, flat_map},
    *,
};
use engine_render_proto::{Layer, fx::Pose};
use engine_sim::{
    AbilityTarget, HouseId, HouseSetup, InitialEntitySpawn, InitialScene, OperationId,
};

type Site<'a> = (&'a str, u32, i32, i32, Option<i64>);

fn scenario(
    side: u32,
    funds: i64,
    sites: &[Site<'_>],
) -> (SessionHost, AudioConfig, AudioFeedback) {
    let layer = engine_schema::IniLayer {
        name: "radio-operations.ini",
        text: include_str!("../../../scenarios/skirmish-pack/testing/radio-operations.ini"),
    };
    let (_, cfg, compilation) = tests::pack_audio_with(Some(layer));
    let initial = InitialScene {
        spawns: sites
            .iter()
            .map(|&(name, owner, x, y, hp)| InitialEntitySpawn {
                template: compilation.symbols.template(name).unwrap(),
                house: HouseId(owner),
                cell: engine_map::CellCoord { x, y },
                facing: 0,
                surface_id: 0,
                health_override: hp,
            })
            .collect(),
        ..Default::default()
    };
    let money = compilation.symbols.counter("Economy_Credits").unwrap();
    let mut host = SessionHost::new_shared_with_scene(
        flat_map().into(),
        compilation,
        vec![
            HouseSetup { side, alliance: 0 },
            HouseSetup {
                side: 6,
                alliance: 1,
            },
        ],
        initial,
        vec![Command::AddCounter {
            target: ScopeTarget::House(LOCAL_HOUSE),
            counter: money,
            delta: funds,
        }],
    )
    .unwrap();
    host.enable_presentation();
    // Initial scenes supply an existing footprint. Activate its authored ledger
    // through the same counter transition as a newly accepted placement.
    let counter = host.symbols().counter("Structure_Placed").unwrap();
    let placement = host
        .sim()
        .entities()
        .filter(|&id| host.sim().counter(ScopeTarget::Entity(id), counter) == Some(0))
        .map(|id| Command::AddCounter {
            target: ScopeTarget::Entity(id),
            counter,
            delta: 1,
        })
        .collect::<Vec<_>>();
    host.step(&placement).unwrap();
    for _ in 0..5 {
        host.step(&[]).unwrap();
    }
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    (host, cfg, feed)
}

fn factory(side: u32) -> (SessionHost, AudioConfig, AudioFeedback) {
    scenario(side, 1000, &[("Test_RadioPlant", 0, 12, 11, None)])
}

fn dispatch(
    host: &mut SessionHost,
    cfg: &AudioConfig,
    feed: &mut AudioFeedback,
    command: Command,
) -> (Option<OperationId>, Vec<String>) {
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    let result = host
        .step_with_ability_receipts(std::slice::from_ref(&command))
        .unwrap();
    assert_eq!(result.rejection(0), None);
    feed.production(cfg, host, std::slice::from_ref(&command), &result);
    feed.submitted(host, &before, &command, result.rejection(0));
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let samples = feed
        .triggers(cfg, host, &before, &after, &after.transient_fx.cues, None)
        .into_iter()
        .map(|t| cfg.sound(t.sound).unwrap().asset.clone())
        .collect();
    (result.single(0), samples)
}

#[test]
fn radio_follows_the_active_order_for_each_side() {
    for (side, voice) in [(0, "ceva"), (5, "csof"), (9, "cyur")] {
        let (mut host, cfg, mut feed) = factory(side);
        let plant = actor(&host, "Test_RadioPlant");
        let infantry = submit(&host, plant, "Ability_RadioFoot");
        let armor = submit(&host, plant, "Ability_RadioArmor");
        let mut issue = |command| dispatch(&mut host, &cfg, &mut feed, command);
        let (head, heard) = issue(infantry);
        let head = head.unwrap();
        assert_eq!(heard, [format!("{voice}066")]);
        let (tail, heard) = issue(armor.clone());
        assert!(heard.is_empty(), "{heard:?}");
        let cancel = |operation| Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation,
        };
        assert!(issue(cancel(tail.unwrap())).1.is_empty());
        let hold = |held| Command::SetOperationHold {
            house: LOCAL_HOUSE,
            operation: head,
            held,
        };
        assert_eq!(issue(hold(true)).1, [format!("{voice}056")]);
        assert!(issue(hold(true)).1.is_empty());
        assert_eq!(issue(hold(false)).1, [format!("{voice}066")]);
        assert_eq!(issue(cancel(head)).1, [format!("{voice}051")]);
        assert_eq!(issue(armor).1, [format!("{voice}052")]);
        let mut ready = Vec::new();
        for _ in 0..15 {
            ready.extend(run(&mut host, &cfg, &mut feed, &[]));
        }
        assert_eq!(
            ready
                .iter()
                .filter(|s| **s == format!("{voice}062"))
                .count(),
            1
        );
    }
}

#[test]
fn mixed_removals_report_only_a_real_local_loss() {
    let (mut host, cfg, mut feed) = scenario(
        9,
        1000,
        &[
            ("GADEPT", 0, 12, 14, None),
            ("E1", 0, 16, 16, None),
            ("GGI", 0, 16, 17, None),
            ("SENGINEER", 0, 15, 16, None),
        ],
    );
    let commands = [
        spawn(&host, LOCAL_HOUSE, "ASW", 6, 12),
        spawn(&host, LOCAL_HOUSE, "HORNET", 8, 12),
        spawn(&host, HouseId(1), "DTRUCK", 3, 9),
    ];
    run(&mut host, &cfg, &mut feed, &commands);
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(&[]).unwrap();
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let removal = |owner: &str, template: &str, action: Option<&str>| Cue {
        frame: after.frame,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            entity: Handle(actor(&host, owner).to_wire()),
            template: host.symbols().template(template).unwrap().0,
            ability: action.map(|a| host.symbols().ability(a).unwrap().0),
            pose: Some(Pose {
                position: CENTER,
                layer: Layer::Ground,
                surface_id: 0,
            }),
            warhead: None,
        },
    };
    let cues = [
        removal("ASW", "ASW", None),
        removal("HORNET", "HORNET", None),
        removal("DTRUCK", "DTRUCK", None),
        removal("GADEPT", "GADEPT", None),
        removal("SENGINEER", "SENGINEER", Some("Engineer_Repair")),
        removal("E1", "E1", Some("Recycling_Enter")),
        removal("GGI", "GGI", None),
    ];
    let heard = feed.triggers(&cfg, &host, &before, &after, &cues, None);
    assert_eq!(
        heard
            .iter()
            .map(|t| cfg.sound(t.sound).unwrap().asset.as_str())
            .collect::<Vec<_>>(),
        ["cyur064"]
    );
}

#[test]
fn queue_receipts_keep_same_tick_order_and_strip_unacknowledged_suffixes() {
    let (mut host, cfg, mut feed) = factory(5);
    let plant = actor(&host, "Test_RadioPlant");
    let request = submit(&host, plant, "Ability_RadioFoot");
    let commands = [request.clone(), request.clone()];
    let r = host.step_with_ability_receipts(&commands).unwrap();
    assert_eq!(
        r.front_order(0),
        host.symbols().ability("Ability_RadioFoot")
    );
    assert!(r.front_order(1).is_none());
    let hash = host.sim().state_hash();
    feed.production(&cfg, &host, &commands, &r);
    assert_eq!(hash, host.sim().state_hash());
    assert_eq!(feed.eva.take().unwrap().event, AudioEvent::Training);
    let commands = [
        Command::CancelOperation {
            house: LOCAL_HOUSE,
            operation: r.single(0).unwrap(),
        },
        Command::SetOperationHold {
            house: LOCAL_HOUSE,
            operation: r.single(1).unwrap(),
            held: true,
        },
        request,
    ];
    let mut r = host.step_with_ability_receipts(&commands).unwrap();
    assert_eq!(
        r.front_order(0),
        host.symbols().ability("Ability_RadioFoot")
    );
    assert_eq!(r.front_order(1), r.front_order(0));
    assert!(r.front_order(2).is_none());
    r.retain_prefix(1);
    assert!(r.front_order(1).is_none());
}

#[test]
fn a_stalled_installment_resumes_without_restarting_the_order() {
    for (side, voice) in [(0, "ceva"), (5, "csof"), (9, "cyur")] {
        let (mut host, cfg, mut feed) = scenario(side, 30, &[("Test_RadioPlant", 0, 12, 11, None)]);
        let entity = actor(&host, "Test_RadioPlant");
        let order = submit(&host, entity, "Ability_RadioFoot");
        let ability = host.symbols().ability("Ability_RadioFoot").unwrap();
        let manager = host.rules().abilities[ability.0 as usize]
            .queue_manager
            .unwrap();
        let lane = engine_sim::UiQueueRef::Entity { entity, manager };
        let (_, start) = dispatch(&mut host, &cfg, &mut feed, order);
        assert_eq!(start, [format!("{voice}066")]);
        for _ in 0..12 {
            assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
        }
        let stalled = host.sim().observe_production(LOCAL_HOUSE, lane).unwrap();
        assert!(stalled.orders[0].waiting_for_funds);
        let refill = money(&host, 100);
        let mut events = run(&mut host, &cfg, &mut feed, &[refill]);
        for _ in 0..14 {
            events.extend(run(&mut host, &cfg, &mut feed, &[]));
        }
        events.retain(|a| a.starts_with(voice));
        assert_eq!(events, [format!("{voice}062")]);
        assert!(
            host.sim()
                .observe_production(LOCAL_HOUSE, lane)
                .unwrap()
                .orders
                .is_empty()
        );
    }
}

#[test]
fn full_construction_lane_is_denied_and_the_first_blueprint_completes_once() {
    for (side, voice) in [(0, "ceva"), (5, "csof"), (9, "cyur")] {
        let (mut host, cfg, mut feed) = factory(side);
        let plan = submit(&host, actor(&host, "Test_RadioPlant"), "Ability_RadioPlan");
        let (_, start) = dispatch(&mut host, &cfg, &mut feed, plan.clone());
        assert_eq!(start, [format!("{voice}052")]);
        let prev = host.snapshot_for(LOCAL_HOUSE, None);
        let results = host
            .step_with_ability_receipts(std::slice::from_ref(&plan))
            .unwrap();
        assert_eq!(
            results.rejection(0),
            Some(CommandRejection::Production(
                ProductionDiagnosticKind::QueueFull
            ))
        );
        assert!(results.front_order(0).is_none());
        feed.production(&cfg, &host, &[plan], &results);
        let after = host.snapshot_for(LOCAL_HOUSE, Some(&prev));
        let replies = feed.triggers(&cfg, &host, &prev, &after, &after.transient_fx.cues, None);
        assert_eq!(replies.len(), 1);
        assert_eq!(
            cfg.sound(replies[0].sound).unwrap().asset,
            format!("{voice}047")
        );
        let mut ready = Vec::new();
        for _ in 0..15 {
            ready.extend(run(&mut host, &cfg, &mut feed, &[]));
        }
        ready.retain(|s| s.starts_with(voice));
        assert_eq!(ready, [format!("{voice}048")]);
    }
}

#[test]
fn service_and_power_voices_resolve_three_banks_and_require_known_tags() {
    let (host, cfg, _) = factory(9);
    for (tag, sample) in [
        ("Structure_ServiceStarted", "057"),
        ("Structure_ServicePaidInFull", "070"),
        ("Structure_ServiceOutOfFunds", "050"),
        ("Economy_BridgeRestored", "046"),
        ("Power_Disconnected", "060"),
        ("Power_Connected", "061"),
    ] {
        let event = AudioEvent::Notice(host.symbols().tag(tag).unwrap().0);
        for (side, prefix) in [(0, "ceva"), (5, "csof"), (9, "cyur")] {
            let prompt = cfg
                .trigger_for_side(event, None, Some(side), 1, 1, CENTER)
                .unwrap();
            assert_eq!(
                cfg.sound(prompt.sound).unwrap().asset,
                format!("{prefix}{sample}")
            );
        }
    }
    for key in [
        "TrainingTag",
        "IgnoreUnitLossTag",
        "PowerOffNotice",
        "PowerOnNotice",
        "PowerAlertCondition",
    ] {
        assert!(
            AudioConfig::compile_bound(
                "audio.ini",
                &format!("[Audio]\n{key}=UnknownClass\n"),
                host.symbols(),
                host.rules()
            )
            .is_err(),
            "{key}"
        );
    }
    for event in ["Training", "OnHold", "Canceled", "UnableToComply"] {
        assert!(
            AudioConfig::compile_bound(
                "audio.ini",
                &format!("[Sound:X]\nAsset=sample\nDuration=1\n[Event:{event}]\nSound=X\n"),
                host.symbols(),
                host.rules()
            )
            .is_err(),
            "{event}"
        );
    }
}

fn money(host: &SessionHost, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter: host.symbols().counter("Economy_Credits").unwrap(),
        delta,
    }
}

#[test]
fn low_cash_requires_an_industry_and_respects_the_reminder_interval() {
    for (side, voice) in [(0, "ceva050"), (5, "csof050"), (9, "cyur050")] {
        let (mut host, cfg, mut feed) = scenario(
            side,
            101,
            &[("GAPOWR", 0, 2, 4, None), ("GAPILE", 0, 8, 6, None)],
        );
        let mut adjust = |delta| {
            let change = money(&host, delta);
            run(&mut host, &cfg, &mut feed, &[change])
        };
        assert!(adjust(-1).is_empty());
        assert_eq!(adjust(-1), [voice]);
        assert!(adjust(1).is_empty());
        assert!(adjust(-1).is_empty());
    }
    let (mut host, cfg, mut feed) = factory(9);
    let debit = money(&host, -950);
    assert!(run(&mut host, &cfg, &mut feed, &[debit]).is_empty());
}

#[test]
fn local_switch_and_automatic_outage_have_distinct_voices() {
    let (mut host, cfg, mut feed) = scenario(
        9,
        1000,
        &[("GADEPT", 0, 8, 5, None), ("YACNST", 0, 14, 11, None)],
    );
    let switch = submit(&host, actor(&host, "GADEPT"), "Structure_TogglePower");
    assert!(low_power(&cfg, &host));
    assert_eq!(
        run(&mut host, &cfg, &mut feed, std::slice::from_ref(&switch)),
        ["cyur060"]
    );
    assert!(!low_power(&cfg, &host));
    assert_eq!(run(&mut host, &cfg, &mut feed, &[switch]), ["cyur061"]);
    assert!(low_power(&cfg, &host));
    let counter = host.symbols().counter("Power_Supply").unwrap();
    let supply = |delta| Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter,
        delta,
    };
    assert!(run(&mut host, &cfg, &mut feed, &[supply(100)]).is_empty());
    assert_eq!(
        run(&mut host, &cfg, &mut feed, &[supply(-100)]),
        ["cyur053"]
    );
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
    assert!(run(&mut host, &cfg, &mut feed, &[supply(100)]).is_empty());
    let offline = Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter: host.symbols().counter("Match_GridOutage").unwrap(),
        delta: 1,
    };
    assert_eq!(run(&mut host, &cfg, &mut feed, &[offline]), ["cyur053"]);
    assert!(low_power(&cfg, &host));
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
}

#[test]
fn shortage_waits_for_the_first_yard_and_rearms_only_after_recovery() {
    for (side, yard, voice, ticks) in [
        (0, "GACNST", "ceva053", 12),
        (5, "NACNST", "csof053", 13),
        (9, "YACNST", "cyur053", 16),
    ] {
        let (mut host, cfg, mut feed) = scenario(side, 1000, &[("GADEPT", 0, 8, 5, None)]);
        let counter = host.symbols().counter("Power_Supply").unwrap();
        let supply = |delta| Command::AddCounter {
            target: ScopeTarget::House(LOCAL_HOUSE),
            counter,
            delta,
        };
        assert!(run(&mut host, &cfg, &mut feed, &[supply(100)]).is_empty());
        assert!(run(&mut host, &cfg, &mut feed, &[supply(-100)]).is_empty());
        assert!(low_power(&cfg, &host));
        let build = spawn(&host, LOCAL_HOUSE, yard, 14, 11);
        assert_eq!(
            run(&mut host, &cfg, &mut feed, std::slice::from_ref(&build)),
            [voice]
        );
        let remove = Command::Despawn {
            entity: actor(&host, yard),
        };
        assert!(
            !run(&mut host, &cfg, &mut feed, &[remove])
                .iter()
                .any(|v| v == voice)
        );
        assert!(
            !run(&mut host, &cfg, &mut feed, &[build])
                .iter()
                .any(|v| v == voice)
        );
        assert!(run(&mut host, &cfg, &mut feed, &[supply(100)]).is_empty());
        assert_eq!(run(&mut host, &cfg, &mut feed, &[supply(-100)]), [voice]);
        let cue = cfg
            .trigger_for_side(AudioEvent::LowPower, None, Some(side), 1, 1, CENTER)
            .unwrap();
        let sound = cfg.sound(cue.sound).unwrap();
        assert_eq!((sound.duration, sound.cooldown), (ticks, 0));
    }
}

#[test]
fn physical_intake_plays_the_grinder_once_without_reporting_a_loss() {
    let (mut host, cfg, mut feed) = scenario(
        9,
        1000,
        &[("YAGRND", 0, 8, 5, None), ("E1", 0, 10, 10, None)],
    );
    let unit = actor(&host, "E1");
    let plant = actor(&host, "YAGRND");
    let order = submit(&host, unit, "Recycling_Enter");
    let mut heard = run(&mut host, &cfg, &mut feed, &[order]);
    let target = Command::SelectAbilityTarget {
        house: LOCAL_HOUSE,
        caster: unit.into(),
        cast: host.sim().cast_sessions(unit)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(plant),
    };
    heard.extend(run(&mut host, &cfg, &mut feed, &[target]));
    assert!(!heard.iter().any(|s| s == "bgrinda"));
    for _ in 0..130 {
        let was_alive = host.sim().is_alive(unit);
        let events = run(&mut host, &cfg, &mut feed, &[]);
        assert_eq!(
            events.iter().any(|s| s == "bgrinda"),
            was_alive && !host.sim().is_alive(unit)
        );
        heard.extend(events);
    }
    heard.retain(|s| s == "bgrinda" || s == "cyur064");
    assert_eq!(heard, ["bgrinda"]);
}

#[test]
fn service_arrival_and_final_paid_heal_are_separate_from_denial() {
    for (funds, expected) in [
        (0, &[][..]),
        (2, &["ceva057", "ceva050"]),
        (3, &["ceva057"]),
        (6, &["ceva057", "ceva070"]),
    ] {
        let (mut host, cfg, mut feed) = scenario(
            0,
            funds,
            &[("GADEPT", 0, 8, 5, None), ("HTNK", 0, 14, 6, Some(383))],
        );
        let guest = actor(&host, "HTNK");
        let pad = actor(&host, "GADEPT");
        let order = submit(&host, guest, "Ability_SeekService");
        let mut heard = run(&mut host, &cfg, &mut feed, &[order]);
        let target = Command::SelectAbilityTarget {
            house: LOCAL_HOUSE,
            caster: guest.into(),
            cast: host.sim().cast_sessions(guest)[0].id,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(pad),
        };
        heard.extend(run(&mut host, &cfg, &mut feed, &[target]));
        assert!(!heard.iter().any(|a| a.starts_with("ceva")));
        for _ in 0..210 {
            let events = run(&mut host, &cfg, &mut feed, &[]);
            if events.iter().any(|s| s == "ceva057") {
                assert_eq!(host.sim().health(guest), Some((391, 400)));
            }
            if events.iter().any(|s| s == "ceva070") {
                assert_eq!(host.sim().health(guest), Some((400, 400)));
            }
            heard.extend(events);
        }
        heard.retain(|s| s.starts_with("ceva"));
        assert_eq!(heard, expected, "funds {funds}");
        let slot = engine_map::CellCoord { x: 9, y: 6 };
        let account = ScopeTarget::House(LOCAL_HOUSE);
        let money = host.symbols().counter("Economy_Credits").unwrap();
        if funds < 6 {
            assert_eq!(host.sim().position(guest).unwrap().cell_floor(), slot);
            assert_eq!(host.sim().health(guest).unwrap().0, 383 + 8 * (funds / 2));
            assert_eq!(host.sim().counter(account, money), Some(funds % 2));
            let top_up = Command::AddCounter {
                target: account,
                counter: money,
                delta: 6 - funds,
            };
            let mut resumed = run(&mut host, &cfg, &mut feed, &[top_up]);
            for _ in 0..120 {
                resumed.extend(run(&mut host, &cfg, &mut feed, &[]));
            }
            resumed.retain(|s| s.starts_with("ceva"));
            assert_eq!(resumed, ["ceva057", "ceva070"], "funds {funds}");
        }
        assert_eq!(host.sim().counter(account, money), Some(0));
        assert_eq!(host.sim().health(guest), Some((400, 400)));
        assert_ne!(host.sim().position(guest).unwrap().cell_floor(), slot);
    }
}
