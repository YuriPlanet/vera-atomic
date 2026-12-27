// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_sim::HouseSetup;
use std::time::Instant;

const RIVAL: HouseId = HouseId(1);
const OUTSIDER: HouseId = HouseId(2);
fn world() -> (SessionHost, AudioConfig, AudioFeedback) {
    let (_, cfg, c) = tests::pack_audio();
    let map = StaticMap::from_cells(
        (0..40)
            .flat_map(|y| {
                (0..40).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: if x >= 24 { 3 } else { 0 },
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let houses = [9, 6, 0]
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .to_vec();
    let mut host = SessionHost::new(map, c, houses, vec![]).unwrap();
    host.enable_presentation();
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    (host, cfg, feed)
}

fn power(host: &SessionHost, house: HouseId, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(house),
        counter: host.symbols().counter("Power_Supply").unwrap(),
        delta,
    }
}

#[test]
fn destroyer_sonar_distinguishes_new_contacts_from_continuous_observation() {
    let (mut host, cfg, mut feed) = world();
    let style = style(&host);
    assert_eq!(style.detection_radius, 6);
    assert_eq!(style.detection_color, Some([0, 255, 255]));
    assert!(!cfg.has_audio_event(AudioEvent::Detected));
    let mut map = Minimap::new(&TerrainPacket::default());
    let mut tick = |host: &mut SessionHost,
                    commands: &[Command],
                    observer: HouseId,
                    online: bool,
                    detected: bool| {
        let _ = run(host, &cfg, &mut feed, commands);
        let frame = host.snapshot_for(observer, None);
        assert_eq!(frame.radar_enabled, online);
        let mut history = EventHistory::default();
        map.observe_events(frame.frame, &[], &frame, Some(&style));
        map.observe_signals(&mut history, host, &frame, &style);
        let first = history.cycle(Instant::now());
        assert_eq!(
            first.is_some(),
            detected,
            "frame {} at {first:?}",
            frame.frame
        );
    };
    let commands = [
        power(&host, LOCAL_HOUSE, 600),
        spawn(&host, LOCAL_HOUSE, "NAPSIS_OnMap", 4, 6),
        spawn(&host, RIVAL, "SUB", 32, 10),
    ];
    tick(&mut host, &commands, LOCAL_HOUSE, true, false);
    let detector = spawn(&host, LOCAL_HOUSE, "DEST", 26, 10);
    tick(
        &mut host,
        std::slice::from_ref(&detector),
        LOCAL_HOUSE,
        true,
        true,
    );
    tick(&mut host, &[], LOCAL_HOUSE, true, false);
    let ship = actor(&host, "DEST");
    tick(
        &mut host,
        &[Command::Despawn { entity: ship }],
        LOCAL_HOUSE,
        true,
        false,
    );
    tick(&mut host, &[detector], LOCAL_HOUSE, true, true);
    let loss = power(&host, LOCAL_HOUSE, -600);
    tick(&mut host, &[loss], LOCAL_HOUSE, false, false);
    tick(&mut host, &[], OUTSIDER, false, false);
}

#[test]
fn intelligence_voices_select_the_listener_and_the_actual_result() {
    let (host, cfg, _) = world();
    for (tag, expected) in [
        ("Economy_SiteAcquired", "072"),
        ("Economy_SiteLost", "072"),
        ("Specialist_Infiltrated", "073"),
        ("Specialist_ResearchCopied", "074"),
        ("Specialist_GridDisabled", "075"),
        ("Specialist_RadarDisabled", "089"),
        ("Specialist_ReserveSeized", "090"),
        ("Specialist_ResearchLost", "092"),
        ("Specialist_RadarSabotaged", "093"),
        ("Specialist_ReserveStolen", "094"),
        ("Specialist_GridSabotaged", "095"),
    ] {
        let event = AudioEvent::Notice(host.symbols().tag(tag).unwrap().0);
        for (side, stem) in [(0, "ceva"), (5, "csof"), (9, "cyur")] {
            let trigger = cfg
                .trigger_for_side(event, None, Some(side), 1, 0, CENTER)
                .unwrap();
            assert_eq!(
                cfg.sound(trigger.sound).unwrap().asset,
                format!("{stem}{expected}")
            );
        }
    }
}

fn request(host: &SessionHost, house: HouseId, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: host.symbols().ability(name).unwrap(),
    }
}

fn choose(host: &SessionHost, house: HouseId, caster: EntityId, target: AbilityTarget) -> Command {
    Command::SelectAbilityTarget {
        house,
        caster: caster.into(),
        target,
        cast: host.sim().cast_sessions(caster)[0].id,
        stage: 0,
        attempt: 0,
    }
}

fn site(host: &mut SessionHost, house: HouseId, name: &str, x: i32, y: i32) -> EntityId {
    if name == "CASLAB" {
        host.step(&[spawn(host, house, name, x, y)]).unwrap();
        return actor(host, name);
    }
    host.step(&[spawn(host, house, name, 2, 2)]).unwrap();
    let building = actor(host, name);
    host.step(&[request(host, house, building, "Ability_PlaceBuilding")])
        .unwrap();
    host.step(&[choose(
        host,
        house,
        building,
        AbilityTarget::Cell(CellCoord { x, y }),
    )])
    .unwrap();
    assert_eq!(
        host.sim().is_blueprint_pending(building),
        Some(false),
        "{name}"
    );
    building
}

fn commission(host: &mut SessionHost, house: HouseId) {
    host.step(&[power(host, house, 600), spawn(host, house, "SMCV", 11, 11)])
        .unwrap();
    host.step(&[request(host, house, actor(host, "SMCV"), "SMCV_Deploy")])
        .unwrap();
}

#[test]
fn submitted_entry_and_transfer_only_notify_the_two_participants_on_success() {
    use crate::window::controls::tactical::Feedback;
    for (name, agent, success, loss) in [
        ("NAPOWR", "SPY", "075", "095"),
        ("NAREFN", "SPY", "090", "094"),
        ("NARADR", "SPY", "089", "093"),
        ("NATECH", "SPY", "074", "092"),
        ("CASLAB", "ENGINEER", "137", "106"),
        ("GASPYSAT", "ENGINEER", "072", "072"),
    ] {
        for attacker in [RIVAL, LOCAL_HOUSE] {
            let (mut host, cfg, mut feed) = world();
            let style = style(&host);
            let victim = if attacker == RIVAL {
                LOCAL_HOUSE
            } else {
                RIVAL
            };
            commission(&mut host, victim);
            let target = site(&mut host, victim, name, 15, 10);
            // An engineer's sight is four cells. Both approaches must start in sight.
            let x = if agent == "SPY" { 20 } else { 18 };
            host.step(&[spawn(&host, attacker, agent, x, 10)]).unwrap();
            let entering = actor(&host, agent);
            let action = if agent == "SPY" {
                "Ability_Infiltrate"
            } else {
                "Engineer_Capture"
            };
            let start = request(&host, attacker, entering, action);
            let expected = format!(
                "cyur{}",
                if attacker == LOCAL_HOUSE {
                    success
                } else {
                    loss
                }
            );
            let heard = run(&mut host, &cfg, &mut feed, &[start]);
            assert!(!heard.contains(&expected));
            let select = choose(&host, attacker, entering, AbilityTarget::Entity(target));
            let mut resolved = false;
            for step in 0..260 {
                let heard = run(
                    &mut host,
                    &cfg,
                    &mut feed,
                    if step == 0 {
                        std::slice::from_ref(&select)
                    } else {
                        &[]
                    },
                );
                if host.sim().is_alive(entering) {
                    assert!(!heard.contains(&expected), "{name} during approach");
                    assert!(host.sim().notices(LOCAL_HOUSE).next().is_none());
                    continue;
                }
                assert_eq!(
                    heard.iter().filter(|x| **x == expected).count(),
                    1,
                    "{name} {attacker:?} {heard:?}"
                );
                assert!(host.sim().notices(OUTSIDER).next().is_none());
                for side in [LOCAL_HOUSE, RIVAL] {
                    assert!(host.sim().notices(side).any(|n| n.anchor == target
                        && n.template == host.symbols().template(name).unwrap()));
                }
                let mut ui = Feedback::default();
                let mut history = EventHistory::default();
                let now = Instant::now();
                let frame = host.snapshot_for(LOCAL_HOUSE, None);
                ui.observe_notices(&style, &mut history, &host, &frame, now);
                let entries: Vec<_> = crate::window::display::notices(&host, &frame).collect();
                assert!(
                    entries
                        .iter()
                        .any(|&(tag, template, _)| style.notice_message(tag, template).is_some())
                );
                let (_, _, point) = entries
                    .into_iter()
                    .find(|(tag, _, _)| style.locate_notices.contains_key(tag))
                    .unwrap();
                assert_eq!(
                    history.cycle(now),
                    Some(crate::window::display::project_point(point))
                );
                assert!(
                    crate::window::display::notices(&host, &host.snapshot_for(OUTSIDER, None))
                        .next()
                        .is_none()
                );
                assert!(!run(&mut host, &cfg, &mut feed, &[]).contains(&expected));
                resolved = true;
                break;
            }
            assert!(resolved, "{name} {agent} failed to arrive");
        }
    }
}

#[test]
fn nearby_collector_and_base_hits_share_a_frame_but_not_their_suppression_window() {
    use crate::window::display::{collect_events, project_point};
    use engine_render_proto::fx::Point;
    let (mut host, cfg, mut feed) = world();
    let style = style(&host);
    commission(&mut host, LOCAL_HOUSE);
    site(&mut host, LOCAL_HOUSE, "YAREFN", 15, 10);
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(&[]).unwrap();
    let after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let hit = |sequence, name: &str| {
        let template = host.symbols().template(name).unwrap().0;
        let victim = after
            .entities
            .iter()
            .find(|e| e.template_id == template)
            .unwrap();
        let position = Point {
            x: victim.x,
            y: victim.y,
            z: victim.z,
        };
        let pose = Pose {
            position,
            layer: Layer::Ground,
            surface_id: 0,
        };
        let cue = Cue {
            frame: after.frame,
            sequence,
            kind: CueKind::DamageApplied {
                entity: victim.handle,
                template,
                pose: Some(pose),
                hit: Hit {
                    alerts_owner: true,
                    alerts_ally: false,
                    warhead: None,
                    previous: 10,
                    current: 8,
                    maximum: 10,
                },
            },
        };
        (cue, project_point(position))
    };
    let (base, yard) = hit(0, "NACNST");
    let (mine, collector) = hit(1, "YAREFN");
    let cues = [base, mine];
    let mut history = EventHistory::default();
    let accepted = collect_events(
        &mut history,
        &before,
        &after,
        host.rules(),
        Some(&style),
        None,
        &cues,
    );
    assert_eq!(accepted.len(), 2);
    let now = Instant::now();
    assert_eq!(history.cycle(now), Some(collector));
    assert_eq!(history.cycle(now), Some(yard));
    assert!(
        collect_events(
            &mut history,
            &before,
            &after,
            host.rules(),
            Some(&style),
            None,
            &cues
        )
        .is_empty()
    );
    let voices = feed.triggers(&cfg, &host, &before, &after, &accepted, Some(&style));
    for sample in ["cyur054", "cyur037", "ubase"] {
        assert_eq!(
            voices
                .iter()
                .filter(|v| cfg.sound(v.sound).unwrap().asset == sample)
                .count(),
            1,
            "{sample}"
        );
    }
}

#[test]
fn aborted_or_blocked_ingress_never_announces_radar_loss() {
    for cancel in [true, false] {
        let (mut host, cfg, mut feed) = world();
        commission(&mut host, LOCAL_HOUSE);
        let radar = site(&mut host, LOCAL_HOUSE, "NARADR", 15, 10);
        site(&mut host, LOCAL_HOUSE, "GASPYSAT", 15, 15);
        for _ in 0..30 {
            host.step(&[]).unwrap();
        }
        host.step(&[spawn(&host, RIVAL, "SPY", 20, 10)]).unwrap();
        let spy = actor(&host, "SPY");
        host.step(&[request(&host, RIVAL, spy, "Ability_Infiltrate")])
            .unwrap();
        host.step(&[choose(&host, RIVAL, spy, AbilityTarget::Entity(radar))])
            .unwrap();
        if cancel {
            host.step(&[Command::Despawn { entity: spy }]).unwrap();
        }
        for _ in 0..260 {
            if !host.sim().is_alive(spy) {
                break;
            }
            let heard = run(&mut host, &cfg, &mut feed, &[]);
            assert!(!heard.iter().any(|s| s == "cyur093"));
        }
        assert!(!host.sim().is_alive(spy));
        let location = host.symbols().tag("Specialist_IntrusionLocated").unwrap();
        for side in [LOCAL_HOUSE, RIVAL] {
            let notices: Vec<_> = host.sim().notices(side).map(|n| n.tag).collect();
            assert_eq!(notices, if cancel { vec![] } else { vec![location] });
        }
    }
}
