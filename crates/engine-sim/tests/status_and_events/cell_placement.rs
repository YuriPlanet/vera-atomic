// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, Command, DiagnosticKind, HouseId, HouseSetup, Position,
    ScopeTarget, Sim,
};
use std::sync::Arc;

type VisibleEntity = (
    engine_sim::EntityId,
    Option<engine_schema::TemplateId>,
    Option<Position>,
    Option<HouseId>,
);

fn visible_entities(sim: &Sim) -> Vec<VisibleEntity> {
    sim.entities()
        .map(|id| (id, sim.template(id), sim.position(id), sim.owner(id)))
        .collect()
}

const RULES: &str = include_str!("../fixtures/cell-placement.ini");

fn setup(ini: &str, blocked: bool) -> (Sim, Symbols) {
    let c = compile_ini("cell-placement.ini", ini).unwrap();
    let cells = (0..3)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    ramp: 0,
                    height: 0,
                    blocked,
                    edges: 15,
                    land_type: 0,
                },
            )
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    (
        Sim::try_new_on_map(c.rules, houses, map).unwrap(),
        c.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

#[test]
fn placement_caps_existing_and_retries_after_slot_reuse() {
    let (mut sim, symbols) = setup(RULES, false);
    sim.step(&[spawn(&symbols, "Pickup", 0)]).unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 2);
    let old = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 2);
    assert!(!sim.entities().any(|entity| entity == old));
}

#[test]
fn no_legal_cell_and_bounded_exhaustion_are_distinct_even_when_no_write_succeeds() {
    for (limit, expected) in [
        (3, DiagnosticKind::PlacementNoLegalCell),
        (1, DiagnosticKind::PlacementSearchExhausted),
    ] {
        let ini = RULES.replace("MaxCandidates=3", &format!("MaxCandidates={limit}"));
        let (mut sim, _) = setup(&ini, true);
        for _ in 0..3 {
            sim.step(&[]).unwrap();
            if sim.diagnostics().iter().any(|d| d.kind == expected) {
                break;
            }
        }
        assert_eq!(sim.entities().count(), 0);
        assert!(sim.diagnostics().iter().any(|d| d.kind == expected));
    }
}

#[test]
fn empty_map_reports_no_legal_cell_without_panicking() {
    let c = compile_ini("empty-map.ini", RULES).unwrap();
    let map = Arc::new(StaticMap::from_cells(Vec::new()).unwrap());
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
        if sim
            .diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::PlacementNoLegalCell)
        {
            return;
        }
    }
    panic!("empty map must report no legal cell");
}

#[test]
fn disabled_placement_and_same_seed_repeat() {
    let disabled = RULES.replace("Initial=1", "Initial=0");
    let (mut off, _) = setup(&disabled, false);
    for _ in 0..4 {
        off.step(&[]).unwrap();
    }
    assert_eq!(off.entities().count(), 0);
    let random = RULES.replace("Order=RowMajor", "Order=DeterministicRandom");
    let (mut a, _) = setup(&random, false);
    let (mut b, _) = setup(&random, false);
    for _ in 0..10 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
}

#[test]
fn expiration_releases_the_limit_for_a_new_entity() {
    let ini = RULES
        .replace("OnPeriodicTick(100)", "OnPeriodicTick(2)")
        .replace("MaxExisting=2", "MaxExisting=1");
    let (mut sim, _) = setup(&ini, false);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
        if sim.entities().next().is_some() {
            break;
        }
    }
    let old = sim.entities().next().expect("initial placement");
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(old));
    assert!(sim.entities().any(|entity| entity != old));
}

#[test]
fn competing_profiles_share_the_limit_and_renaming_does_not_change_births() {
    let ini = RULES.replace("MaxExisting=2", "MaxExisting=1").replace(
        "Effect=Eff_PlaceEntity(Pool)",
        "Effect=Eff_PlaceEntity(Pool),Eff_PlaceEntity(Second)",
    );
    let ini = format!(
        "{ini}\n[Entity:Other]\nOccupiesCell=no\nTags=Present\n\
        [CellPlacement:Second]\nTemplate=Other\nHouse=0\nLandTypes=Clear\nCountTag=Present\n\
        MaxExisting=1\nMaxCandidates=3\nSeed=7\nOrder=RowMajor\n"
    );
    let renamed = ini.replace("Pool", "ZZPool").replace("Second", "AASecond");
    let (mut a, _) = setup(&ini, false);
    let (mut b, _) = setup(&renamed, false);
    for _ in 0..4 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(visible_entities(&a), visible_entities(&b));
    }
    assert_eq!(a.entities().count(), 1);
    assert_eq!(b.entities().count(), 1);
    let two = ini.replace("MaxExisting=1", "MaxExisting=2");
    let renamed_two = renamed.replace("MaxExisting=1", "MaxExisting=2");
    let (mut a, _) = setup(&two, false);
    let (mut b, _) = setup(&renamed_two, false);
    for _ in 0..4 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(visible_entities(&a), visible_entities(&b));
    }
    assert_eq!(a.entities().count(), 2);
}

#[test]
fn relocation_and_placement_reserve_distinct_destinations_before_commit() {
    let c = compile_ini(
        "placement-relocate.ini",
        include_str!("../fixtures/cell-placement-relocate.ini"),
    )
    .unwrap();
    let cells = (0..4)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    ramp: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                    land_type: 0,
                },
            )
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[
        spawn(&c.symbols, "Caster", 0),
        spawn(&c.symbols, "Victim", 1),
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let caster = entities[0];
    let victim = entities[1];
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: c.symbols.ability("Cast").unwrap(),
    }])
    .unwrap();
    for x in [1, 2] {
        let pending = sim.cast_sessions(caster).into_iter().next().unwrap();
        let cast = pending.id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: pending.stage,
            attempt: pending.attempt,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(caster),
            cast,
            target: AbilityTarget::Cell(CellCoord { x, y: 0 }),
        }])
        .unwrap();
    }
    assert_eq!(
        sim.position(victim).unwrap().cell_floor(),
        CellCoord { x: 2, y: 0 }
    );
    let pickup = sim
        .entities()
        .find(|&id| sim.template(id) == c.symbols.template("Pickup"))
        .unwrap();
    assert_eq!(
        sim.position(pickup).unwrap().cell_floor(),
        CellCoord { x: 3, y: 0 }
    );
}

#[test]
fn product_and_placement_share_the_birth_reservation() {
    let ini = include_str!("../fixtures/cell-placement-product.ini");
    let (mut sim, symbols) = setup(ini, false);
    sim.step(&[spawn(&symbols, "Caster", 0)]).unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability("Cast").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 1, y: 0 }),
    }])
    .unwrap();
    let child = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Child"))
        .unwrap();
    let pickup = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Pickup"))
        .unwrap();
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
    assert_eq!(
        sim.position(pickup).unwrap().cell_floor(),
        CellCoord { x: 2, y: 0 }
    );
}

#[test]
fn nonexclusive_blueprint_placement_is_a_reserved_destination() {
    let ini = include_str!("../fixtures/cell-placement-blueprint.ini");
    let (mut sim, symbols) = setup(ini, false);
    sim.step(&[spawn(&symbols, "Blocker", 0), spawn(&symbols, "Plan", 0)])
        .unwrap();
    let plan = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Plan"))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: plan.into(),
        ability: symbols.ability("Place").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(plan).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(plan),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 1, y: 0 }),
    }])
    .unwrap();
    let pickup = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Pickup"))
        .unwrap();
    assert_eq!(
        sim.position(plan).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
    assert_eq!(
        sim.position(pickup).unwrap().cell_floor(),
        CellCoord { x: 2, y: 0 }
    );
}

#[test]
fn mixed_ability_reports_skipped_placement_without_rejecting_other_effects() {
    let ini = include_str!("../fixtures/cell-placement-ability-diagnostic.ini");
    let (mut sim, symbols) = setup(ini, false);
    sim.step(&[
        spawn(&symbols, "Caster", 0),
        spawn(&symbols, "Blocker", 1),
        spawn(&symbols, "Blocker", 2),
    ])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: symbols.ability("Cast").unwrap(),
    }])
    .unwrap();
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Done").unwrap()
        ),
        Some(1)
    );
    assert!(
        sim.ability_diagnostics().iter().any(|d| d.kind
            == AbilityDiagnosticKind::PlacementSkipped(DiagnosticKind::PlacementNoLegalCell))
    );
}

#[test]
fn spans_require_a_bounded_axis_and_exclude_other_search_modes() {
    let ini = "[Tag:Part]\n[Tag:Active]\n[Entity:Link]\nTags=Part\n[CellPlacement:Line]\nTemplate=Link\nHouse=OwnerHouse\nCountTag=Part\nMaxExisting=100\nLandTypes=Clear\nMaxCandidates=6\nSpan.Axis=X\nSpan.Endpoint=Active\n";
    compile_ini("span.ini", ini).unwrap();
    for invalid in [
        ini.replace("=X", "=Z"),
        ini.replace("=6", "=65"),
        ini.replace("OwnerHouse", "0"),
        ini.replace("Span.Endpoint=Active", ""),
        format!("{ini}Order=RowMajor\n"),
        format!("{ini}Seed=2\n"),
    ] {
        assert!(compile_ini("span.ini", &invalid).is_err(), "{invalid}");
    }
}

#[test]
fn only_proven_empty_placements_emit_one_signal_each_in_the_same_chain() {
    let source = RULES
        .replace("Order=RowMajor", "Order=RowMajor\nNoCellSignal=Absent")
        .replace(
            "Effect=Eff_PlaceEntity(Pool)",
            "Effect=Eff_PlaceEntity(Pool),Eff_PlaceEntity(Pool),Eff_SetCounter(Global,Enabled,0)",
        );
    let ini = format!(
        "{source}\n[Counter:Misses]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Event:Absent]\nGlobal=yes\nEvent=OnCustomSignal(Absent)\nEffect=Eff_AddCounter(OwnerHouse,Misses,1)\n"
    );
    for (blocked, cap, limit, placed, signals, exhausted) in [
        (true, 2, 3, 0, 2, false),
        (true, 2, 1, 0, 0, true),
        (false, 1, 3, 1, 0, false),
        (false, 2, 3, 2, 0, false),
    ] {
        let rules = ini
            .replace("MaxExisting=2", &format!("MaxExisting={cap}"))
            .replace("MaxCandidates=3", &format!("MaxCandidates={limit}"));
        let (mut sim, s) = setup(&rules, blocked);
        let counter = s.counter("Misses").unwrap();
        while sim.counter(ScopeTarget::Global, s.counter("Enabled").unwrap()) == Some(1)
            && sim.frame() < 3
        {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.entities().count(), placed);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(signals)
        );
        assert_eq!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::PlacementSearchExhausted),
            exhausted
        );
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), counter),
            Some(signals)
        );
    }
}
