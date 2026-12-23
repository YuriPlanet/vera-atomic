// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, y),
    }
}
fn setup(input: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("directional-area.ini", input).unwrap();
    let cells = (0..16)
        .flat_map(|y| {
            (0..16).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    (
        Sim::try_new_on_map(
            compiled.rules,
            houses,
            Arc::new(StaticMap::from_cells(cells).unwrap()),
        )
        .unwrap(),
        compiled.symbols,
    )
}

#[test]
fn cone_and_line_filter_forward_edges_and_line_width() {
    let ini = "[Tag:Marked]\n[Entity:Emitter]\nEvents=Scan\n[Entity:Target]\nVitality.MaxHP=10\n\
[SearchArea:A]\nSHAPE\nMaxTargets=20\n\
[Event:Scan]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    for (shape, expected) in [
        (
            "Shape=Cone\nRadius=3\nCosHalfAngle=0.75",
            vec![true, false, false, true, false],
        ),
        (
            "Shape=Line\nRadius=2\nHalfWidth=1",
            vec![true, true, false, true, false],
        ),
    ] {
        let (mut sim, symbols) = setup(&ini.replace("SHAPE", shape));
        sim.step(&[
            spawn(&symbols, "Emitter", 0, 3, 3),
            spawn(&symbols, "Target", 1, 5, 3),
            spawn(&symbols, "Target", 1, 4, 4),
            spawn(&symbols, "Target", 1, 2, 3),
            spawn(&symbols, "Target", 1, 5, 4),
            spawn(&symbols, "Target", 1, 4, 5),
        ])
        .unwrap();
        let marked = symbols.tag("Marked").unwrap();
        let actual: Vec<_> = sim
            .entities()
            .skip(1)
            .map(|entity| sim.has_tag(ScopeTarget::Entity(entity), marked))
            .collect();
        assert_eq!(actual, expected, "{shape}");
    }
}

#[test]
fn line_broad_phase_and_footprint_use_every_actual_candidate_cell() {
    let ini = "[Tag:WideMark]\n\
[Tag:ThinMark]\n\
[Entity:Emitter]\nEvents=Scan\n\
[Entity:Target]\nVitality.MaxHP=10\n\
[Entity:Building]\nVitality.MaxHP=20\nFootprint=Offset(0,0),Offset(1,-1)\n\
[SearchArea:Wide]\nShape=Line\nRadius=1\nHalfWidth=3\nMaxTargets=8\n\
[SearchArea:Thin]\nShape=Line\nRadius=3\nHalfWidth=0\nMaxTargets=8\n\
[Event:Scan]\nEvent=OnSpawn\nEffect=WideSearch,ThinSearch\n\
[Effect:WideSearch]\nOp=Eff_SearchArea(Self,Wide,MarkWide)\n\
[Effect:ThinSearch]\nOp=Eff_SearchArea(Self,Thin,MarkThin)\n\
[Effect:MarkWide]\nOp=Eff_SetTag(Target,WideMark,true)\n\
[Effect:MarkThin]\nOp=Eff_SetTag(Target,ThinMark,true)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(&symbols, "Emitter", 0, 2, 3),
        spawn(&symbols, "Target", 1, 3, 6),
        spawn(&symbols, "Building", 1, 3, 4),
    ])
    .unwrap();
    let wide_mark = symbols.tag("WideMark").unwrap();
    let thin_mark = symbols.tag("ThinMark").unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(
        sim.has_tag(ScopeTarget::Entity(ids[1]), wide_mark),
        "line rectangle must not be clipped to its length"
    );
    assert!(
        sim.has_tag(ScopeTarget::Entity(ids[2]), thin_mark),
        "farther footprint cell intersects the thin line"
    );
}

#[test]
fn radial_effects_preserve_anchor_based_search_for_multicell_entities() {
    let ini = "[Tag:Marked]\n\
[Tag:Candidate]\n\
[Entity:Emitter]\nEvents=Scan\n\
[Entity:Building]\nTags=Candidate\nVitality.MaxHP=20\nFootprint=Offset(0,0),Offset(-1,0)\n\
[Entity:Target]\nTags=Candidate\nVitality.MaxHP=10\n\
[SearchArea:A]\nShape=SHAPE\nRadius=1\nIndexTag=Candidate\nMaxTargets=8\n\
[Event:Scan]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    for shape in ["Cylinder", "Sphere"] {
        let (mut sim, symbols) = setup(&ini.replace("SHAPE", shape));
        sim.step(&[
            spawn(&symbols, "Emitter", 0, 2, 3),
            spawn(&symbols, "Building", 1, 4, 3),
            spawn(&symbols, "Target", 1, 2, 4),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let marked = symbols.tag("Marked").unwrap();
        assert!(
            !sim.has_tag(ScopeTarget::Entity(ids[1]), marked),
            "{shape}: only the building footprint intersects"
        );
        assert!(
            sim.has_tag(ScopeTarget::Entity(ids[2]), marked),
            "{shape}: the target anchor intersects"
        );
    }
}

#[test]
fn forced_entity_aim_uses_its_target_but_automatic_discovery_uses_facing() {
    let ini = "[Entity:Shooter]\nAbilities=Fire\n[Entity:Target]\nVitality.MaxHP=100\n[SearchArea:A]\nShape=Cone\nRadius=4\nCosHalfAngle=1\n[Ability:Fire]\nSearchArea=A\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,20)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 4, 3),
        spawn(&symbols, "Target", 1, 2, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

#[test]
fn forced_cell_aim_uses_the_selected_point_for_direction() {
    let ini = "[Entity:Shooter]\nAbilities=Fire\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:A]\nShape=Line\nRadius=4\nHalfWidth=0\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=1\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Ability:Fire]\nSearchArea=A\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_SearchArea(TargetCell,BlastArea,BlastHit)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 4, 3),
        spawn(&symbols, "Target", 1, 2, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0]],
        target: AbilityTarget::Cell(CellCoord { x: 2, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

#[test]
fn automatic_weapon_uses_a_footprint_cell_that_matches_the_line() {
    let ini = "[Entity:Shooter]\nAbilities=Fire\n[Entity:Building]\nVitality.MaxHP=100\nFootprint=Offset(0,0),Offset(1,-1)\n[SearchArea:A]\nShape=Line\nRadius=3\nHalfWidth=0\n[Ability:Fire]\nSearchArea=A\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,20)\n";
    let (mut sim, symbols) = setup(ini);
    sim.step(&[
        spawn(&symbols, "Shooter", 0, 2, 3),
        spawn(&symbols, "Building", 1, 3, 4),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}

#[test]
fn selected_cell_sets_direction_and_zero_vector_uses_caster_facing() {
    let ini = "[Tag:Marked]\n\
[Entity:Caster]\nAbilities=Scan\n\
[Entity:Target]\nVitality.MaxHP=10\n\
[SearchArea:A]\nShape=Cone\nRadius=4\nCosHalfAngle=1\nMaxTargets=8\n\
[Ability:Scan]\nTriggerMode=Active\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Search\n\
[Effect:Search]\nOp=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    for (aim, expected) in [
        (CellCoord { x: 1, y: 3 }, [true, false]),
        (CellCoord { x: 3, y: 3 }, [false, true]),
    ] {
        let (mut sim, symbols) = setup(ini);
        sim.step(&[
            spawn(&symbols, "Caster", 0, 3, 3),
            spawn(&symbols, "Target", 1, 2, 3),
            spawn(&symbols, "Target", 1, 4, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: symbols.ability("Scan").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0]).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: ids[0].into(),
            cast,
            target: AbilityTarget::Cell(aim),
        }])
        .unwrap();
        let tag = symbols.tag("Marked").unwrap();
        let actual: Vec<_> = ids[1..]
            .iter()
            .map(|&id| sim.has_tag(ScopeTarget::Entity(id), tag))
            .collect();
        assert_eq!(actual, expected, "aim={aim:?}");
    }
}

#[test]
fn non_integral_explicit_aim_keeps_exact_zero_width_and_zero_angle() {
    let ini = "[Tag:Marked]\n\
[Entity:Caster]\nAbilities=Scan\n\
[Entity:Target]\nVitality.MaxHP=10\n\
[SearchArea:A]\nSHAPE\nRadius=5\nMaxTargets=8\n\
[Ability:Scan]\nTriggerMode=Active\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Search\n\
[Effect:Search]\nOp=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    for shape in ["Shape=Line\nHalfWidth=0", "Shape=Cone\nCosHalfAngle=1"] {
        let (mut sim, symbols) = setup(&ini.replace("SHAPE", shape));
        sim.step(&[
            spawn(&symbols, "Caster", 0, 1, 2),
            spawn(&symbols, "Target", 1, 4, 3),
            spawn(&symbols, "Target", 1, 4, 4),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: symbols.ability("Scan").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0]).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(ids[0]),
            cast,
            target: AbilityTarget::Cell(CellCoord { x: 4, y: 3 }),
        }])
        .unwrap();
        let tag = symbols.tag("Marked").unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Entity(ids[1]), tag),
            "{shape}: aimed target"
        );
        assert!(
            !sim.has_tag(ScopeTarget::Entity(ids[2]), tag),
            "{shape}: off-axis target"
        );
    }
}

#[test]
fn exact_five_twelve_thirteen_line_includes_its_length_boundary() {
    let ini = "[Tag:Marked]\n\
[Entity:Caster]\nAbilities=Scan\n\
[Entity:Target]\nVitality.MaxHP=10\n\
[SearchArea:A]\nShape=Line\nRadius=13\nHalfWidth=WIDTH\nMaxTargets=8\n\
[Ability:Scan]\nTriggerMode=Active\nCastSteps=Choose\n\
[CastStep:Choose]\nInput=Cell\nEffects=Search\n\
[Effect:Search]\nOp=Eff_SearchArea(Self,A,Mark)\n\
[Effect:Mark]\nOp=Eff_SetTag(Target,Marked,true)\n";
    for (width, expected_near) in [("0", false), ("1", true)] {
        let (mut sim, symbols) = setup(&ini.replace("WIDTH", width));
        sim.step(&[
            spawn(&symbols, "Caster", 0, 1, 1),
            spawn(&symbols, "Target", 1, 6, 13),
            spawn(&symbols, "Target", 1, 5, 13),
            spawn(&symbols, "Target", 1, 4, 13),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: symbols.ability("Scan").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(ids[0]).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(ids[0]),
            cast,
            target: AbilityTarget::Cell(CellCoord { x: 6, y: 13 }),
        }])
        .unwrap();
        let tag = symbols.tag("Marked").unwrap();
        assert!(
            sim.has_tag(ScopeTarget::Entity(ids[1]), tag),
            "5-12-13 endpoint, width={width}"
        );
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(ids[2]), tag),
            expected_near,
            "adjacent cell, width={width}"
        );
        assert!(
            !sim.has_tag(ScopeTarget::Entity(ids[3]), tag),
            "outside width={width}"
        );
    }
}

#[test]
fn automatic_burst_rechecks_facing_after_the_target_teleports_away() {
    let ini = "[Locomotor:Warp]\nMode=Teleport\n[Entity:Shooter]\nAbilities=Fire\n[Entity:Target]\nVitality.MaxHP=100\nLocomotor=Warp\n[SearchArea:A]\nSHAPE\nRadius=4\n[Ability:Fire]\nSearchArea=A\nBurst=2\nBurstDelay=2\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,20)\n";
    for (shape, destination) in [
        ("Shape=Cone\nCosHalfAngle=1", CellCoord { x: 2, y: 3 }),
        ("Shape=Line\nHalfWidth=0", CellCoord { x: 4, y: 5 }),
    ] {
        let (mut sim, symbols) = setup(&ini.replace("SHAPE", shape));
        sim.step(&[
            spawn(&symbols, "Shooter", 0, 4, 3),
            spawn(&symbols, "Target", 1, 6, 3),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        assert_eq!(sim.health(ids[1]), Some((80, 100)), "first shot");
        sim.step(&[Command::Move {
            house: HouseId(1),
            entities: vec![ids[1]],
            target: destination,
            append: false,
        }])
        .unwrap();
        assert_eq!(
            sim.position(ids[1]),
            Some(position(destination.x, destination.y))
        );
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.health(ids[1]),
            Some((80, 100)),
            "automatic burst must not turn toward a moved target: {shape}"
        );
    }
}
