// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn skirmish_pack_reactor_removes_the_full_output_on_loss() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 5);
    spawn_template(&mut sim, s, "NACNST", PLAYER, 10, 10);
    let reactor = place_building(&mut sim, s, "NANRCT", PLAYER, 15, 10);
    let output = s.counter("Power_Supply").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(2000));
    sim.step(&[request(s, reactor, "Structure_Sell")]).unwrap();
    assert!(sim.health(reactor).is_none());
    assert_eq!(sim.active_field_sites(), 0);
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(0));
    let reactor = place_building(&mut sim, s, "NANRCT", PLAYER, 15, 10);
    let hostile = spawn_template(&mut sim, s, "HTNK", HouseId(1), 20, 11);
    sim.step(&[Command::Attack {
        house: HouseId(1),
        entities: vec![hostile],
        target: reactor,
    }])
    .unwrap();
    for _ in 0..2400 {
        if sim.health(reactor).is_none() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let field = engine_schema::CellFieldId(named_id(
        s,
        engine_schema::RuleKind::CellField,
        "Field_Radiation",
    ));
    assert_eq!(sim.site_level(CellCoord { x: 17, y: 12 }, field), 500);
    assert_eq!(sim.site_level(CellCoord { x: 15, y: 10 }, field), 0);
    assert!(sim.health(hostile).is_none_or(|(hp, max)| hp < max));
    assert!(sim.health(reactor).is_none());
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), output), Some(0));
}

#[test]
fn skirmish_pack_reactor_blast_clears_walls_in_its_blast_radius() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 5);
    spawn_template(&mut sim, s, "NACNST", PLAYER, 10, 10);
    let reactor = place_building(&mut sim, s, "NANRCT", PLAYER, 15, 10);
    let wall_a = place_building(&mut sim, s, "GAWALL", PLAYER, 13, 14);
    let wall_b = place_building(&mut sim, s, "NAWALL", PLAYER, 19, 14);
    let wall_c = place_building(&mut sim, s, "GAFWLL", PLAYER, 16, 16);
    let far = place_building(&mut sim, s, "NAWALL", PLAYER, 5, 16);
    for wall in [wall_a, wall_b, wall_c, far] {
        assert_eq!(sim.health(wall), Some((300, 300)));
        assert!(sim.has_tag(ScopeTarget::Entity(wall), s.tag("Combat_Unit").unwrap()));
    }
    let hostile = spawn_template(&mut sim, s, "HTNK", HouseId(1), 20, 11);
    sim.step(&[Command::Attack {
        house: HouseId(1),
        entities: vec![hostile],
        target: reactor,
    }])
    .unwrap();
    for _ in 0..2400 {
        if sim.health(reactor).is_none() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(reactor).is_none(), "{:?}", sim.diagnostics());
    for wall in [wall_a, wall_b, wall_c] {
        assert!(
            sim.health(wall).is_none(),
            "{wall:?} {:?}",
            sim.health(wall)
        );
    }
    assert_eq!(sim.health(far), Some((300, 300)));
    let flash = s.template("Superweapon_NuclearFlash").unwrap();
    assert_eq!(
        sim.entities()
            .filter(|&e| sim.template(e) == Some(flash))
            .count(),
        0
    );
    let mushroom = s.template("Superweapon_NuclearMushroom").unwrap();
    assert_eq!(
        sim.entities()
            .filter(|&e| sim.template(e) == Some(mushroom))
            .count(),
        0
    );
    assert_eq!(
        sim.counter(
            ScopeTarget::Global,
            s.counter("Superweapon_FlashCount").unwrap()
        ),
        Some(0)
    );
}
