// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{HouseId, HouseSetup, Position};

const RULES: &str = r#"[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Tag:Hidden]
[Tag:Detector]
[Tag:Rank]
[Counter:Stock]
Scope=House
Min=-5
Max=5
Initial=0
[Counter:Private]
Scope=Entity
Min=0
Max=5
Initial=0
[Entity:Scout]
Vision.Radius=4
Abilities=Promote,Sell,Finish,Conditional
[Condition:HasRank]
Op=Cond_HasTag(Self,Rank)
[Ability:Conditional]
TriggerMode=Active
StartCondition=HasRank
Effects=Eff_SetTag(Self,Rank,false)
[Ability:Promote]
TriggerMode=Active
Effects=Eff_SetTag(Self,Rank,true)
[Ability:Sell]
TriggerMode=Active
Effects=Eff_DestroyEntity(Self)
[Ability:Finish]
TriggerMode=Active
Effects=Eff_DefeatHouse(OwnerHouse)
[Entity:Enemy]
Tags=Hidden
Visibility.HiddenTag=Hidden
Visibility.DetectorTag=Detector
[Entity:Sensor]
Tags=Detector
Visibility.DetectorArea=Detection
[SearchArea:Detection]
Radius=8
"#;
const BINDINGS: &str = r#"[Event:TagEntered:Rank]
Sound=Upgrade
[Event:RemovedBy:Sell]
Sound=Sale
Side.9=Special
[Event:Detected]
Sound=Detected
[Event:UnitLost]
Sound=Loss
[Event:Defeat]
Sound=LostMatch
"#;

fn fixture() -> (SessionHost, AudioConfig, EntityId, Command) {
    fixture_capture(true)
}

fn fixture_capture(observe: bool) -> (SessionHost, AudioConfig, EntityId, Command) {
    let c = compile_ini("scene.ini", RULES).unwrap();
    let sounds = [
        "Upgrade",
        "Sale",
        "Special",
        "Detected",
        "Loss",
        "LostMatch",
    ]
    .map(|name| format!("[Sound:{name}]\nAsset={name}\nChannel=EVA\nDuration=1\n"))
    .join("");
    let config = AudioConfig::compile("audio.ini", &(sounds + BINDINGS), &c.symbols).unwrap();
    let map = StaticMap::from_cells(
        (0..10)
            .flat_map(|x| {
                (0..3).map(move |y| {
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
    .unwrap();
    let spawn = |name: &str, house, x: i32| {
        let coord = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
        Command::Spawn {
            template: c.symbols.template(name).unwrap(),
            house: HouseId(house),
            position: Position {
                x: coord(x),
                y: coord(1),
            },
        }
    };
    let setup = vec![spawn("Scout", 0, 1), spawn("Enemy", 1, 2)];
    let reveal = spawn("Sensor", 0, 3);
    let mut host = SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 9,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        setup,
    )
    .unwrap();
    if observe {
        host.enable_presentation();
    }
    let prev = host.snapshot_for(LOCAL_HOUSE, None);
    assert_eq!(prev.entities.len(), 1);
    let id = EntityId::from_wire(prev.entities[0].handle.0).unwrap();
    (host, config, id, reveal)
}
pub(super) fn run(
    host: &mut SessionHost,
    config: &AudioConfig,
    feedback: &mut AudioFeedback,
    cmds: &[Command],
) -> Vec<String> {
    let prev = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(cmds).unwrap();
    let next = host.snapshot_for(LOCAL_HOUSE, Some(&prev));
    feedback
        .triggers(config, host, &prev, &next, &next.transient_fx.cues, None)
        .into_iter()
        .map(|t| config.sound(t.sound).unwrap().asset.clone())
        .collect()
}

pub(super) fn submit(host: &SessionHost, caster: EntityId, action: &str) -> Command {
    Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster: caster.into(),
        ability: host.symbols().ability(action).unwrap(),
    }
}

#[test]
fn real_owner_edges_do_not_replay_on_attach_and_sale_excludes_loss() {
    let (mut host, cfg, id, _) = fixture();
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    let promote = submit(&host, id, "Promote");
    assert_eq!(run(&mut host, &cfg, &mut feed, &[promote]), ["Upgrade"]);
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
    feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
    // The world cue is authorized only while its last cell remains visible.
    let watch = Command::Spawn {
        house: LOCAL_HOUSE,
        template: host.symbols().template("Scout").unwrap(),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    assert!(run(&mut host, &cfg, &mut feed, &[watch]).is_empty());
    let sell = submit(&host, id, "Sell");
    assert_eq!(run(&mut host, &cfg, &mut feed, &[sell]), ["Special"]);
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
}

#[test]
fn hidden_removal_does_not_bypass_the_fog_filter() {
    let (mut host, cfg, id, _) = fixture();
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    let sell = submit(&host, id, "Sell");
    assert!(run(&mut host, &cfg, &mut feed, &[sell]).is_empty());
}

#[test]
fn detection_requires_a_real_observer_grant_and_outcome_is_an_edge() {
    let (mut host, cfg, id, reveal) = fixture();
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
    assert_eq!(run(&mut host, &cfg, &mut feed, &[reveal]), ["Detected"]);
    assert!(run(&mut host, &cfg, &mut feed, &[]).is_empty());
    let mut fresh = AudioFeedback::default();
    fresh.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    assert!(run(&mut host, &cfg, &mut fresh, &[]).is_empty());
    let defeat = submit(&host, id, "Finish");
    assert_eq!(run(&mut host, &cfg, &mut fresh, &[defeat]), ["LostMatch"]);
    assert!(run(&mut host, &cfg, &mut fresh, &[]).is_empty());
}

#[test]
fn local_tag_sound_uses_its_world_position_and_skips_borrowed_colors() {
    use engine_render_proto::Identity;
    let (mut host, _, id, _) = fixture();
    let source = "[Sound:Change]\nAsset=Change\nDuration=1\nChannel=Effect\n[Event:TagEntered:Rank]\nSound=Change";
    let cfg = AudioConfig::compile("audio.ini", source, host.symbols()).unwrap();
    let mut feed = AudioFeedback::default();
    let mut before = host.snapshot_for(LOCAL_HOUSE, None);
    feed.prime_initial(&cfg, &before, &host);
    host.step(&[submit(&host, id, "Promote")]).unwrap();
    let mut after = host.snapshot_for(LOCAL_HOUSE, Some(&before));
    let triggers = feed.triggers(&cfg, &host, &before, &after, &[], None);
    assert_eq!(triggers.len(), 1);
    let entity = after.entities[0];
    assert_eq!(
        triggers[0].position,
        Point {
            x: entity.x,
            y: entity.y,
            z: entity.z
        }
    );
    assert_ne!(triggers[0].sequence, spatial::GLOBAL_PROMPT);
    assert_ne!(triggers[0].sequence, spatial::UNIT_PROMPT);
    for frame in [&mut before, &mut after] {
        frame.entities[0].identity = Identity::Appearance {
            house: Some(LOCAL_HOUSE.0),
            manual_attack: true,
        };
        assert!(owned(frame, frame.entities[0].handle).is_none());
        let edges = feed.tag_edges.observe(
            LOCAL_HOUSE.0,
            frame,
            &cfg,
            |_| panic!("masked"),
            |_, _| panic!("masked"),
            |_| panic!("masked"),
        );
        assert!(edges.is_empty());
    }
    let side = format!("{source}\nSide.0=Change");
    assert!(AudioConfig::compile("audio.ini", &side, host.symbols()).is_err());
}

#[test]
fn observed_eva_requires_typed_bindings_and_bounded_tag_count() {
    let c = compile_ini("rules", RULES).unwrap();
    for (name, channel) in [
        ("RemovedBy:Rank", "EVA"),
        ("TagEntered:Sell", "EVA"),
        ("TagEntered:Rank", "Music"),
        ("RemovedBy:Sell", "Effect"),
        ("Detected", "Music"),
        ("Victory", "Effect"),
        ("Defeat", "Effect"),
    ] {
        let text = format!(
            "[Sound:Notice]\nAsset=a\nChannel={channel}\nDuration=1\n[Event:{name}]\nSound=Notice"
        );
        assert!(
            AudioConfig::compile("audio.ini", &text, &c.symbols).is_err(),
            "{name} {channel}"
        );
    }
    let tags = (0..65)
        .map(|n| format!("[Tag:Mark{n}]\n"))
        .collect::<String>();
    let c = compile_ini("tags", &tags).unwrap();
    for count in [64, 65] {
        let events = (0..count)
            .map(|n| format!("[Event:TagEntered:Mark{n}]\nSound=Notice\n"))
            .collect::<String>();
        let text = format!("[Sound:Notice]\nAsset=a\nChannel=EVA\nDuration=1\n{events}");
        assert_eq!(
            AudioConfig::compile("audio.ini", &text, &c.symbols).is_ok(),
            count == 64
        );
    }
}

#[test]
fn passenger_sounds_follow_observed_load_edges_only() {
    let (host, _, _, _) = fixture();
    let sound = "[Sound:Latch]\nAsset=seat\nDuration=8\nChannel=Effect\n";
    let enter = "[Event:PassengerEntered:Scout]\nSound=Latch\n";
    let exit = "[Event:PassengerExited:Scout]\nSound=Latch\n";
    let cfg = AudioConfig::compile(
        "audio.ini",
        &format!("{sound}{enter}{exit}"),
        host.symbols(),
    )
    .unwrap();
    for bad in [
        format!("{sound}[Event:PassengerEntered]\nSound=Latch"),
        format!("{sound}[Event:PassengerExited:Unknown]\nSound=Latch"),
        format!("{}{exit}", sound.replace("Effect", "EVA")),
    ] {
        assert!(AudioConfig::compile("audio.ini", &bad, host.symbols()).is_err());
    }
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let mut edges = TagEdges::default();
    let mut check =
        |frame: &RenderFramePacket, count: Option<usize>, expected: Option<AudioEvent>| {
            let events = edges.observe(
                LOCAL_HOUSE.0,
                frame,
                &cfg,
                |_| false,
                |_, _| false,
                |_| Some(count.expect("unauthorized carrier")),
            );
            assert_eq!(
                events.iter().map(|e| e.event).collect::<Vec<_>>(),
                expected.into_iter().collect::<Vec<_>>()
            );
            let sounds = tag_edges::audio_triggers(frame.frame, &events, &cfg, None);
            assert_eq!(sounds.len(), events.len());
            if let Some(trigger) = sounds.first() {
                assert_eq!(trigger.position, events[0].position);
                assert_eq!(trigger.sound, 0);
            }
        };
    let scout = frame.entities[0];
    check(&frame, Some(1), None);
    frame.frame += 1;
    check(&frame, Some(0), Some(AudioEvent::PassengerExited));
    frame.frame += 1;
    check(&frame, Some(1), Some(AudioEvent::PassengerEntered));
    check(&frame, Some(1), None);
    frame.entities.clear();
    frame.frame += 1;
    check(&frame, None, None);
    frame.frame += 1;
    frame.entities.push(scout);
    check(&frame, Some(0), None);
    frame.frame += 1;
    frame.entities[0].identity = engine_render_proto::Identity::trusted(1);
    check(&frame, None, None);
    frame.frame += 1;
    frame.entities[0].identity = engine_render_proto::Identity::Appearance {
        house: Some(LOCAL_HOUSE.0),
        manual_attack: true,
    };
    check(&frame, None, None);
    frame.frame += 1;
    frame.entities[0] = scout;
    check(&frame, Some(1), None);
    frame.frame += 3;
    check(&frame, Some(0), None);
}

#[test]
fn counter_prompts_are_house_bound_once_and_rearm_only_at_zero() {
    let (mut host, _, _, _) = fixture();
    let text = "[Sound:Notice]\nChannel=EVA\nAsset=ready\nDuration=3\n[Event:CounterPositive:Stock]\nSound=Notice";
    let compile =
        |ini: &str| AudioConfig::compile_bound("audio.ini", ini, host.symbols(), host.rules());
    let cfg = compile(text).unwrap();
    for bad in [
        text.replace("Stock", "Private"),
        text.replace("Stock", "Missing"),
        text.replace(":Stock", ""),
        text.replace("EVA", "Effect"),
    ] {
        assert!(compile(&bad).is_err());
    }
    let id = host.symbols().counter("Stock").unwrap();
    let mut feedback = AudioFeedback::default();
    feedback.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    let add = |h, n| Command::AddCounter {
        target: ScopeTarget::House(HouseId(h)),
        counter: id,
        delta: n,
    };
    for (h, n, notice) in [
        (1, 1, false),
        (0, 1, true),
        (0, 1, false),
        (0, -4, false),
        (0, 3, false),
        (0, -1, false),
        (0, 2, true),
    ] {
        let voices = run(&mut host, &cfg, &mut feedback, &[add(h, n)]);
        assert_eq!(voices, if notice { vec!["ready"] } else { vec![] });
    }
    feedback = AudioFeedback::default();
    feedback.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    assert!(run(&mut host, &cfg, &mut feedback, &[]).is_empty());
}

#[test]
fn ownership_requires_a_continuously_identified_change_and_never_replays_after_fog() {
    let (host, _, _, _) = fixture();
    let cfg=AudioConfig::compile("audio.ini","[Sound:Announce]\nChannel=EVA\nAsset=capture\nDuration=1\n[Event:OwnershipGained:Scout]\nSound=Announce",host.symbols()).unwrap();
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let mut observed = TagEdges::default();
    let mut step = |frame: &RenderFramePacket, accepted: bool| {
        let events = observed.observe(
            LOCAL_HOUSE.0,
            frame,
            &cfg,
            |_| false,
            |_, _| false,
            |_| None,
        );
        assert_eq!(
            events.iter().map(|e| e.event).collect::<Vec<_>>(),
            if accepted {
                vec![AudioEvent::OwnershipGained]
            } else {
                vec![]
            }
        );
    };
    let local = frame.entities[0];
    step(&frame, false);
    frame.frame += 1;
    frame.entities[0].identity = engine_render_proto::Identity::trusted(1);
    step(&frame, false);
    frame.frame += 1;
    frame.entities[0] = local;
    step(&frame, true);
    step(&frame, false);
    frame.frame += 1;
    frame.entities[0].identity = engine_render_proto::Identity::trusted(1);
    step(&frame, false);
    frame.frame += 1;
    frame.entities.clear();
    step(&frame, false);
    frame.frame += 1;
    frame.entities.push(local);
    step(&frame, false);
}

#[test]
fn airborne_audio_needs_an_actual_exit_and_two_visible_identities() {
    use engine_render_proto::Identity;
    let (mut host, _, _, reveal) = fixture();
    let ini = "[Sound:Unpack]\nChannel=Effect\nAsset=chute\nDuration=1\n[Event:PassengerReleased:Scout]\nSound=Unpack";
    let cfg = AudioConfig::compile("audio.ini", ini, host.symbols()).unwrap();
    for bad in [
        ini.replace(":Scout", ""),
        ini.replace("Effect", "EVA"),
        ini.replace("Effect", "Effect\nControl=loop"),
    ] {
        assert!(AudioConfig::compile("audio.ini", &bad, host.symbols()).is_err());
    }
    host.step(&[reveal]).unwrap();
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let id = |e: &Entity| EntityId::from_wire(e.handle.0).unwrap();
    let exit = (id(&frame.entities[0]), id(&frame.entities[1]));
    let sample = |frame: &RenderFramePacket, events: &[(EntityId, EntityId)]| {
        let mut edges = Vec::new();
        sources::airborne(&cfg, frame, events, &mut edges);
        tag_edges::audio_triggers(frame.frame, &edges, &cfg, None)
    };
    assert!(sample(&frame, &[]).is_empty());
    for e in &mut frame.entities {
        e.identity = Identity::trusted(1);
    }
    let heard = sample(&frame, &[exit]);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].position.x, frame.entities[1].x);
    for hidden in [0, 1] {
        let mut unknown = frame.clone();
        unknown.entities[hidden].identity = Identity::Appearance {
            house: Some(0),
            manual_attack: false,
        };
        assert!(sample(&unknown, &[exit]).is_empty());
        unknown.entities.remove(hidden);
        assert!(sample(&unknown, &[exit]).is_empty());
    }
}

#[test]
fn admitted_and_committed_are_observed_once_only_by_the_owner_without_hash_changes() {
    let (mut host, _, actor, _) = fixture();
    let (mut silent, _, _, _) = fixture_capture(false);
    let cfg = AudioConfig::compile(
        "audio.ini",
        r#"
[Sound:Voice]
Asset=voice
Duration=1
Channel=Effect
[Sound:Notice]
Asset=committed
Duration=1
Channel=EVA
[Event:Order:Conditional]
Sound=Voice
[Event:Activated:Conditional]
Sound=Notice
"#,
        host.symbols(),
    )
    .unwrap();
    let mut feed = AudioFeedback::default();
    feed.prime_initial(&cfg, &host.snapshot_for(LOCAL_HOUSE, None), &host);
    let cast = submit(&host, actor, "Conditional");
    let promote = submit(&host, actor, "Promote");
    for (commands, expected) in [
        (vec![cast.clone()], vec![]),
        (vec![promote], vec![]),
        (vec![cast], vec!["voice", "committed"]),
        (vec![], vec![]),
    ] {
        let heard = run(&mut host, &cfg, &mut feed, &commands);
        silent.step(&commands).unwrap();
        assert_eq!(host.sim().state_hash(), silent.sim().state_hash());
        assert_eq!(host.sim().operation_feedback(HouseId(1)).count(), 0);
        assert_eq!(silent.sim().operation_feedback(LOCAL_HOUSE).count(), 0);
        assert_eq!(heard, expected);
    }
}

#[test]
fn detected_voices_can_have_independent_repeat_delays_without_a_retail_substitute() {
    // This is an INI capability test with fixture voices only. Neither
    // announcement has its own stock voice in the standard sound bank.
    let (host, _, _, _) = fixture();
    let cfg = AudioConfig::compile(
        "audio.ini",
        r#"
[Sound:Concealed]
Asset=testA
Channel=EVA
Duration=1
Cooldown=900
[Sound:Underground]
Asset=testB
Channel=EVA
Duration=1
Cooldown=270
[Event:Detected:Enemy]
Sound=Concealed
[Event:Detected:Scout]
Sound=Underground
"#,
        host.symbols(),
    )
    .unwrap();
    let mut scheduler = crate::presentation::audio::AudioScheduler::new(cfg.clone());
    for (frame, name, accepted) in [
        (1, "Enemy", true),
        (2, "Scout", true),
        (271, "Scout", false),
        (272, "Scout", true),
        (900, "Enemy", false),
        (901, "Enemy", true),
    ] {
        let t = cfg
            .trigger_ui(
                AudioEvent::Detected,
                Some(host.symbols().template(name).unwrap().0),
                frame,
                0,
                CENTER,
            )
            .unwrap();
        assert_eq!(
            !scheduler.advance(frame, &[t]).starts.is_empty(),
            accepted,
            "{frame} {name}"
        );
    }
}
