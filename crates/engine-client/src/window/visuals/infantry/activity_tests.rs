// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pure INI observations. Movement and route activity come from the running
//! simulation, while a visible firing cue exercises the separate action clock.
use super::*;
use crate::{
    app::skirmish::pack::{compiled_pack, scenario_file},
    visuals::VisualConfig,
    window::visuals::{animation::Animation, runtime_tests::fire},
};
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::Identity;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position};

const SWIMMER: &str = "
[Locomotor:Amphibious]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Ground|Water|Beach
SpeedByLand=Clear(1),Water(1),Beach(1)
[Entity:Actor]
Locomotor=Amphibious
[SurfaceSpan:Deck]
SurfaceId=7
From=0,3
To=0,3
Height=1
LandType=Clear
[SurfaceSpan:Shore]
SurfaceId=8
From=0,3
To=0,3
Height=2
LandType=Beach
";

const WORKER: &str = "
[Counter:Cargo]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Cash]
Scope=House
Min=0
Max=100
Initial=0
[Tag:DepotReady]
[Locomotor:Ground]
Mode=Ground
SpeedPerTick=0.25
[Entity:Actor]
Locomotor=Ground
Counters=Cargo
Events=Mine,Deliver
RouteCycle.Resources=Ore
RouteCycle.Counters=Cargo
RouteCycle.DepotFilter=OwnDepot
RouteCycle.Signal=Deliver
RouteCycle.Period=1
RouteCycle.AutoStart=yes
RouteCycle.LoadTicks=150
[Entity:Depot]
Tags=DepotReady
Footprint=Rect(2,2)
[TileResource:Ore]
Capacity=100
Interval=1
Cells=Cell(4,2,40)
Pulse=Mine
[Filter:OwnDepot]
RequireTags=DepotReady
Condition=Cond_SameOwner(Self,Target)
[Event:Mine]
Event=OnCustomSignal(Mine)
Effect=Eff_TransferTileCounter(Ore,Self,Cargo,1,1)
[Event:Deliver]
Event=OnCustomSignal(Deliver)
Effect=Eff_TransferCounterScaled(Self,Cargo,OwnerHouse,Cash,10)
";

const ACTIONS: &str = "
[Visual:Actor]
Kind=SHP
Image=x.shp
Palette=x.pal
Sequence=Rig
[Sequence:Rig]
IdleInterval=3
Action.Ready.Start=0
Action.Walk.Start=8
Action.FireUp.Start=16
Action.Idle1.Start=24
Action.Idle1.Frames=2
Action.Idle2.Start=40
Action.Idle2.Frames=2
Action.Tread.Start=56
Action.Swim.Start=64
Action.WetAttack.Start=72
Action.WetAttack.Frames=4
Action.Shovel.Start=104
Action.Carry.Start=112
";

const WET_IDLE: &str = "
Action.WetIdle1.Start=120
Action.WetIdle1.Frames=2
Action.WetIdle2.Start=136
Action.WetIdle2.Frames=2
";

fn scene(rules: &str, visuals: &str, spawns: &[(&str, i64, i64)]) -> (SessionHost, VisualConfig) {
    let compilation = compile_ini("rules.ini", rules).unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        visuals,
        &compilation.rules,
        &compilation.symbols,
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..6)
            .flat_map(|y| {
                (0..12).map(move |x| {
                    let land = match (x, y) {
                        (0, 0 | 3) => LandType::Water,
                        (1, 0) => LandType::Beach,
                        _ => LandType::Clear,
                    };
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: land as u8,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let center = |n: i64| SimFixed::from_bits((n << 32) + (1_i64 << 31));
    let commands = spawns
        .iter()
        .map(|&(name, x, y)| Command::Spawn {
            template: compilation.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: Position {
                x: center(x),
                y: center(y),
            },
        })
        .collect();
    let mut host = SessionHost::new(
        map,
        compilation,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        commands,
    )
    .unwrap();
    host.enable_presentation();
    (host, config)
}

fn observed(host: &SessionHost) -> Entity {
    let template = host.symbols().template("Actor").unwrap().0;
    host.snapshot_for(HouseId(0), None)
        .entities
        .into_iter()
        .find(|actor| actor.template_id == template)
        .unwrap()
}

fn sample(
    host: &SessionHost,
    water: &WaterIndex,
    config: &VisualConfig,
    animation: &mut Animation,
    actor: Entity,
    shoot: bool,
) -> (u8, u64) {
    let now = host.sim().frame();
    let def = config.definition(actor.template_id).unwrap();
    let context = Some(Context::observe(host, Some(water), def, &actor, now));
    animation.begin(now, Some(config));
    if shoot {
        let cue = fire(
            now,
            actor,
            None,
            Entity {
                x: actor.x + (1 << 32),
                ..actor
            },
        );
        assert_eq!(
            animation.capture(config, &cue, now, true, Some(host), Some(water)),
            0
        );
    }
    let sprite = animation.sample(config, actor, now, context);
    animation.finish(now);
    match sprite.reaction.unwrap_or_else(|| {
        pose(
            context,
            def,
            &sprite.entity,
            now,
            sprite.firing_since,
            sprite.moving_since,
        )
    }) {
        VisualPose::Action {
            action,
            elapsed_frames,
        } => (action, elapsed_frames),
        other => panic!("unexpected pose {other:?} at {now}"),
    }
}

fn order(host: &mut SessionHost, target: CellCoord) {
    host.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![engine_sim::EntityId::from_wire(observed(host).handle.0).unwrap()],
        target,
        append: false,
    }])
    .unwrap();
}

#[test]
fn swimmer_selects_both_wet_idles_salvo_and_land_after_crossing_the_shore() {
    let (mut host, config) = scene(SWIMMER, &format!("{ACTIONS}{WET_IDLE}"), &[("Actor", 0, 0)]);
    let water = WaterIndex::new(&host, true);
    let mut anim = Animation::default();
    let choose = |host: &SessionHost, anim: &mut Animation, shoot| {
        sample(host, &water, &config, anim, observed(host), shoot)
    };
    for expected in [16, 16, 16, 18, 18, 16, 16, 16, 19] {
        assert_eq!(choose(&host, &mut anim, false).0, expected);
        host.step(&[]).unwrap();
    }
    // A one-frame land clip must not truncate the four-frame water attack.
    for age in 0..4 {
        assert_eq!(choose(&host, &mut anim, age == 0), (22, age));
        host.step(&[]).unwrap();
    }
    assert_eq!(choose(&host, &mut anim, false).0, 16);
    order(&mut host, CellCoord { x: 3, y: 0 });
    let mut shore = false;
    let mut land = false;
    let mut idle = false;
    for _ in 0..36 {
        let actor = observed(&host);
        let (action, _) = choose(&host, &mut anim, false);
        match actor.x >> 32 {
            0 | 1 => {
                if actor.x >> 32 == 1 {
                    assert_eq!(action, 17);
                    shore = true;
                } else {
                    assert!(matches!(action, 16 | 17));
                }
            }
            _ => {
                assert!(matches!(action, 0 | 3 | 9 | 10));
                land |= action == 3;
                idle |= action == 9;
            }
        }
        host.step(&[]).unwrap();
    }
    assert!(shore && land && idle);
}

#[test]
fn changing_surface_and_reacquiring_sight_reset_idle_without_land_idle_in_water() {
    let (mut host, config) = scene(SWIMMER, ACTIONS, &[("Actor", 0, 0)]);
    let water = WaterIndex::new(&host, true);
    let mut anim = Animation::default();
    // Three authorized packet positions share XY. Only the deck is dry.
    for (surface_id, expected) in [
        (0, 16),
        (0, 16),
        (0, 16),
        (0, 16),
        (7, 0),
        (7, 0),
        (7, 0),
        (7, 9),
        (8, 16),
    ] {
        let actor = Entity {
            surface_id,
            y: (3_i64 << 32) + (1 << 31),
            ..observed(&host)
        };
        assert_eq!(
            sample(&host, &water, &config, &mut anim, actor, false).0,
            expected
        );
        host.step(&[]).unwrap();
    }
    let mut actor = observed(&host);
    actor.y += 3_i64 << 32;
    actor.surface_id = 7;
    for expected in [0, 0, 0, 9] {
        assert_eq!(
            sample(&host, &water, &config, &mut anim, actor, false).0,
            expected
        );
        host.step(&[]).unwrap();
    }
    let now = host.sim().frame();
    anim.begin(now, Some(&config));
    anim.finish(now);
    host.step(&[]).unwrap();
    assert_eq!(sample(&host, &water, &config, &mut anim, actor, false).0, 0);
}

#[test]
fn long_route_never_idles_during_service_and_releases_pose_on_interruption() {
    let visuals = ACTIONS.replace("IdleInterval=3", "IdleInterval=120");
    let (mut host, config) = scene(WORKER, &visuals, &[("Actor", 2, 2), ("Depot", 9, 2)]);
    let mut anim = Animation::default();
    let water = WaterIndex::default();
    let worker = engine_sim::EntityId::from_wire(observed(&host).handle.0).unwrap();
    let mut max_age = 0;
    let mut fired = false;
    let mut loaded = false;
    let mut carried = false;
    let mut unloaded = false;
    for _ in 0..320 {
        let actor = observed(&host);
        let now = host.sim().frame();
        let def = config.definition(actor.template_id).unwrap();
        let activity = host.sim().route_activity(worker);
        let (loading, cargo) = activity.unwrap_or_default();
        let shoot = loading == Some(130) && !fired;
        let (action, age) = sample(&host, &water, &config, &mut anim, actor, shoot);
        assert!(!matches!(action, 9 | 10));
        if shoot {
            assert_eq!((action, age), (4, 0));
            fired = true;
        } else if let Some(ticks) = loading.filter(|&n| n >= 5) {
            assert_eq!((action, age), (38, ticks));
            max_age = max_age.max(ticks);
            if carried && unloaded {
                break;
            }
        }
        if cargo {
            loaded = true;
            if action == 39 {
                carried = true;
            } else {
                assert_ne!(action, 3);
            }
        } else if carried && action == 3 {
            unloaded = true;
        }
        if loading == Some(120) {
            let masked = Entity {
                identity: Identity::Appearance {
                    house: Some(0),
                    manual_attack: false,
                },
                ..actor
            };
            assert_eq!(Context::observe(&host, None, def, &masked, now).work, None);
            assert_eq!(
                Context::observe(&host, None, def, &actor, now + 1).work,
                None
            );
        }
        host.step(&[]).unwrap();
    }
    assert!(max_age >= 149 && fired && loaded && carried && unloaded);
    // Reissue a plain move during the second visit and let the actor settle.
    order(&mut host, CellCoord { x: 2, y: 2 });
    let mut idle_after_stop = false;
    for _ in 0..160 {
        assert_eq!(host.sim().route_activity(worker), None);
        let (action, _) = sample(&host, &water, &config, &mut anim, observed(&host), false);
        assert!(!matches!(action, 38 | 39));
        idle_after_stop |= action == 9;
        host.step(&[]).unwrap();
    }
    assert!(idle_after_stop);
}

#[test]
fn skirmish_tread_uses_all_eight_registered_directions() {
    let pack = compiled_pack();
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        &pack.rules,
        &pack.symbols,
    )
    .unwrap();
    let sequence = |name: &str| {
        config
            .definition(pack.symbols.template(name).unwrap().0)
            .unwrap()
            .infantry
            .as_deref()
            .unwrap()
    };
    // Check each tick, including the last hold before wrapping the six-frame strip.
    let directions = |name: &str, action, start, ticks: u64| {
        let seq = sequence(name);
        let layout = seq.layout(action).unwrap();
        assert_eq!(layout.duration(), 6 * ticks);
        let mut frames = Vec::new();
        for facing in 0..8 {
            let heading = facing * 8192;
            for elapsed in 0..layout.duration() {
                frames.push(seq.frame(layout, heading, elapsed).unwrap());
            }
            assert_eq!(
                seq.frame(layout, heading, layout.duration()),
                seq.frame(layout, heading, 0)
            );
        }
        frames.sort_unstable();
        for (i, frame) in frames.into_iter().enumerate() {
            assert_eq!(
                frame,
                start + (i as u32) / ticks as u32,
                "{name} action {action}"
            );
        }
    };
    directions("SLAV", 38, 116, 6);
    directions("SLAV", 39, 228, 3);
    for (name, start) in [("GHOST", 340), ("TANY", 410)] {
        directions(name, 16, start, 3);
        let seq = sequence(name);
        let attack = Attack {
            wet: true,
            ..Attack::default()
        };
        for (now, expected, elapsed_frames) in
            [(120, 18, 0), (164, 18, 44), (285, 19, 0), (329, 19, 44)]
        {
            assert_eq!(
                reaction(seq, now, (false, None), 0, None, None, attack),
                Some(VisualPose::Action {
                    action: expected,
                    elapsed_frames
                })
            );
        }
        for now in [119, 165, 284, 330] {
            assert_eq!(
                reaction(seq, now, (false, None), 0, None, None, attack),
                None
            );
        }
    }
}
