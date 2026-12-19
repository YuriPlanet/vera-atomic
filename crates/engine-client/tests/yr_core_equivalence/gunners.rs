// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn crew_follows_committed_seat_across_three_independent_inputs() {
    let packs = inputs();
    let s = packs[0].symbols.clone();
    let mut m = Match {
        sims: packs.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    let house = HouseId(0);
    m.step(&[spawn(&s, house, "FV", 6, 6)]);
    let host = m.sims[0].entities().next().unwrap();
    let request = |caster, name| Command::RequestAbility {
        house,
        caster,
        ability: s.ability(name).unwrap(),
    };
    let mode = |sim: &Sim, name: &str| {
        let id = s
            .iter()
            .find(|x| x.kind == RuleKind::Condition && x.name == name)
            .unwrap()
            .id;
        sim.observe_entity_condition(house, host, engine_schema::ConditionId(id), &mut 256)
            .unwrap()
    };
    for (name, gate) in [
        ("GI", "SeatRifle"),
        ("ENGINEER", "SeatRepair"),
        ("GGI", "SeatGuardian"),
    ] {
        assert!(mode(&m.sims[0], "SeatStandard"));
        m.step(&[spawn(&s, house, name, 5, 6)]);
        let id = m.sims[0]
            .entities()
            .find(|&e| m.sims[0].template(e) == s.template(name))
            .unwrap();
        m.step(&[request(id, "EmbarkCarrier")]);
        m.step(&[Command::SelectAbilityTarget {
            house,
            caster: id,
            cast: m.sims[0].cast_sessions(id)[0].id,
            target: AbilityTarget::Entity(host),
        }]);
        m.until(m.frame + 4);
        assert_eq!(m.sims[0].container_templates(host).count(), 1, "{name}");
        assert!(mode(&m.sims[0], gate));
        assert!(!mode(&m.sims[0], "SeatStandard"));
        m.step(&[request(host, "ExitCarrier")]);
        m.until(m.frame + 4);
        assert!(mode(&m.sims[0], "SeatStandard"));
        assert!(m.sims[0].position(id).is_some());
        m.step(&[Command::Despawn { entity: id }]);
    }
}
