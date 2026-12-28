// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::VisualPose;
use engine_render_proto::Identity;

const SEAT: &str = r"
[Visual:Depot]
Kind=SHP
Image=practice.shp
Palette=practice.pal
VisibleSeat=128,128,64,64
VisibleSeat.Facing=16384
[Visual:Cart]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=1
Idle.Facings=8
[Layer:Cart:A_Base]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=18
Slot=Mount
Priority=1
[Layer:Cart:B_Turret]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=9
Idle.Facings=8
Facing=Turret
Slot=Mount
Priority=3
Order=Behind
[Layer:Cart:C_Tie]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=19
Slot=Mount
Priority=3
[Layer:Cart:D_Private]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=20
Slot=Mount
Priority=9
When.Condition=HasHost
[Layer:Cart:E_Owner]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=21
When.Audience=Owner
[Layer:Cart:F_Guest]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=22
When.Tag=Rank
[Layer:Cart:G_Barrel]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Idle.Start=17
";

fn room() -> (SessionHost, SceneVisuals, Camera) {
    let rules = RULES
        .replace(
            "[Entity:Depot]",
            "[Tag:Host]\n[Entity:Depot]\nTags=Host\nContainer.Capacity=1",
        )
        .replace(
            "[Entity:Cart]",
            "[Entity:Cart]\nEvents=Board\nAbilities=Respond\nAim.TurnRate=5\nAim.InitialFacing=128\nAim.ReturnRate=0",
        )
        + r"
[Condition:HasHost]
Op=Cond_HasTag(Self,Host)
[Filter:Host]
RequireTags=Host
[SearchArea:Nearby]
Radius=2
IndexTag=Host
TargetFilter=Host
[Ability:Respond]
TriggerMode=Auto
Cooldown=5
SearchArea=Nearby
Effects=Eff_DealDamage(Target,10)
[Effect:Board]
Op=Eff_EnterContainer(Self,Target)
[Event:Board]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Nearby,Board)
";
    fixture_with(&rules, SEAT)
}

fn check(host: &SessionHost, scene: &mut SceneVisuals, viewer: HouseId, expected: &[u32]) {
    let frame = host.snapshot_for(viewer, None);
    let bunker = id(host, "Depot", 0);
    let parent = Handle(bunker.to_wire());
    let e = frame.entities.iter().find(|e| e.handle == parent).unwrap();
    let guest = host.symbols().template("Cart").unwrap();
    assert_eq!(host.sim().seat_pose(bunker, 0).unwrap().2, Some(32768));
    assert!(
        frame
            .entities
            .iter()
            .all(|item| item.template_id != guest.0)
    );
    scene
        .update_with_terrain(&frame, &[], &[], None, Some(host))
        .unwrap();
    let mut shown = scene
        .sprites
        .instances
        .iter()
        .filter(|s| s.entity == parent);
    let base = shown.next().expect("visible bunker body");
    assert!(base.primary);
    let (cfg, assets) = scene.assets.as_mut().unwrap();
    for &index in expected {
        let sprite = shown
            .next()
            .unwrap_or_else(|| panic!("missing seat frame {index}"));
        let reference = assets
            .resolve_frame(
                cfg,
                &engine_render_proto::Entity {
                    template_id: guest.0,
                    ..*e
                },
                VisualPose::Frame { index },
            )
            .unwrap();
        assert!(
            Arc::ptr_eq(&sprite.frame, &reference.frame),
            "wrong seat frame {index}"
        );
        assert!(!sprite.primary);
        assert_eq!(sprite.pickable, base.pickable);
        assert_eq!(sprite.depth_offset, base.depth_offset + 64.);
        assert_eq!(
            sprite.position,
            [
                base.position[0] + 0.5,
                base.position[1] + 0.5,
                base.position[2] + 0.25
            ]
        );
    }
    assert!(
        shown.next().is_none(),
        "private, duplicate or lower-priority layer"
    );
}

#[test]
fn visible_seat_renders_only_public_geometry_in_slot_order_for_both_observers() {
    let (host, mut scene, _) = room();
    let hash = host.sim().state_hash();
    for viewer in [HouseId(0), HouseId(1)] {
        // Turret first from the guest aim, hull from the exposed seat facing,
        // then the independent barrel. The higher priority condition would
        // incorrectly match the host, and the rank tag would match the guest.
        check(&host, &mut scene, viewer, &[13, 3, 17]);
    }
    let mut frame = host.snapshot_for(HouseId(1), None);
    let parent = Handle(id(&host, "Depot", 0).to_wire());
    let public = frame
        .entities
        .iter_mut()
        .find(|e| e.handle == parent)
        .unwrap();
    public.identity = Identity::Appearance {
        house: Some(0),
        manual_attack: false,
    };
    scene
        .update_with_terrain(&frame, &[], &[], None, Some(&host))
        .unwrap();
    assert!(
        scene
            .sprites
            .instances
            .iter()
            .all(|s| s.entity != parent || s.primary)
    );
    assert_eq!(hash, host.sim().state_hash());
}

#[test]
fn visible_seat_rebuilds_public_slots_on_reload_and_keeps_the_last_layer() {
    let (host, mut before, _) = room();
    check(&host, &mut before, HouseId(0), &[13, 3, 17]);
    let mut text = SEAT.replace("Priority=1", "Priority=5");
    for index in 7..64 {
        text.push_str(&format!("[Layer:Cart:Z{index:02}]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=16\nSlot=Last\nPriority={index}\n"));
    }
    let cfg = VisualConfig::compile("v", &text, host.rules(), host.symbols()).unwrap();
    let mut after = SceneVisuals::load(cfg, &Practice, None).unwrap();
    after.copy_transients(&before);
    check(&host, &mut after, HouseId(0), &[3, 18, 17, 16]);
    let guest = host.symbols().template("Cart").unwrap().0;
    let mask = after.assets.as_ref().unwrap().1.seat_layers(guest);
    assert_eq!(mask.count_ones(), 3);
    assert_ne!(mask & (1u64 << 63), 0);
}
