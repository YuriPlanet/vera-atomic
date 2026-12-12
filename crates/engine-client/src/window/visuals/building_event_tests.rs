// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    building::Slots,
    runtime_tests::{entity, packet},
};
use crate::visuals::{VisualConfig, VisualPose};
use engine_render_proto::{
    Handle, Layer,
    fx::{Cue, CueKind, Point, Pose},
};
use engine_schema::compile_ini;

const VISUAL: &str = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Attachment]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=6\nIdle.Frames=3\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Event=BlueprintPlaced\n";

fn placement(frame: u64, id: u64, template: u32) -> Cue {
    Cue {
        frame,
        sequence: 0,
        kind: CueKind::BlueprintPlaced {
            entity: Handle(id),
            template,
            pose: Pose {
                position: Point { x: 0, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            },
        },
    }
}

#[test]
fn blueprint_event_starts_only_its_observed_handle_once() {
    let compiled = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let config =
        VisualConfig::compile("visual", VISUAL, &compiled.rules, &compiled.symbols).unwrap();
    let id = compiled.symbols.template("B").unwrap().0;
    let other_template = compiled.symbols.template("A").unwrap().0;
    let first = entity(1, id, 0, 0);
    let second = entity(2, id, 1_i64 << 32, 0);
    let mut slots = Slots::default();
    let frame = packet(5, &[first, second]);
    slots.begin();
    slots.observe(Some(&config), &frame);
    slots.observe_cues(
        Some(&config),
        &frame,
        &[
            placement(5, 1, id),
            placement(5, 2, other_template),
            placement(5, 8, id),
        ],
    );
    let selected = slots.select(config.layers(id), &first, None, 5, None, None);
    let index = selected.replacement.expect("placed entity starts");
    assert_eq!(
        selected.poses[index],
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    assert_eq!(
        selected.poses.iter().flatten().count(),
        1,
        "ordinary attachments stay hidden during construction"
    );
    assert_eq!(
        slots
            .select(config.layers(id), &second, None, 5, None, None)
            .replacement,
        None
    );
    slots.finish();
    for n in 6..=8 {
        let frame = packet(n, &[first, second]);
        slots.begin();
        slots.observe(Some(&config), &frame);
        slots.observe_cues(Some(&config), &frame, &[]);
        let selection = slots.select(config.layers(id), &first, None, n, None, None);
        assert_eq!(selection.replacement.is_some(), n < 8);
        slots.finish();
    }
    let repeated = packet(8, &[first, second]);
    slots.begin();
    slots.observe(Some(&config), &repeated);
    slots.observe_cues(Some(&config), &repeated, &[placement(8, 1, id)]);
    assert_eq!(
        slots
            .select(config.layers(id), &first, None, 8, None, None)
            .replacement,
        None
    );
    slots.finish();
    let invisible = packet(9, &[]);
    slots.begin();
    slots.observe(Some(&config), &invisible);
    slots.observe_cues(Some(&config), &invisible, &[]);
    slots.finish();
    let visible = packet(10, &[first]);
    slots.begin();
    slots.observe(Some(&config), &visible);
    slots.observe_cues(Some(&config), &visible, &[]);
    assert_eq!(
        slots
            .select(config.layers(id), &first, None, 10, None, None)
            .replacement,
        None
    );
}

#[test]
fn event_only_clocks_reset_on_observer_rewind_and_mismatched_fog() {
    use engine_render_proto::fog::{FogMode, FogView};

    let compiled = compile_ini("rules", "[Entity:B]\n").unwrap();
    let config =
        VisualConfig::compile("visual", VISUAL, &compiled.rules, &compiled.symbols).unwrap();
    let id = compiled.symbols.template("B").unwrap().0;
    let building = entity(1, id, 0, 0);
    for case in 0..3 {
        let mut slots = Slots::default();
        let mut first = packet(5, &[building]);
        first.observer = Some(1);
        slots.begin();
        slots.observe(Some(&config), &first);
        slots.observe_cues(Some(&config), &first, &[placement(5, 1, id)]);
        assert!(
            slots
                .select(config.layers(id), &building, None, 5, None, None)
                .replacement
                .is_some()
        );
        slots.finish();

        // Repeated snapshots retain a running clock, but never replay the cue.
        slots.begin();
        slots.observe(Some(&config), &first);
        slots.observe_cues(Some(&config), &first, &[placement(5, 1, id)]);
        assert!(
            slots
                .select(config.layers(id), &building, None, 5, None, None)
                .replacement
                .is_some()
        );
        slots.finish();

        let mut next = packet(if case == 1 { 4 } else { 6 }, &[building]);
        next.observer = Some(if case == 0 { 2 } else { 1 });
        if case == 2 {
            next.fog = Some(FogView {
                observer: 2,
                allied_houses: 0,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 1,
                height: 1,
                cells: vec![2].into(),
            });
        }
        slots.begin();
        slots.observe(Some(&config), &next);
        slots.observe_cues(Some(&config), &next, &[]);
        assert_eq!(
            slots
                .select(config.layers(id), &building, None, next.frame, None, None)
                .replacement,
            None,
            "case {case}"
        );
        slots.finish();
        if case == 2 {
            next.fog = None;
            slots.begin();
            slots.observe(Some(&config), &next);
            slots.observe_cues(Some(&config), &next, &[placement(next.frame, 1, id)]);
            assert_eq!(
                slots
                    .select(config.layers(id), &building, None, next.frame, None, None)
                    .replacement,
                None,
                "correcting fog on the same snapshot must not replay a cue"
            );
            slots.finish();
        }
    }
}

#[test]
fn blueprint_event_requires_a_single_valid_once_then_hide_trigger() {
    let compiled = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    for invalid in [
        VISUAL.replace("When.Event=BlueprintPlaced", "When.Event=EntityDestroyed"),
        VISUAL.replace(
            "When.Event=BlueprintPlaced",
            "When.Event=BlueprintPlaced\nWhen.Replaces=A",
        ),
        VISUAL.replace("Playback=OnceThenHide", "Playback=Loop"),
    ] {
        assert!(
            VisualConfig::compile("visual", &invalid, &compiled.rules, &compiled.symbols).is_err()
        );
    }
}

#[test]
fn skirmish_pack_blueprint_placement_starts_its_buildup() {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_schema::{RuleSources, compile_layers};
    use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position};

    let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = crate::visuals::VisualConfig::read(pack.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile("pack", &text, &compiled.rules, &compiled.symbols).unwrap();
    let yard = compiled.symbols.template("GACNST").unwrap();
    let building = compiled.symbols.template("GAPOWR").unwrap();
    let ability = compiled.symbols.ability("PlaceBuilding").unwrap();
    let cell = TerrainCell {
        height: 0,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (0..32)
            .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, cell)))
            .collect(),
    )
    .unwrap();
    let at = |x: i64, y: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    };
    let setup = vec![
        Command::Spawn {
            template: yard,
            house: HouseId(0),
            position: at(5, 5),
        },
        Command::Spawn {
            template: building,
            house: HouseId(0),
            position: at(0, 0),
        },
    ];
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    host.enable_presentation();
    let blueprint = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(building))
        .unwrap();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: blueprint,
        ability,
    }])
    .unwrap();
    let cast = host
        .sim()
        .cast_sessions(blueprint)
        .first()
        .expect("placement target")
        .id;
    host.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster: blueprint,
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 10, y: 5 }),
    }])
    .unwrap();
    let frame = host.snapshot();
    assert!(frame.transient_fx.cues.iter().any(|cue| matches!(cue.kind, CueKind::BlueprintPlaced { entity, template, .. } if entity == Handle(blueprint.to_wire()) && template == building.0)));
    let entity = frame
        .entities
        .iter()
        .find(|entry| entry.handle == Handle(blueprint.to_wire()))
        .unwrap();
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &frame);
    slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues);
    assert!(
        slots
            .select(
                config.layers(building.0),
                entity,
                None,
                frame.frame,
                None,
                None
            )
            .replacement
            .is_some()
    );
}
