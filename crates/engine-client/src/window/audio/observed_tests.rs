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
[Entity:Scout]
Vision.Radius=4
Abilities=Promote,Sell,Finish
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
    host.enable_presentation();
    let prev = host.snapshot_for(LOCAL_HOUSE, None);
    assert_eq!(prev.entities.len(), 1);
    let id = EntityId::from_wire(prev.entities[0].handle.0).unwrap();
    (host, config, id, reveal)
}
fn run(
    host: &mut SessionHost,
    config: &AudioConfig,
    feedback: &mut AudioFeedback,
    cmds: &[Command],
) -> Vec<String> {
    let prev = host.snapshot_for(LOCAL_HOUSE, None);
    host.step(cmds).unwrap();
    let next = host.snapshot_for(LOCAL_HOUSE, Some(&prev));
    feedback
        .triggers(
            config,
            host,
            &prev,
            &next,
            &next.transient_fx.cues,
            Instant::now(),
        )
        .into_iter()
        .map(|t| config.sound(t.sound).unwrap().asset.clone())
        .collect()
}

fn submit(host: &SessionHost, caster: EntityId, action: &str) -> Command {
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
fn observed_eva_requires_typed_bindings_and_bounded_tag_count() {
    let c = compile_ini("rules", RULES).unwrap();
    for (name, channel) in [
        ("RemovedBy:Rank", "EVA"),
        ("TagEntered:Sell", "EVA"),
        ("TagEntered:Rank", "Effect"),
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
