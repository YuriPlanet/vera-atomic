// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Entity,
    fx::{Cue, CueKind, Point, Pose},
};

const INI: &str = "[Visual:B]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n\
[Layer:B:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=6\nIdle.Frames=4\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=A\n";

fn transform(frame: u64, sequence: u32, old: Entity, new: Entity) -> Cue {
    let pose = |entity: Entity| Pose {
        position: Point {
            x: entity.x,
            y: entity.y,
            z: entity.z,
        },
        layer: entity.layer,
        surface_id: entity.surface_id,
    };
    Cue {
        frame,
        sequence,
        kind: CueKind::EntityTransformed {
            old_entity: Some(old.handle),
            old_template: old.template_id,
            old_pose: Some(pose(old)),
            new_entity: new.handle,
            new_template: new.template_id,
            new_pose: pose(new),
        },
    }
}

#[test]
fn replacement_uses_authoritative_new_handle_across_cells_and_does_not_replay() {
    let rules = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let config = VisualConfig::compile("visuals", INI, &rules.rules, &rules.symbols).unwrap();
    let old = rules.symbols.template("A").unwrap().0;
    let target = rules.symbols.template("B").unwrap().0;
    let source = entity(1, old, 0, 0);
    let transformed = entity(7, target, 3 << 32, 0);
    let decoy = entity(8, target, 0, 0);
    let first = packet(1, &[source]);
    let next = packet(2, &[transformed, decoy]);
    let cue = transform(2, 0, source, transformed);
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &first);
    slots.observe_cues(Some(&config), &first, &[]);
    slots.finish();
    slots.begin();
    slots.observe(Some(&config), &next);
    slots.observe_cues(Some(&config), &next, &[cue, cue]);
    assert!(
        slots
            .select(config.layers(target), &decoy, None, 2, None, None)
            .replacement
            .is_none()
    );
    let started = slots.select(config.layers(target), &transformed, None, 2, None, None);
    assert_eq!(
        started.poses[started.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    slots.finish();
    let mut reloaded = Slots::compatible(&slots, Some(&config), Some(&config));
    reloaded.begin();
    reloaded.observe(Some(&config), &next);
    reloaded.observe_cues(Some(&config), &next, &[cue]);
    let same = reloaded.select(config.layers(target), &transformed, None, 2, None, None);
    assert_eq!(
        same.poses[same.replacement.unwrap()],
        Some(VisualPose::Idle { elapsed_frames: 0 })
    );
    reloaded.finish();
    let later = packet(6, &[transformed, decoy]);
    reloaded.begin();
    reloaded.observe(Some(&config), &later);
    reloaded.observe_cues(Some(&config), &later, &[cue]);
    assert!(
        reloaded
            .select(config.layers(target), &transformed, None, 6, None, None)
            .replacement
            .is_none()
    );
    reloaded.finish();
    reloaded.begin();
    reloaded.observe(Some(&config), &later);
    reloaded.observe_cues(Some(&config), &later, &[cue]);
    assert!(
        reloaded
            .select(config.layers(target), &transformed, None, 6, None, None)
            .replacement
            .is_none()
    );

    let mut guessed = Slots::default();
    guessed.begin();
    guessed.observe(Some(&config), &first);
    guessed.observe_cues(Some(&config), &first, &[]);
    guessed.finish();
    guessed.begin();
    guessed.observe(Some(&config), &next);
    guessed.observe_cues(Some(&config), &next, &[]);
    assert!(
        guessed
            .select(config.layers(target), &decoy, None, 2, None, None)
            .replacement
            .is_none(),
        "same-cell disappearance is not a transform"
    );
}

#[test]
fn same_frame_cues_are_exact_and_invalid_observer_cannot_replay() {
    let rules = compile_ini("rules", "[Entity:A]\n[Entity:B]\n").unwrap();
    let config = VisualConfig::compile("visuals", INI, &rules.rules, &rules.symbols).unwrap();
    let old = rules.symbols.template("A").unwrap().0;
    let target = rules.symbols.template("B").unwrap().0;
    let source1 = entity(1, old, 0, 0);
    let source2 = entity(2, old, 0, 0);
    let out1 = entity(11, target, 1 << 32, 0);
    let out2 = entity(12, target, 2 << 32, 0);
    let mut before = packet(1, &[source1, source2]);
    before.observer = Some(0);
    let mut after = packet(2, &[out1, out2]);
    after.observer = Some(0);
    let cues = [
        transform(2, 0, source1, out1),
        transform(2, 1, source2, out2),
    ];
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &before);
    slots.observe_cues(Some(&config), &before, &[]);
    slots.finish();
    slots.begin();
    slots.observe(Some(&config), &after);
    slots.observe_cues(Some(&config), &after, &cues);
    assert!(
        slots
            .select(config.layers(target), &out1, None, 2, None, None)
            .replacement
            .is_some()
    );
    assert!(
        slots
            .select(config.layers(target), &out2, None, 2, None, None)
            .replacement
            .is_some()
    );
    slots.finish();
    let mut other = packet(3, &[out1, out2]);
    other.observer = Some(1);
    slots.begin();
    slots.observe(Some(&config), &other);
    slots.observe_cues(Some(&config), &other, &cues);
    assert!(
        slots
            .select(config.layers(target), &out1, None, 3, None, None)
            .replacement
            .is_none()
    );
    slots.finish();
}

#[test]
fn mcv_offset_transform_cue_starts_yard_buildup_at_new_handle() {
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_sim::{Command, HouseId, HouseSetup, Position};
    let rules = compile_ini("rules", "[Entity:MCV]\nAbilities=Deploy\n[Entity:Yard]\n[Ability:Deploy]\nTriggerMode=Active\nChargeTime=1\nEffects=Eff_TransformEntity(Self,Yard,Offset=-1,-1)\n").unwrap();
    let ini = "[Visual:Yard]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Layer:Yard:Build]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Frames=4\nRole=ReplaceBody\nPlayback=OnceThenHide\nWhen.Replaces=MCV\n";
    let config = VisualConfig::compile("visuals", ini, &rules.rules, &rules.symbols).unwrap();
    let mcv = rules.symbols.template("MCV").unwrap();
    let yard = rules.symbols.template("Yard").unwrap();
    let deploy = rules.symbols.ability("Deploy").unwrap();
    let cell = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, cell)))
            .collect(),
    )
    .unwrap();
    let at = |x: i64, y: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    };
    let mut host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template: mcv,
            house: HouseId(0),
            position: at(4, 4),
        }],
    )
    .unwrap();
    host.enable_presentation();
    let source = host.sim().entities().next().unwrap();
    let old_cell = host.sim().position(source).unwrap().cell_floor();
    let mut previous = host.snapshot_for(HouseId(0), None);
    let mut slots = Slots::default();
    slots.begin();
    slots.observe(Some(&config), &previous);
    slots.observe_cues(Some(&config), &previous, &[]);
    slots.finish();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: source.into(),
        ability: deploy,
    }])
    .unwrap();
    let mut found = false;
    for _ in 0..4 {
        let frame = host.snapshot_for(HouseId(0), Some(&previous));
        slots.begin();
        slots.observe(Some(&config), &frame);
        slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues);
        if let Some(cue) = frame
            .transient_fx
            .cues
            .iter()
            .find(|cue| matches!(cue.kind, CueKind::EntityTransformed { .. }))
        {
            let CueKind::EntityTransformed {
                old_entity,
                old_pose,
                old_template,
                new_entity,
                new_template,
                new_pose,
            } = cue.kind
            else {
                unreachable!()
            };
            assert!(
                old_entity.is_none() && old_pose.is_none(),
                "observer packet must redact source identity and pose"
            );
            assert_eq!((old_template, new_template), (mcv.0, yard.0));
            assert_eq!(
                (
                    (new_pose.position.x >> 32) as i32,
                    (new_pose.position.y >> 32) as i32
                ),
                (old_cell.x - 1, old_cell.y - 1)
            );
            let target = frame
                .entities
                .iter()
                .find(|entity| entity.handle == new_entity)
                .unwrap();
            assert!(
                slots
                    .select(config.layers(yard.0), target, None, frame.frame, None, None)
                    .replacement
                    .is_some()
            );
            found = true;
        }
        slots.finish();
        if found {
            break;
        }
        previous = frame;
        host.step(&[]).unwrap();
    }
    assert!(
        found,
        "successful offset deploy must emit an observable transform cue"
    );
}
