// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    CellOccupancy, CellPlacementId, CellPlacementOrder, EffectId, EffectOp, EventOp,
    WeightedChoice, WeightedChoiceId, compile_ini,
};

const BASE: &str = "\
[Entity:Crate]\nOccupiesCell=no\nEvents=Pickup\n\
[Event:Pickup]\nEvent=OnCellContact\nEffect=Eff_ChooseWeighted(42,Choice(0,Disabled),Choice(3,Cash),Choice(7,Heal))\n\
[Effect:Cash]\nOp=Eff_DestroyEntity(Self)\n\
[Effect:Disabled]\nOp=Eff_DestroyEntity(Self)\n\
[Effect:Heal]\nOp=Eff_DestroyEntity(Target)\n\
[CellPlacement:Crates]\nTemplate=Crate\nHouse=1\nLandTypes=Clear,Water\nCountTag=Crate\nMaxExisting=5\nMaxCandidates=200\nSeed=71\nOrder=DeterministicRandom\n\
[Event:Replenish]\nGlobal=yes\nEvent=OnPeriodicTick(10)\nEffect=Eff_PlaceEntity(Crates)\n";

#[test]
fn compiles_contact_placement_and_ordered_weighted_choices() {
    let c = compile_ini("cells.ini", BASE).unwrap();
    assert_eq!(c.rules.entities[0].occupancy, CellOccupancy::NonExclusive);
    assert_eq!(
        engine_schema::EntityDef::default().occupancy,
        CellOccupancy::Exclusive
    );
    assert_eq!(c.rules.events[0].event, EventOp::CellContact);
    assert_eq!(
        c.rules.events[0].effects,
        [EffectOp::ChooseWeighted(WeightedChoiceId(0))]
    );
    assert_eq!(
        c.rules.events[1].effects,
        [EffectOp::PlaceEntity(CellPlacementId(0))]
    );
    let choice = &c.rules.weighted_choices[0];
    assert_eq!(choice.seed, 42);
    assert_eq!((choice.min_draws, choice.max_draws), (1, 1));
    let multi = compile_ini(
        "draws.ini",
        &BASE.replace("42,Choice", "42,Draws(0,256),Choice"),
    )
    .unwrap();
    let range = &multi.rules.weighted_choices[0];
    assert_eq!((range.min_draws, range.max_draws), (0, 256));
    assert_ne!(multi.rules.to_bytes(), c.rules.to_bytes());
    use engine_schema::vrules;
    let bytes = vrules::export_runtime_rules(&multi, vrules::StripMode::All).unwrap();
    assert_eq!(
        vrules::read_runtime_rules(&bytes).unwrap().rules,
        multi.rules
    );
    assert_eq!(
        choice.choices,
        [
            WeightedChoice {
                weight: 0,
                effect: EffectId(1)
            },
            WeightedChoice {
                weight: 3,
                effect: EffectId(0)
            },
            WeightedChoice {
                weight: 7,
                effect: EffectId(2)
            },
        ]
    );
    let placement = &c.rules.cell_placements[0];
    assert_eq!(placement.house, engine_schema::PlacementHouse::Fixed(1));
    assert_eq!(placement.max_existing, 5);
    assert_eq!(placement.max_candidates, 200);
    assert_eq!(placement.seed, 71);
    assert_eq!(placement.order, CellPlacementOrder::DeterministicRandom);
    assert!(
        placement
            .land_types
            .contains(engine_schema::LandType::Water)
    );
    let default = compile_ini("defaults.ini", "[Entity:Unit]\n").unwrap();
    assert_eq!(
        default.rules.entities[0].occupancy,
        CellOccupancy::Exclusive
    );
    assert_eq!(
        c.rules.to_bytes(),
        compile_ini("other.ini", BASE).unwrap().rules.to_bytes()
    );
}

#[test]
fn placement_rejects_missing_invalid_or_inconsistent_fields() {
    for (old, new) in [
        ("OccupiesCell=no", "OccupiesCell=maybe"),
        ("House=1", "House=32"),
        ("House=1\n", ""),
        ("LandTypes=Clear,Water", "LandTypes=Sea"),
        ("LandTypes=Clear,Water\n", ""),
        ("CountTag=Crate", "CountTag=Missing"),
        ("Template=Crate", "Template=Missing"),
        ("MaxExisting=5", "MaxExisting=20001"),
        ("MaxCandidates=200", "MaxCandidates=0"),
        ("MaxCandidates=200", "MaxCandidates=65537"),
        ("Order=DeterministicRandom", "Order=Unknown"),
        ("Seed=71\n", ""),
    ] {
        let text = BASE.replace(old, new);
        assert!(compile_ini("invalid.ini", &text).is_err(), "{old} -> {new}");
    }
    let text = BASE.replace("OccupiesCell=no", "OccupiesCell=no\nAutoNameTag=no");
    let errors = compile_ini("invalid.ini", &text).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("CountTag must be present"))
    );
    assert!(
        compile_ini(
            "valid.ini",
            &text.replace("AutoNameTag=no", "AutoNameTag=no\nTags=Crate")
        )
        .is_ok()
    );
}

#[test]
fn weighted_choice_rejects_bad_weights_and_references() {
    for op in [
        "Eff_ChooseWeighted()",
        "Eff_ChooseWeighted(33,Draws(0,0),Choice(2,Cash))",
        "Eff_ChooseWeighted(33,Draws(2,1),Choice(2,Cash))",
        "Eff_ChooseWeighted(33,Draws(1,257),Choice(2,Cash))",
        "Eff_ChooseWeighted(33,Draws(-1,4),Choice(2,Cash))",
        "Eff_ChooseWeighted(33,Draws(1,1))",
        "Eff_ChooseWeighted(33,Choice(1,Cash),Draws(1,2))",
        "Eff_ChooseWeighted(1)",
        "Eff_ChooseWeighted(1,Choice(0,Cash))",
        "Eff_ChooseWeighted(1,Choice(-1,Cash))",
        "Eff_ChooseWeighted(1,Choice(18446744073709551615,Cash),Choice(1,Cash))",
        "Eff_ChooseWeighted(1,Choice(1,Missing))",
        "Eff_ChooseWeighted(1,Option(1,Cash))",
    ] {
        let text = BASE.replace(
            "Eff_ChooseWeighted(42,Choice(0,Disabled),Choice(3,Cash),Choice(7,Heal))",
            op,
        );
        assert!(compile_ini("invalid.ini", &text).is_err(), "{op}");
    }
    let choices = std::iter::repeat_n("Choice(1,Cash)", 257)
        .collect::<Vec<_>>()
        .join(",");
    assert!(compile_ini("invalid.ini", &format!("[Effect:Cash]\nOp=Eff_DestroyEntity(Self)\n[Event:E]\nEvent=OnSpawn\nEffect=Eff_ChooseWeighted(1,{choices})\n")).is_err());
}

#[test]
fn weighted_edges_participate_in_every_static_cycle() {
    let input = "\
[Effect:A]\nOp=Eff_ChooseWeighted(1,Choice(1,B),Choice(1,C))\n\
[Effect:B]\nOp=A\n[Effect:C]\nOp=A\n\
[Effect:D]\nOp=Eff_ChooseWeighted(2,Choice(1,E))\n[Effect:E]\nOp=D\n";
    let errors = compile_ini("cycles.ini", input).unwrap_err();
    let cycles: Vec<_> = errors
        .iter()
        .filter(|e| e.message.contains("eager composition cycle"))
        .collect();
    assert_eq!(cycles.len(), 2);
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Effect:A -> Effect:B")
                && e.message.contains("Effect:A -> Effect:C")
                && e.message.contains("Effect:B -> Effect:A")
                && e.message.contains("Effect:C -> Effect:A"))
    );
    assert!(
        cycles
            .iter()
            .any(|e| e.message.contains("Effect:D -> Effect:E")
                && e.message.contains("Effect:E -> Effect:D"))
    );
}
