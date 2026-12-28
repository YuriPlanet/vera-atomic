// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_math::SimFixed;
use engine_sim::{AbilityTarget, Command, HouseId, Position};

#[test]
fn grinder_opens_only_on_committed_entry_then_restores_the_idle_door() {
    let (mut host, config, plant) = placed_building("YAGRND", "YACNST", 9);
    let house = HouseId(0);
    let template = host.symbols().template("E1").unwrap();
    let half = |x: i64| SimFixed::from_bits((x << 32) + (1 << 31));
    host.step(&[Command::Spawn {
        house,
        template,
        position: Position {
            x: half(11),
            y: half(9),
        },
    }])
    .unwrap();
    let rider = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .unwrap();
    let ability = host.symbols().ability("Recycling_Enter").unwrap();
    host.step(&[Command::RequestAbility {
        house,
        caster: rider.into(),
        ability,
    }])
    .unwrap();
    host.step(&[Command::SelectAbilityTarget {
        house,
        caster: rider.into(),
        cast: host.sim().cast_sessions(rider)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(plant),
    }])
    .unwrap();
    let mut slots = Slots::default();
    let layers = config.layers(host.sim().template(plant).unwrap().0);
    let at = |name| layers.iter().position(|l| l.name == name).unwrap();
    let mut entered = None;
    let mut count = 0;
    for _ in 0..240 {
        let frame = host.snapshot_for(house, None);
        let entity = frame
            .entities
            .iter()
            .find(|e| e.handle == Handle(plant.to_wire()))
            .unwrap();
        slots.begin();
        slots.observe(Some(&config), &frame);
        if slots.observe_cues(Some(&config), &frame, &frame.transient_fx.cues) {
            slots.observe_notices(&frame, Some(&host), |_| {});
        }
        let selection = slots.select(layers, entity, Some(&host), frame.frame, None, None);
        if !host.sim().is_alive(rider) {
            entered.get_or_insert(frame.frame);
        }
        let playing = entered.is_some_and(|tick| frame.frame - tick < 96);
        assert_eq!(
            selection.poses[at("Layer_Grinding")].is_some(),
            playing,
            "tick {}",
            frame.frame
        );
        assert_eq!(selection.poses[at("Layer_Activeanim")].is_some(), !playing);
        assert!(selection.poses[at("Layer_GrindingDamaged")].is_none());
        count += u32::from(playing);
        slots.finish();
        host.step(&[]).unwrap();
    }
    assert_eq!(count, 96);
}
