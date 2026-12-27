// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::visuals::{CursorState::*, VisualConfig};
use engine_schema::Symbols;
use std::{collections::BTreeSet, time::Duration};

pub(super) fn check(config: &VisualConfig, symbols: &Symbols, theater: &str) {
    let cursors = &config.cursors;
    let ability = |name: &str| symbols.ability(name).unwrap();
    let allowed = |name: &str| config.ability_cursor(ability(name)).unwrap();
    let denied = |name: &str| cursors.denied[&ability(name).0];

    // Require each named state. A new skill clip must never mask the loss
    // of a built-in cursor just because the total count is unchanged.
    let mut expected = BTreeSet::from([
        Default,
        Select,
        Move,
        NoMove,
        Attack,
        ForceAttack,
        AttackMove,
        AttackFar,
        Guard,
        Deploy,
        NoDeploy,
        Enter,
        Capture,
        Repair,
        NoRepair,
        Sell,
        NoSell,
        Gather,
        Rally,
        Beacon,
        MiniDefault,
        MiniMove,
        MiniAttack,
        MiniEnter,
        MiniGuard,
        MiniBlocked,
    ]);
    for (i, state) in [
        Coast, CoastESW, CoastSW, CoastNSW, CoastNW, CoastNEW, CoastNE, CoastNES, CoastES,
    ]
    .into_iter()
    .enumerate()
    {
        assert!(expected.insert(state));
        let clip = &cursors.clips[&state];
        assert_eq!((clip.start, clip.frames), (385 + i as u16, 1));
        assert_eq!(clip.hotspot([41, 33]), Some([20., 16.]));
    }
    for (state, start, frames, radar) in [
        (allowed("AmericanParaDropSpecial"), 259, 10, 516),
        (allowed("LightningStormSpecial"), 279, 20, 514),
        (allowed("NukeSpecial"), 319, 10, 513),
        (allowed("IronCurtainSpecial"), 346, 5, 0),
        (allowed("ChronoSphereSpecial"), 357, 12, 0),
        (allowed("ForceShieldSpecial"), 450, 10, 0),
        (denied("ForceShieldSpecial"), 460, 10, 0),
        (allowed("GeneticConverterSpecial"), 470, 10, 0),
        (allowed("PsychicDominatorSpecial"), 488, 8, 516),
        (allowed("PsychicRevealSpecial"), 496, 8, 515),
        (allowed("SpyPlaneSpecial"), 504, 8, 512),
        (allowed("IVAN_Bomber"), 204, 5, 0),
        (allowed("Ability_PlantC4"), 309, 10, 0),
        (allowed("Ability_MarkSite"), 480, 8, 0),
        (allowed("MindControl"), 209, 1, 0),
        (allowed("Ability_PickUpSling"), 329, 10, 0),
        (allowed("DESO_Deploy"), 78, 10, 0),
        (allowed("E1_Deploy"), 239, 1, 0),
    ] {
        assert!(expected.insert(state));
        let clip = &cursors.clips[&state];
        assert_eq!((clip.start, clip.frames), (start, frames));
        if radar != 0 {
            let mini = cursors.radar[&state];
            assert!(expected.insert(mini));
            let small = &cursors.clips[&mini];
            assert_eq!((small.start, small.frames), (radar, 1));
        } else {
            assert!(!cursors.radar.contains_key(&state));
        }
    }
    assert_eq!(allowed("Engineer_Capture"), Capture);
    assert_eq!(allowed("Structure_Repair"), Repair);
    assert_eq!(denied("Structure_Repair"), NoRepair);
    assert_eq!(cursors.clips[&NoRepair].start, 190);
    assert_eq!(allowed("Structure_Sell"), Sell);
    assert_eq!(denied("Structure_Sell"), NoSell);
    assert_eq!(
        allowed("Engineer_RestoreBridge"),
        allowed("Engineer_Repair")
    );
    for (name, start) in [("Structure_Repair", 170), ("Engineer_Repair", 150)] {
        let clip = &cursors.clips[&allowed(name)];
        assert_eq!((clip.start, clip.frames), (start, 20));
        assert_eq!(
            [0, 63, 64, 1279, 1280].map(|ms| clip.frame(Duration::from_millis(ms))),
            [start, start, start + 1, start + 19, start]
        );
    }
    let engineer = allowed("Engineer_Repair");
    assert!(matches!(engineer, Bound(_)) && expected.insert(engineer));

    // The standardized extenginerules.ini [MouseCursors] Disguise row has
    // five images, but src/mouse.cpp only advances a non-zero animation rate.
    for (state, start) in [
        (allowed("MakeupKit"), 199),
        (allowed("Engineer_Defuse"), 369),
        (allowed("Structure_TogglePower"), 339),
        (denied("Structure_TogglePower"), 384),
    ] {
        assert!(
            matches!(state, Bound(_)) && expected.insert(state),
            "{theater} {state:?}"
        );
        let clip = &cursors.clips[&state];
        assert_eq!((clip.start, clip.frames), (start, 1));
        assert_eq!(clip.frame(Duration::from_secs(30)), start);
        assert_eq!(clip.hotspot([41, 33]), Some([20.0, 16.0]));
        assert_eq!(clip.art.image, "mouse.sha");
        assert_eq!(clip.art.palette, "mousepal.pal");
    }
    assert_eq!(
        cursors.clips.keys().copied().collect::<BTreeSet<_>>(),
        expected,
        "{theater}"
    );
}
