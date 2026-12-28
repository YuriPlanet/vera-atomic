// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::ScopeTarget;

fn observe(w: &mut World) {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    sample(w);
}

fn changed_parts(w: &mut World, building: EntityId) -> usize {
    let mut sprites = w.visuals.sprites.clone();
    w.visuals
        .apply_flashes(&w.frame, &Default::default(), false, &mut sprites);
    let mut count = 0;
    for (base, part) in w.visuals.sprites.instances.iter().zip(&sprites.instances) {
        if part.lighting == base.lighting {
            continue;
        }
        assert_eq!(part.entity, Handle(building.to_wire()));
        assert!(!part.frame.unlit && !part.frame.darken() && !part.frame.depth_only);
        let light = base.lighting[3];
        assert_eq!(
            part.lighting[3],
            light + if light > 1.5 { -0.5 } else { 0.5 }
        );
        count += 1;
    }
    count
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_planted_charge_flashes_the_observed_building_before_detonation() {
    let mut w = battlefield();
    let site = place(&mut w, "NAPOWR", [4, 3]);
    for _ in 0..90 {
        w.host.step(&[]).unwrap();
    }
    let source = spawn(&mut w, "GHOST", OPPONENT, [7, 4]);
    focus(&mut w, site);
    observe(&mut w);
    let ability = w.host.symbols().ability("Ability_PlantC4").unwrap();
    let armed = w.host.symbols().tag("Specialist_C4Armed").unwrap();
    let entity = ScopeTarget::Entity(site);
    assert_eq!(
        w.host.sim().context_cast(OPPONENT, source, site),
        Some(ability)
    );
    assert_eq!(changed_parts(&mut w, site), 0);
    w.host
        .step(&[Command::RequestAbility {
            house: OPPONENT,
            caster: source.into(),
            ability,
        }])
        .unwrap();
    observe(&mut w);
    let order = Command::SelectAbilityTarget {
        house: OPPONENT,
        caster: source.into(),
        cast: w.host.sim().cast_sessions(source)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(site),
    };
    w.host.step(&[order]).unwrap();
    observe(&mut w);
    for _ in 0..80 {
        if w.host.sim().has_tag(entity, armed) {
            break;
        }
        assert_eq!(changed_parts(&mut w, site), 0);
        w.host.step(&[]).unwrap();
        observe(&mut w);
    }
    let start = w.frame.frame;
    for age in 0..27_u64 {
        let hash = w.host.sim().state_hash();
        assert!(w.host.sim().is_alive(site) && w.host.sim().has_tag(entity, armed));
        assert_eq!(w.frame.frame, start + age);
        let on = (13_u64.saturating_sub(age) & 2) != 0;
        for _ in 0..2 {
            assert_eq!(changed_parts(&mut w, site) > 0, on, "age={age}");
            observe(&mut w);
        }
        if matches!(age, 2 | 14) {
            let with = w.render_scene();
            let audit = w.visuals.audit.take();
            let active = std::mem::take(&mut w.visuals.flashes);
            let without = w.render_scene();
            w.visuals.flashes = active;
            w.visuals.audit = audit;
            assert_eq!(with != without, on, "age={age}");
            assert!(with == w.render_scene());
        }
        assert_eq!(w.host.sim().state_hash(), hash);
        w.host.step(&[]).unwrap();
        observe(&mut w);
    }
    assert!(!w.host.sim().is_alive(site));
    assert!(w.host.sim().is_alive(source));
    assert_eq!(changed_parts(&mut w, site), 0);
}
