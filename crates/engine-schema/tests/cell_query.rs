// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector, CellBlockFilter, CellOccupancyFilter, CellPlacementOrder, CellQueryId,
    CellQueryShape, CellResourceFilter, CellSelector, EffectId, EffectOp, TileEffectId,
    TileResourceId, compile_ini,
};

const RULES: &str = "\
[TileResource:Ore]\nCapacity=100\nInterval=5\n\
[TileEffect:Flame]\nDuration=10\nInterval=2\nSignal=Pulse\n\
[Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nGlobal=yes\n\
[Entity:Plant]\nEvents=Produce\n\
[Event:Produce]\nEvent=OnPeriodicTick(15)\nEffect=Eff_SearchCells(Self,Nearby,Add)\n\
[Effect:Add]\nOp=Eff_AddTileResource(TargetCell,Ore,20)\n\
[Effect:Burn]\nOp=Eff_ApplyTileEffect(TargetCell,Flame)\n\
[Effect:BurnActor]\nOp=Eff_ApplyTileEffect(Self,Flame)\n\
[CellQuery:Nearby]\nRadius=1\nShape=Square\nIncludeCenter=no\nLandTypes=Clear,Rough\nBlocked=No\nOccupancy=Empty\nResourceFilter=Absent(Ore)\nMaxCandidates=9\nMaxTargets=1\nOrder=DeterministicRandom\nSeed=123\n";

#[test]
fn compiles_local_query_and_explicit_cell_operations() {
    let c = compile_ini("cell.ini", RULES).unwrap();
    let query = c.rules.cell_queries[0];
    assert_eq!(query.radius, 1);
    assert_eq!(query.shape, CellQueryShape::Square);
    assert!(!query.include_center);
    assert_eq!(query.blocked, CellBlockFilter::No);
    assert_eq!(query.occupancy, CellOccupancyFilter::Empty);
    assert_eq!(
        query.resource_filter,
        CellResourceFilter::Absent(TileResourceId(0))
    );
    assert_eq!(query.max_candidates, 9);
    assert_eq!(query.max_targets, 1);
    assert_eq!(query.order, CellPlacementOrder::DeterministicRandom);
    assert_eq!(query.seed, 123);
    assert_eq!(
        c.rules.events[0].effects,
        [EffectOp::SearchCells(
            CellSelector::Actor(ActorSelector::Self_),
            CellQueryId(0),
            EffectId(0)
        )]
    );
    assert_eq!(
        c.rules.effects[0].op,
        Some(EffectOp::AddTileResource(
            CellSelector::TargetCell,
            TileResourceId(0),
            20
        ))
    );
    assert_eq!(
        c.rules.effects[1].op,
        Some(EffectOp::ApplyTileEffect(
            CellSelector::TargetCell,
            TileEffectId(0)
        ))
    );
    assert_eq!(
        c.rules.effects[2].op,
        Some(EffectOp::ApplyTileEffect(
            CellSelector::Actor(ActorSelector::Self_),
            TileEffectId(0)
        ))
    );
    assert_eq!(
        c.rules.to_bytes(),
        compile_ini("other.ini", RULES).unwrap().rules.to_bytes()
    );
}

#[test]
fn query_rejects_missing_fields_invalid_bounds_and_bad_references() {
    for (old, new) in [
        ("Radius=1", "Radius=65"),
        ("Shape=Square", "Shape=Cube"),
        ("IncludeCenter=no", "IncludeCenter=maybe"),
        ("LandTypes=Clear,Rough", "LandTypes=Clear,Clear"),
        ("Blocked=No", "Blocked=Maybe"),
        ("Occupancy=Empty", "Occupancy=Maybe"),
        (
            "ResourceFilter=Absent(Ore)",
            "ResourceFilter=Absent(Missing)",
        ),
        ("ResourceFilter=Absent(Ore)", "ResourceFilter=Present()"),
        ("MaxCandidates=9", "MaxCandidates=0"),
        ("MaxCandidates=9", "MaxCandidates=65537"),
        ("MaxTargets=1", "MaxTargets=0"),
        ("MaxTargets=1", "MaxTargets=257"),
        ("Order=DeterministicRandom", "Order=Unknown"),
        ("Seed=123\n", ""),
        (
            "Eff_SearchCells(Self,Nearby,Add)",
            "Eff_SearchCells(Self,Missing,Add)",
        ),
        (
            "Eff_SearchCells(Self,Nearby,Add)",
            "Eff_SearchCells(Self,Nearby,Missing)",
        ),
        (
            "Eff_AddTileResource(TargetCell,Ore,20)",
            "Eff_AddTileResource(TargetCell,Ore,0)",
        ),
        (
            "Eff_AddTileResource(TargetCell,Ore,20)",
            "Eff_AddTileResource(TargetCell,Ore,-1)",
        ),
        (
            "Eff_AddTileResource(TargetCell,Ore,20)",
            "Eff_AddTileResource(TargetCell,Missing,1)",
        ),
    ] {
        assert!(
            compile_ini("invalid.ini", &RULES.replace(old, new)).is_err(),
            "{old} -> {new}"
        );
    }
}

#[test]
fn cell_query_child_edges_participate_in_all_static_cycles() {
    let input = format!(
        "{RULES}\n[Effect:A]\nOp=Eff_SearchCells(Self,Nearby,B)\n[Effect:B]\nOp=A\n[Effect:C]\nOp=Eff_SearchCells(Self,Nearby,D)\n[Effect:D]\nOp=C\n"
    );
    let errors = compile_ini("cycles.ini", &input).unwrap_err();
    let cycles: Vec<_> = errors
        .iter()
        .filter(|error| error.message.contains("eager composition cycle"))
        .collect();
    assert_eq!(cycles.len(), 2);
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Effect:A -> Effect:B")
                && e.message.contains("Effect:B -> Effect:A"))
    );
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Effect:C -> Effect:D")
                && e.message.contains("Effect:D -> Effect:C"))
    );
}

#[test]
fn cell_query_cycles_share_nodes_with_weighted_effects() {
    let input = format!(
        "{RULES}\n[Effect:A]\nOp=Eff_ChooseWeighted(1,Choice(1,B),Choice(1,C))\n[Effect:B]\nOp=Eff_SearchCells(Self,Nearby,A)\n[Effect:C]\nOp=Eff_SearchCells(Self,Nearby,A)\n"
    );
    let errors = compile_ini("cycles.ini", &input).unwrap_err();
    let cycle = errors
        .iter()
        .find(|error| error.message.contains("eager composition cycle"))
        .unwrap();
    for edge in [
        "Effect:A -> Effect:B",
        "Effect:A -> Effect:C",
        "Effect:B -> Effect:A",
        "Effect:C -> Effect:A",
    ] {
        assert!(cycle.message.contains(edge), "missing {edge}");
    }
}

#[test]
fn independent_profile_names_do_not_renumber_existing_kinds() {
    let original = compile_ini("original.ini", RULES).unwrap();
    let extended = compile_ini("extended.ini", &format!("{RULES}\n[CellQuery:Earlier]\nRadius=0\nShape=Circle\nIncludeCenter=yes\nLandTypes=Water\nBlocked=Any\nOccupancy=Any\nResourceFilter=Present(Ore)\nMaxCandidates=1\nMaxTargets=1\nOrder=RowMajor\nSeed=0\n")).unwrap();
    assert_eq!(
        original.symbols.template("Plant"),
        extended.symbols.template("Plant")
    );
    assert_eq!(original.symbols.tag("Plant"), extended.symbols.tag("Plant"));
}
