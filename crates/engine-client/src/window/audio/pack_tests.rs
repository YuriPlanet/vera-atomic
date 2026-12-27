// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::observed_tests::{run, submit};
use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_sim::{AbilityTarget, HouseId, HouseSetup, Position};

pub(super) fn session() -> (SessionHost, AudioConfig, AudioFeedback) {
    with_overlay(None)
}

fn with_overlay(
    overlay: Option<engine_schema::IniLayer<'_>>,
) -> (SessionHost, AudioConfig, AudioFeedback) {
    with_allies(overlay, &[])
}

pub(super) fn flat_map() -> StaticMap {
    StaticMap::from_cells(
        (0..32)
            .flat_map(|x| {
                (0..32).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

pub(super) fn with_allies(
    overlay: Option<engine_schema::IniLayer<'_>>,
    extra: &[HouseSetup],
) -> (SessionHost, AudioConfig, AudioFeedback) {
    let (_, cfg, c) = tests::pack_audio_with(overlay);
    let map = flat_map();
    let setup = [
        ("BRUTE", 0, 2, 2),
        ("HTNK", 1, 5, 2),
        ("E2", 1, 5, 3),
        ("GGI", 0, 2, 11),
        ("SENGINEER", 0, 13, 19),
        ("CASLAB", 1, 15, 19),
        ("BFRT", 0, 24, 25),
        ("E1", 0, 23, 25),
    ]
    .map(|(name, owner, x, y)| {
        let coord = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
        Command::Spawn {
            template: c.symbols.template(name).unwrap(),
            house: HouseId(owner),
            position: Position {
                x: coord(x),
                y: coord(y),
            },
        }
    });
    let mut host = SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 9,
                alliance: 0,
            },
            HouseSetup {
                side: 6,
                alliance: 1,
            },
        ]
        .into_iter()
        .chain(extra.iter().copied())
        .collect(),
        setup.into(),
    )
    .unwrap();
    host.enable_presentation();
    let mut feedback = AudioFeedback::default();
    feedback.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    (host, cfg, feedback)
}

pub(super) fn actor(host: &SessionHost, name: &str) -> EntityId {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .unwrap()
}

#[test]
fn pack_attack_voice_uses_the_accepted_weapon_before_contact_and_deploy_uses_the_old_caster() {
    let (mut host, cfg, mut feed) = session();
    let brute = actor(&host, "BRUTE");
    for (victim, weapon, voice) in [("HTNK", "Smash", "ibrucra"), ("E2", "Punch", "ibruata")] {
        let cmd = Command::Attack {
            house: LOCAL_HOUSE,
            entities: vec![brute],
            target: actor(&host, victim),
        };
        feed.submitted(&host, &host.snapshot_for(LOCAL_HOUSE, None), &cmd, None);
        let heard = run(&mut host, &cfg, &mut feed, &[cmd]);
        assert_eq!(
            host.sim().ordered_weapon(LOCAL_HOUSE, brute),
            host.symbols().ability(weapon)
        );
        assert!(host.sim().ordered_weapon(HouseId(1), brute).is_none());
        assert!(heard.iter().any(|name| name == voice), "{victim} {heard:?}");
    }
    for (actor_name, action, asset) in [
        ("GGI", "GGI_Deploy", "iggidepa"),
        ("GGI_FormDeployed", "GGI_Undeploy", "igidepa"),
    ] {
        let before = host.snapshot_for(LOCAL_HOUSE, None);
        let order = submit(&host, actor(&host, actor_name), action);
        let heard = run(&mut host, &cfg, &mut feed, &[order]);
        assert!(heard.iter().any(|name| name == "iggidea"), "{heard:?}");
        let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
        let fx = cfg.triggers(&after.transient_fx.cues);
        assert_eq!(
            fx.iter()
                .filter(|t| cfg.sound(t.sound).unwrap().asset == asset)
                .count(),
            1,
            "{action}"
        );
        assert!(
            !cfg.triggers(&host.snapshot_for(LOCAL_HOUSE, None).transient_fx.cues)
                .iter()
                .any(|t| cfg.sound(t.sound).unwrap().asset == asset)
        );
    }
}

#[test]
fn pack_deployed_field_reports_every_real_discharge_once_and_stops_on_release() {
    let (mut host, cfg, mut feed) = session();
    let center = SimFixed::from_bits((23_i64 << 32) + (1 << 31));
    let initial = Command::Spawn {
        house: LOCAL_HOUSE,
        template: host.symbols().template("DESO").unwrap(),
        position: Position {
            x: center,
            y: SimFixed::from_bits((12_i64 << 32) + (1 << 31)),
        },
    };
    host.step(&[initial]).unwrap();
    let signal = host.symbols().tag("Radiation_RadEruptionWeapon").unwrap();
    let mut fired = Vec::new();
    let mut previous = host.snapshot_for(LOCAL_HOUSE, None);
    for tick in 0..920 {
        let order = match tick {
            0 => Some(submit(&host, actor(&host, "DESO"), "DESO_Deploy")),
            865 => Some(submit(
                &host,
                actor(&host, "DESO_FormDeployed"),
                "DESO_Undeploy",
            )),
            // Already inside an active site. The second transformation itself must be silent.
            870 => Some(submit(&host, actor(&host, "DESO"), "DESO_Deploy")),
            906 => Some(submit(
                &host,
                actor(&host, "DESO_FormDeployed"),
                "DESO_Undeploy",
            )),
            _ => None,
        };
        host.step(order.as_slice()).unwrap();
        let emitted = host.sim().notices(LOCAL_HOUSE).any(|n| n.tag == signal);
        if emitted {
            fired.push(tick)
        }
        if !emitted && tick % 60 != 0 && order.is_none() {
            continue;
        }
        let current = host.snapshot_for(LOCAL_HOUSE, Some(&previous));
        let cues = &current.transient_fx.cues;
        let count = |voices: Vec<AudioTrigger>| {
            voices
                .into_iter()
                .filter(|t| cfg.sound(t.sound).unwrap().asset == "idesat2a")
                .count()
        };
        // The transform cue and the release notice can share a frame.
        assert_eq!(count(cfg.triggers(cues)), 0);
        assert_eq!(
            count(feed.triggers(&cfg, &host, &previous, &current, cues, None)),
            usize::from(emitted),
            "tick {tick}"
        );
        assert_eq!(
            count(feed.triggers(&cfg, &host, &previous, &current, cues, None)),
            0
        );
        previous = current;
    }
    assert_eq!(fired, [0, 360, 840]);
}

#[test]
fn pack_secret_lab_announces_actual_capture_once_in_the_new_owners_voice() {
    let (mut host, cfg, mut feed) = session();
    let engineer = actor(&host, "SENGINEER");
    let lab = actor(&host, "CASLAB");
    let capture = submit(&host, engineer, "Engineer_Capture");
    let notice = "cyur137";
    let heard = run(&mut host, &cfg, &mut feed, &[capture]);
    assert!(
        !heard
            .iter()
            .any(|sound| sound == notice || sound == "iensata")
    );
    let cast = host.sim().cast_sessions(engineer).first().unwrap().id;
    let target = Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: LOCAL_HOUSE,
        caster: engineer.into(),
        cast,
        target: AbilityTarget::Entity(lab),
    };
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    feed.submitted(&host, &before, &target, None);
    assert!(feed.order.is_none(), "the target has not been selected yet");
    host.step(std::slice::from_ref(&target)).unwrap();
    feed.submitted(&host, &before, &target, None);
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let heard = feed.triggers(&cfg, &host, &before, &after, &after.transient_fx.cues, None);
    assert_eq!(
        heard
            .iter()
            .filter(|t| cfg.sound(t.sound).unwrap().asset == "iensata")
            .count(),
        1
    );
    assert_eq!(host.sim().owner(lab), Some(HouseId(1)));
    assert!(
        !heard
            .iter()
            .any(|t| cfg.sound(t.sound).unwrap().asset == notice)
    );
    for _ in 0..250 {
        let acquired_before = host.sim().owner(lab) == Some(LOCAL_HOUSE);
        let heard = run(&mut host, &cfg, &mut feed, &[]);
        assert!(!heard.iter().any(|name| name == "iensata"));
        let acquired = host.sim().owner(lab) == Some(LOCAL_HOUSE);
        assert_eq!(
            heard.iter().filter(|name| *name == notice).count(),
            usize::from(acquired && !acquired_before),
            "{heard:?}"
        );
        if acquired_before {
            assert!(acquired);
            return;
        }
    }
    panic!("the engineer never acquired the lab");
}

#[test]
fn pack_order_and_capture_bindings_use_the_actual_template() {
    let (host, cfg, _) = session();
    let voice = |event, name| {
        let template = host.symbols().template(name).unwrap();
        let t = cfg
            .trigger_ui(event, Some(template.0), 1, 1, CENTER)
            .unwrap();
        cfg.sound(t.sound).unwrap().asset.as_str()
    };
    for action in [
        "Engineer_Capture",
        "Engineer_Repair",
        "Engineer_RestoreBridge",
    ] {
        let event = AudioEvent::Order(host.symbols().ability(action).unwrap().0);
        for (actor, expected) in [
            ("ENGINEER", "ienaata"),
            ("SENGINEER", "iensata"),
            ("YENGINEER", "ienyata"),
        ] {
            assert_eq!(voice(event, actor), expected);
        }
        assert!(
            cfg.event_binding(event, Some(host.symbols().template("E2").unwrap().0))
                .is_none()
        );
    }
    for (name, expected) in [
        ("CAPOWR", "ceva105"),
        ("CAHOSP", "ceva134"),
        ("CATHOSP", "ceva134"),
        ("CAMACH", "ceva135"),
        ("CAAIRP", "ceva136"),
        ("CASLAB", "ceva137"),
        ("CAOILD", "ceva138"),
        ("CAOUTP", "ceva139"),
    ] {
        let event = AudioEvent::Notice(host.symbols().tag("Economy_SiteAcquired").unwrap().0);
        assert_eq!(voice(event, name), expected);
        let loss = AudioEvent::Notice(host.symbols().tag("Economy_SiteLost").unwrap().0);
        assert_eq!(voice(loss, name), "ceva106");
    }
}

#[test]
fn pack_creation_and_secondary_reports_keep_the_standard_samples() {
    use engine_render_proto::{Layer, fx::Pose};
    let (_, cfg, compiled) = tests::pack_audio();
    let pose = Pose {
        layer: Layer::Ground,
        surface_id: 0,
        position: Point {
            x: 1 << 32,
            y: 3 << 32,
            z: 0,
        },
    };
    for (name, expected) in [
        ("SPY", "ispyatc"),
        ("GHOST", "iseasea"),
        ("TANY", "itapcra"),
        ("CCOMAND", "iseasec"),
        ("BORIS", "iborcra"),
        ("YURIPR", "iyupcrd"),
        ("DTRUCK", "vdemsea"),
        ("DISK", "vflomoe"),
        ("ZEP", "vkirsea"),
    ] {
        let production = Cue {
            sequence: 5,
            frame: 13,
            kind: CueKind::UnitProduced {
                template: compiled.symbols.template(name).unwrap().0,
                entity: Handle(11),
                factory: Handle(5),
                pose,
            },
        };
        let heard = cfg.triggers(&[production]);
        let [single] = heard.as_slice() else {
            panic!("{name}: {heard:?}")
        };
        assert_eq!(single.position, pose.position);
        assert_eq!(cfg.sound(single.sound).unwrap().asset, expected, "{name}");
    }
    for (name, sample) in [
        ("Smash", "ibrucra"),
        ("Ability_MarkSite", "iboraib"),
        ("Ability_MarkSiteElite", "iboraib"),
        ("Ability_LeechSite", "vflosta"),
        ("MagneShake", "vmagatc"),
        ("Ability_CruiseMissile", "vbooa1a"),
        ("Ability_CruiseMissileElite", "vbooa1a"),
        ("160mm", "vchoa2a"),
        ("160mmE", "vchoa2a"),
        ("Ability_UnpackHub", "vslahae"),
        ("Ability_PackHub", "vslamob"),
    ] {
        let event = AudioEvent::Order(compiled.symbols.ability(name).unwrap().0);
        let t = cfg.trigger_ui(event, None, 0, 0, CENTER).unwrap();
        assert_eq!(cfg.sound(t.sound).unwrap().asset, sample, "{name}");
    }
}

#[test]
fn pack_vehicle_audio_follows_real_seats_on_enter_and_leave() {
    let (mut host, cfg, mut feed) = session();
    let carrier = actor(&host, "BFRT");
    let unit = actor(&host, "E1");
    for name in ["FV", "BFRT", "HTK", "LCRF", "SAPC", "YHVR", "SHAD"] {
        let template = host.symbols().template(name).unwrap().0;
        for (event, sample) in [
            (AudioEvent::PassengerEntered, "genter1a"),
            (AudioEvent::PassengerExited, "gexit1a"),
        ] {
            let t = cfg.trigger_ui(event, Some(template), 0, 0, CENTER).unwrap();
            assert_eq!(
                cfg.sound(t.sound).unwrap().asset,
                if name == "FV" { "vifvtran" } else { sample }
            );
        }
    }
    let embark = submit(&host, unit, "Ability_EmbarkCarrier");
    let first = run(&mut host, &cfg, &mut feed, &[embark]);
    assert!(!first.iter().any(|s| s == "genter1a"));
    let target = Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: LOCAL_HOUSE,
        caster: unit.into(),
        cast: host.sim().cast_sessions(unit)[0].id,
        target: AbilityTarget::Entity(carrier),
    };
    let exit = submit(&host, carrier, "Ability_ExitCarrier");
    for (order, count, sample) in [(target, 1, "genter1a"), (exit, 0, "gexit1a")] {
        let mut next = Some(order);
        let mut heard = vec![];
        for _ in 0..6 {
            let before = host.sim().container_templates(carrier).count();
            let responses = run(&mut host, &cfg, &mut feed, next.take().as_slice());
            let after = host.sim().container_templates(carrier).count();
            assert_eq!(
                responses.iter().any(|v| v == sample),
                before != after,
                "{responses:?}"
            );
            heard.extend(
                responses
                    .into_iter()
                    .filter(|v| matches!(v.as_str(), "genter1a" | "gexit1a")),
            );
        }
        assert_eq!(host.sim().container_templates(carrier).count(), count);
        assert_eq!(heard, [sample]);
    }
}

#[test]
fn pack_hostile_hits_authorize_only_the_victims_radio_and_friendly_fire_does_not() {
    let (mut host, cfg, mut feed) = session();
    let tank = actor(&host, "HTNK");
    for (name, owner, alert) in [("BRUTE", 0, true), ("E2", 1, false)] {
        let victim = actor(&host, name);
        let owner = HouseId(owner);
        let mut fire = Some(Command::ForceAttack {
            house: HouseId(1),
            entities: vec![tank],
            target: AbilityTarget::Entity(victim),
        });
        let mut before = host.snapshot_for(owner, None);
        let mut tested = false;
        for _ in 0..140 {
            host.step(fire.take().as_slice()).unwrap();
            let after = host.snapshot_for(owner, Some(&before));
            let is_hit = |cue: &Cue| matches!(cue.kind,CueKind::DamageApplied {entity,..} if entity==Handle(victim.to_wire()));
            if let Some(&hit) = after.transient_fx.cues.iter().find(|c| is_hit(c)) {
                let CueKind::DamageApplied { hit: details, .. } = hit.kind else {
                    unreachable!()
                };
                assert_eq!(details.alerts_owner, alert);
                let other = host.snapshot_for(HouseId(1 - owner.0), None);
                assert!(
                    !other.transient_fx.cues.iter().filter(|c| is_hit(c)).any(
                        |c| matches!(c.kind,CueKind::DamageApplied{hit,..} if hit.alerts_owner)
                    )
                );
                let heard = feed.triggers(&cfg, &host, &before, &after, &[hit], None);
                assert_eq!(
                    heard
                        .iter()
                        .any(|t| cfg.sound(t.sound).unwrap().asset == "ibrufea"
                            && t.sequence == spatial::GLOBAL_PROMPT),
                    alert
                );
                tested = true;
                break;
            }
            before = after;
        }
        assert!(tested, "{name} was never hit");
    }
}

#[test]
fn pack_charge_reports_only_on_the_start_and_alerts_fall_back_to_attack() {
    use engine_render_proto::{
        Layer,
        fx::{ChargePhase, Hit, Pose},
    };
    let (mut host, cfg, mut feed) = session();
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(&[]).unwrap();
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let pose = Pose {
        position: CENTER,
        layer: Layer::Air,
        surface_id: 0,
    };
    let make = |kind| Cue {
        frame: after.frame,
        sequence: 0,
        kind,
    };
    for phase in [
        ChargePhase::Started,
        ChargePhase::Ready,
        ChargePhase::Interrupted,
    ] {
        let charge = make(CueKind::Charge {
            source: Handle(1),
            source_template: host.symbols().template("DISK").unwrap().0,
            source_pose: pose,
            ability: host.symbols().ability("DiskLaser").unwrap().0,
            phase,
        });
        let fired = cfg.triggers(&[charge]);
        assert_eq!(fired.len(), usize::from(phase == ChargePhase::Started));
        if let Some(t) = fired.first() {
            assert_eq!(cfg.sound(t.sound).unwrap().asset, "vfloat1a");
        }
    }
    let hit = make(CueKind::DamageApplied {
        entity: Handle(1),
        template: host.symbols().template("HTNK").unwrap().0,
        pose: Some(pose),
        hit: Hit {
            alerts_owner: true,
            alerts_ally: false,
            warhead: None,
            previous: 100,
            current: 80,
            maximum: 100,
        },
    });
    let heard = feed.triggers(&cfg, &host, &before, &after, &[hit], None);
    assert!(
        heard
            .iter()
            .any(|t| cfg.sound(t.sound).unwrap().asset == "vgrsata"
                && t.sequence == spatial::GLOBAL_PROMPT)
    );
}

#[test]
fn pack_motion_acknowledgements_distinguish_attack_move_harvesting_and_return() {
    let (host, cfg, mut feed) = session();
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    let order = Command::AttackMove {
        house: LOCAL_HOUSE,
        entities: vec![actor(&host, "BRUTE")],
        target: CellCoord { x: 13, y: 8 },
        append: false,
    };
    feed.submitted(&host, &before, &order, Some(CommandRejection::NoAdmission));
    assert!(feed.order.is_none());
    feed.submitted(&host, &before, &order, None);
    assert_eq!(feed.order.unwrap().event, AudioEvent::Move);
    let sample = |name, event| {
        let id = host.symbols().template(name).unwrap();
        let t = cfg.trigger_ui(event, Some(id.0), 1, 1, CENTER).unwrap();
        cfg.sound(t.sound).unwrap().asset.as_str()
    };
    assert_eq!(sample("CMIN", AudioEvent::Gather), "vchrhaa");
    assert_eq!(sample("CMIN", AudioEvent::Deliver), "vchrgoa");
    assert_eq!(
        sample("HARV", AudioEvent::Deliver),
        sample("HARV", AudioEvent::Move)
    );
}

#[test]
fn receipts_isolate_owner_feedback_from_same_frame_requests_and_installments() {
    use engine_sim::ProductionDiagnosticKind as Failure;
    const INI: &str = include_str!("../../../scenarios/skirmish-pack/testing/order-echo.ini");
    for payer in [LOCAL_HOUSE, HouseId(1)] {
        let (mut host, _, mut feed) = with_overlay(Some(engine_schema::IniLayer {
            name: "order-echo.ini",
            text: INI,
        }));
        let template = host.symbols().template("Test_EchoFactory").unwrap();
        let spawn = |house, x: i32| Command::Spawn {
            house,
            template,
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((6 << 32) + (1 << 31)),
            },
        };
        let counter = host.symbols().counter("Economy_Credits").unwrap();
        let deposit = |house, delta| Command::AddCounter {
            target: ScopeTarget::House(house),
            counter,
            delta,
        };
        host.step(&[
            spawn(LOCAL_HOUSE, 10),
            spawn(payer, 16),
            deposit(LOCAL_HOUSE, 400),
            deposit(payer, 400),
        ])
        .unwrap();
        let ids = host
            .sim()
            .entities()
            .filter(|&id| host.sim().template(id) == Some(template))
            .collect::<Vec<_>>();
        let [local, other] = ids[..] else {
            panic!("missing factory")
        };
        let mut parallel = submit(&host, other, "Ability_EchoInstallments");
        if let Command::RequestAbility { house, .. } = &mut parallel {
            *house = payer;
        }
        let local_order = submit(&host, local, "Ability_EchoPrepay");
        let receipts = host
            .step_with_ability_receipts(&[local_order.clone(), parallel])
            .unwrap();
        let operation = receipts.single(0).unwrap();
        receipts.single(1).unwrap();
        let before = host.snapshot_for(LOCAL_HOUSE, None);
        let stop = Command::SetOperationHold {
            house: LOCAL_HOUSE,
            operation,
            held: true,
        };
        let point = Command::SetRallyPoint {
            house: LOCAL_HOUSE,
            factories: vec![local],
            target: CellCoord { x: 9, y: 7 },
        };
        let poor = deposit(payer, -1000);
        let mut commands = vec![stop, point, local_order.clone(), poor];
        let mut result = host.step_with_ability_receipts(&commands).unwrap();
        assert_eq!(result.rejection(0), None);
        assert_eq!(result.rejection(1), None);
        assert_eq!(
            result.rejection(2),
            Some(CommandRejection::Production(Failure::QueueFull))
        );
        assert!(
            host.sim()
                .production_diagnostics()
                .iter()
                .any(|d| d.kind == Failure::InsufficientFunds)
        );
        feed.submitted(&host, &before, &local_order, result.rejection(2));
        assert!(feed.eva.is_none());
        result.retain_prefix(2);
        assert_eq!(result.rejection(2), None);
        commands.clear();
        commands.extend([
            Command::CancelOperation {
                house: LOCAL_HOUSE,
                operation,
            },
            deposit(LOCAL_HOUSE, -1000),
            local_order.clone(),
        ]);
        let result = host.step_with_ability_receipts(&commands).unwrap();
        assert_eq!(result.rejection(0), None);
        assert!(
            host.sim()
                .observe_production_operation(LOCAL_HOUSE, operation)
                .is_none()
        );
        assert_eq!(
            result.rejection(2),
            Some(CommandRejection::Production(Failure::InsufficientFunds))
        );
        feed.submitted(&host, &before, &local_order, result.rejection(2));
        assert_eq!(feed.eva.unwrap().event, AudioEvent::Funds);
    }
}
