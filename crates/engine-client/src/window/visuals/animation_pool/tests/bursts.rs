// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const EMISSION: &str = "
[Emitter:Tank:Dust]
Mode=Point
OnDeathWarhead=Blast
Delay=3
Count=3
SurfaceHeight=5
Drift=2,2,8
Lifetime=6
Animation=Hit
RepeatAnimation=yes
TailAnimation=Hit
TailTicks=1,1
";

#[test]
fn delayed_bursts_only_from_observed_deaths_loop_and_expire_without_a_host() {
    let (config, _, bounds, _, tank) = fixture(&format!("{CONFIG}{EMISSION}"));
    let compiled = compile_ini("r", RULES).unwrap();
    let hit = compiled
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Warhead)
        .unwrap()
        .id;
    for (seen, valid, swap) in [
        (true, true, false),
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        let mut view = SceneVisuals::load(config.clone(), &Source, Some(bounds)).unwrap();
        let c = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                contact_source: None,
                entity: Handle(99),
                template: tank,
                ability: None,
                warhead: valid.then_some(hit),
                pose: seen.then_some(pose(0, 0)),
            },
        };
        for n in [1, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] {
            let observer = Some(u32::from(swap && n >= 6));
            let f = RenderFramePacket {
                frame: n,
                observer,
                ..Default::default()
            };
            let cue = if n == 1 {
                std::slice::from_ref(&c)
            } else {
                &[]
            };
            assert_eq!(view.update(&f, cue, &[]).unwrap(), 0);
            let count = if seen && valid && (4..=10).contains(&n) && observer == Some(0) {
                3
            } else {
                0
            };
            assert_eq!(view.sprites.instances.len(), count, "frame {n}");
            for s in &view.sprites.instances {
                assert_eq!(s.position[2], 5. / 256.);
            }
        }
        assert!(view.effects.is_empty());
    }
}

#[test]
fn death_emitters_reject_missing_weak_or_conflicting_inputs() {
    let compiled = compile_ini("r", RULES).unwrap();
    let ok = |extra: &str| {
        VisualConfig::compile(
            "v",
            &format!("{CONFIG}{extra}"),
            &compiled.rules,
            &compiled.symbols,
        )
        .is_ok()
    };
    for bad in [
        "Period=2",
        "OnBeam=Test",
        "Tag=Active",
        "LifetimeMax=5",
        "Gravity=2",
        "Velocity=0,0,1",
    ] {
        assert!(!ok(&format!("{EMISSION}{bad}\n")), "accepted {bad}");
    }
    for (from, to) in [
        ("=Blast", "=Missing"),
        ("Mode=Point", "Mode=Aim"),
        ("RepeatAnimation=yes", "RepeatAnimation=no"),
        ("TailTicks=1,1", "TailTicks=10,9"),
        ("Drift=2,2,8", "Drift=2,0,1"),
        ("Delay=3", "Delay=601"),
    ] {
        assert!(!ok(&EMISSION.replace(from, to)), "accepted {to}");
    }
}
