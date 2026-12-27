// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::VisualConfig;
use engine_render_proto::{
    Handle, Layer,
    fx::{CueKind, Point, Pose},
};
use engine_schema::compile_ini;

#[test]
fn marker_effects_bind_tags_cues_and_a_real_voxel_definition() {
    let compiled = compile_ini(
        "rules.ini",
        "[Tag:Burning]\n[Entity:Tree]\n[Entity:Debris]\n",
    )
    .unwrap();
    let input = "\
[VisualEffects:Tree]\nTint.Tag=Burning\nTint.Color=FF8000\nTint.Strength=1\n\
Light.Trigger=DamageApplied\nLight.Radius=256\nLight.Ticks=12\nLight.Color=FF9900\n\
Debris.Trigger=EntityDestroyed\nDebris.Visual=Debris\nDebris.Count=3\nDebris.Motion=Spin\n[FragmentMotion:Spin]\nSpread=Radial\nHorizontal=16\nVertical=19.84,35.84\nGravity=7.68\nTicks=30\n\
[Visual:Debris]\nKind=VXL\nImage=barrel.vxl\nHVA=barrel.hva\nPalette=unittem.pal\nRemap=None\n";
    let config =
        VisualConfig::compile("visuals.ini", input, &compiled.rules, &compiled.symbols).unwrap();
    let tree = compiled.symbols.template("Tree").unwrap().0;
    assert!(
        config.definition(tree).is_none(),
        "marker visuals may still own effects"
    );
    let tint = config.state_tint(tree).unwrap();
    assert_eq!(tint.tag, compiled.symbols.tag("Burning").unwrap());
    assert_eq!(tint.multiplier, [1.0, 128.0 / 255.0, 0.0]);
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let damage = CueKind::DamageApplied {
        hit: engine_render_proto::fx::Hit {
            alerts_owner: true,
            alerts_ally: false,
            warhead: None,
            previous: 10,
            current: 9,
            maximum: 10,
        },
        entity: Handle(1),
        template: tree,
        pose: Some(pose),
    };
    let death = CueKind::EntityDestroyed {
        contact_source: None,
        ability: None,
        entity: Handle(1),
        template: tree,
        pose: Some(pose),
        warhead: None,
    };
    assert!(matches!(
        config.light(&damage).unwrap().shape,
        super::LightShape::Grid { radius: 256, .. }
    ));
    assert!(config.light(&death).is_none());
    assert_eq!(config.debris(&death).unwrap().count, 3);
    assert!(config.debris(&damage).is_none());
    assert!(
        VisualConfig::compile(
            "visuals.ini",
            &input.replace("Kind=VXL", "Kind=SHP"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
    assert!(
        VisualConfig::compile(
            "visuals.ini",
            &input.replace("Tint.Tag=Burning", "Tint.Tag=Missing"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}
