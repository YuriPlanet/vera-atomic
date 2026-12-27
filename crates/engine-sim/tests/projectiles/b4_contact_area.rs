// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 B4: pure INI contact-sourced ground area across a bridge seam.

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim, SurfaceTarget,
};
use std::sync::Arc;

const RULES: &str = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,1\nTo=4,1\nHeight=4\nLandType=Clear\n\
[SurfaceLink:WestDown]\nFrom=1,1,0\nTo=2,1,7\nEntryDirections=E\n\
[SurfaceLink:WestUp]\nFrom=2,1,7\nTo=1,1,0\nEntryDirections=W\n\
[SurfaceLink:EastDown]\nFrom=5,1,0\nTo=4,1,7\nEntryDirections=W\n\
[SurfaceLink:EastUp]\nFrom=4,1,7\nTo=5,1,0\nEntryDirections=E\n\
[Warhead:Blast]\n\
[SearchArea:ContactArea]\nRadius=2.5\nSurfaceSource=Contact\nMaxTargets=64\nSample=Occupied\n\
[Effect:Blast]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n\
[Entity:Caster]\nVitality.MaxHP=100\nAbilities=Pulse\n\
[Entity:DeckVictim]\nVitality.MaxHP=100\n\
[Entity:ShoreVictim]\nVitality.MaxHP=100\n\
[Entity:UnderVictim]\nVitality.MaxHP=100\n\
[Ability:Pulse]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Cell\nEffects=Eff_SearchArea(TargetCell,ContactArea,Blast)\n";

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: if x <= 1 || x >= 5 { 4 } else { 0 },
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn center(cell: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

fn spawn_base(sim: &mut Sim, symbols: &Symbols, template: &str, cell: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(template).unwrap(),
        house: HouseId(0),
        position: center(cell),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn spawn_deck(sim: &mut Sim, symbols: &Symbols, template: &str, cell: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::SpawnOnSurface {
        template: symbols.template(template).unwrap(),
        house: HouseId(0),
        position: center(cell),
        surface_id: 7,
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

struct Fixture {
    sim: Sim,
    symbols: Symbols,
    caster: EntityId,
    deck: EntityId,
    shore: EntityId,
    under: EntityId,
}

fn fixture() -> Fixture {
    with_rules(RULES)
}

fn with_rules(rules: &str) -> Fixture {
    let compiled = compile_ini("b4-contact-area.ini", rules).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let caster = spawn_base(&mut sim, &symbols, "Caster", CellCoord { x: 1, y: 1 });
    let deck = spawn_deck(&mut sim, &symbols, "DeckVictim", CellCoord { x: 3, y: 1 });
    let shore = spawn_base(&mut sim, &symbols, "ShoreVictim", CellCoord { x: 5, y: 1 });
    let under = spawn_base(&mut sim, &symbols, "UnderVictim", CellCoord { x: 3, y: 1 });
    Fixture {
        sim,
        symbols,
        caster,
        deck,
        shore,
        under,
    }
}

fn cast(f: &mut Fixture, target: AbilityTarget) {
    f.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: f.caster.into(),
            ability: f.symbols.ability("Pulse").unwrap(),
        }])
        .unwrap();
    let cast = f.sim.cast_sessions(f.caster)[0].id;
    f.sim
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: f.caster.into(),
            cast,
            target,
        }])
        .unwrap();
}

#[test]
fn contact_area_casts_from_bridge_surface_and_reaches_connected_shore() {
    let mut f = fixture();
    let deck_cell = CellCoord { x: 3, y: 1 };
    cast(
        &mut f,
        AbilityTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                surface: SurfaceId(7),
                cell: deck_cell,
            },
            position: center(deck_cell),
        }),
    );
    assert_eq!(f.sim.health(f.deck), Some((60, 100)), "deck target hit");
    assert_eq!(
        f.sim.health(f.shore),
        Some((60, 100)),
        "shore reached across seam"
    );
    assert_eq!(
        f.sim.health(f.under),
        Some((100, 100)),
        "underbridge isolated"
    );
}

#[test]
fn contact_area_casts_from_shore_cell_and_reaches_connected_bridge() {
    let mut f = fixture();
    cast(&mut f, AbilityTarget::Cell(CellCoord { x: 5, y: 1 }));
    assert_eq!(
        f.sim.health(f.deck),
        Some((60, 100)),
        "bridge reached from shore"
    );
    assert_eq!(f.sim.health(f.shore), Some((60, 100)), "shore target hit");
    assert_eq!(
        f.sim.health(f.under),
        Some((100, 100)),
        "underbridge isolated"
    );
}

fn deck(x: i32) -> AbilityTarget {
    let cell = CellCoord { x, y: 1 };
    AbilityTarget::Surface(SurfaceTarget {
        node: SurfaceNode {
            surface: SurfaceId(7),
            cell,
        },
        position: center(cell),
    })
}

fn confirm(f: &mut Fixture, target: AbilityTarget) {
    let session = f.sim.cast_sessions(f.caster)[0].clone();
    f.sim
        .step(&[Command::SelectAbilityTarget {
            stage: session.stage,
            attempt: session.attempt,
            house: HouseId(0),
            caster: f.caster.into(),
            cast: session.id,
            target,
        }])
        .unwrap();
}

fn pulse(stages: &str) -> Fixture {
    let (base, _) = RULES.split_once("CastSteps=").unwrap();
    with_rules(&format!(
        "{}{}{}",
        base.replace("Radius=2.5", "Radius=0.4"),
        "CastSteps=",
        stages
    ))
}

#[test]
fn captured_group_uses_the_selected_deck_not_the_terrain_below() {
    let mut f = pulse(
        "Pick,Hit
[CastStep:Pick]
Input=Cell
CaptureArea=ContactArea
[CastStep:Hit]
Input=Cell
Effects=Eff_DealDamage(TargetGroup,40,Warhead=Blast)
",
    );
    cast(&mut f, deck(3));
    confirm(&mut f, deck(4));
    assert_eq!(f.sim.health(f.deck), Some((60, 100)));
    assert_eq!(f.sim.health(f.under), Some((100, 100)));
}

#[test]
fn a_surface_birth_claims_the_deck_and_never_falls_back_to_an_empty_base() {
    let mut f = pulse(
        "Pick
ProduceEntity=DeckVictim
[CastStep:Pick]
Input=Cell
",
    );
    cast(&mut f, deck(4));
    let spawned = f
        .sim
        .entities()
        .find_map(|id| {
            f.sim
                .spatial_pose(id)
                .filter(|p| p.position == center(CellCoord { x: 4, y: 1 }))
        })
        .expect("spawn");
    assert_eq!(spawned.surface_id, 7);
    assert_eq!(spawned.z, f.sim.spatial_pose(f.deck).unwrap().z);
    cast(&mut f, deck(4));
    assert_eq!(f.sim.entities().count(), 5);
}

#[test]
fn relocation_uses_the_same_surface_for_its_claim_and_commit() {
    let mut f = pulse(
        "Pick,Shift
[CastStep:Pick]
Input=Cell
CaptureArea=ContactArea
[CastStep:Shift]
Input=Cell
Effects=Eff_Relocate(TargetGroup,TargetCell)
",
    );
    cast(&mut f, deck(3));
    confirm(&mut f, deck(4));
    assert_eq!(
        f.sim.position(f.deck),
        Some(center(CellCoord { x: 4, y: 1 }))
    );
    assert_eq!(f.sim.spatial_pose(f.deck).unwrap().surface_id, 7);
    assert_eq!(
        f.sim.position(f.under),
        Some(center(CellCoord { x: 3, y: 1 }))
    );
}

#[test]
fn confirm_can_resample_the_previous_surface_instead_of_the_frozen_members() {
    for recheck in [false, true] {
        let (first, second) = if recheck {
            ("", "CaptureArea=ContactArea\nCaptureOrigin=Previous")
        } else {
            ("CaptureArea=ContactArea", "")
        };
        let (prefix, _) = RULES.split_once("CastSteps=").unwrap();
        let rules = format!(
            "{}CastSteps=Pick,Hit
[CastStep:Pick]
Input=Cell
{first}
[CastStep:Hit]
Input=Cell
{second}
Effects=Eff_DealDamage(TargetGroup,40,Warhead=Blast)
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.5
",
            prefix.replace("Radius=2.5", "Radius=0.4").replace(
                "[Entity:DeckVictim]",
                "[Entity:DeckVictim]\nLocomotor=Drive"
            )
        );
        let mut f = with_rules(&rules);
        cast(&mut f, deck(3));
        let home = CellCoord { x: 3, y: 1 };
        let next = CellCoord { x: 4, y: 1 };
        f.sim
            .step(&[Command::MoveOnSurface {
                house: HouseId(0),
                entities: vec![f.deck],
                target: SurfaceNode {
                    surface: SurfaceId(7),
                    cell: next,
                },
                append: false,
            }])
            .unwrap();
        for _ in 0..10 {
            f.sim.step(&[]).unwrap();
        }
        assert_eq!(f.sim.position(f.deck), Some(center(next)));
        let replacement = spawn_deck(&mut f.sim, &f.symbols, "DeckVictim", home);
        confirm(&mut f, deck(2));
        assert_eq!(
            f.sim.health(f.deck),
            Some((if recheck { 100 } else { 60 }, 100))
        );
        assert_eq!(
            f.sim.health(replacement),
            Some((if recheck { 60 } else { 100 }, 100))
        );
        assert_eq!(f.sim.health(f.under), Some((100, 100)));
    }
}

#[test]
fn relocation_commits_cross_surface_at_the_same_xy_only_if_destination_is_free() {
    let mut f = pulse(
        "Pick,Shift
[CastStep:Pick]
Input=Cell
CaptureArea=ContactArea
[CastStep:Shift]
Input=Cell
Effects=Eff_Relocate(TargetGroup,TargetCell)
",
    );
    cast(&mut f, deck(3));
    confirm(&mut f, AbilityTarget::Cell(CellCoord { x: 3, y: 1 }));
    assert_eq!(f.sim.spatial_pose(f.deck).unwrap().surface_id, 7);
    assert_eq!(f.sim.spatial_pose(f.under).unwrap().surface_id, 0);
    confirm(&mut f, AbilityTarget::Cell(CellCoord { x: 4, y: 1 }));
    assert_eq!(f.sim.spatial_pose(f.deck).unwrap().surface_id, 0);
    assert_eq!(
        f.sim.position(f.deck),
        Some(center(CellCoord { x: 4, y: 1 }))
    );
    cast(&mut f, AbilityTarget::Cell(CellCoord { x: 4, y: 1 }));
    confirm(&mut f, deck(4));
    assert_eq!(f.sim.spatial_pose(f.deck).unwrap().surface_id, 7);
    let _ = spawn_base(
        &mut f.sim,
        &f.symbols,
        "DeckVictim",
        CellCoord { x: 4, y: 1 },
    );
}

#[test]
fn automatic_point_and_search_from_previous_respect_the_selected_surface() {
    for first in ["Cell", "Entity"] {
        let (prefix, _) = RULES.split_once("TriggerMode=").unwrap();
        let ini = format!(
            "{}TriggerMode=Auto
QueueManager=Q
ChargeTime=5
Cooldown=90
CastSteps=Find,Hit
[QueueManager:Q]
Capacity=1
[CastStep:Find]
Input={first}
AutoSearchArea=FindDeck
[SearchArea:FindDeck]
Radius=5
IndexTag=DeckVictim
MaxTargets=1
[CastStep:Hit]
Input=Cell
AutoSearchArea=ContactArea
AutoSearchOrigin=Previous
Effects=Eff_SearchArea(TargetCell,ContactArea,Blast)
",
            prefix.replace("Radius=2.5", "Radius=0.4")
        );
        let mut f = with_rules(&ini);
        for _ in 0..20 {
            f.sim.step(&[]).unwrap();
        }
        assert_eq!(f.sim.health(f.deck), Some((60, 100)), "first input {first}");
        assert_eq!(f.sim.health(f.under), Some((100, 100)));
    }
}

#[test]
fn available_translation_rechecks_occupants_and_preserves_the_source_surface() {
    let (base, _) = RULES.split_once("CastSteps=").unwrap();
    let rules=format!("{}CastSteps=Pick,Move
[CastStep:Pick]
Input=Cell
[CastStep:Move]
Input=Cell
CaptureArea=ContactArea
CaptureOrigin=Previous
Effects=Eff_SearchArea(PreviousCell,ContactArea,Blast),Eff_Relocate(TargetGroup,TargetCell,Available)
",base.replace("Radius=2.5","Radius=1.1"));
    let mut f = with_rules(&rules);
    cast(&mut f, deck(3));
    let late = spawn_deck(
        &mut f.sim,
        &f.symbols,
        "DeckVictim",
        CellCoord { x: 2, y: 1 },
    );
    confirm(&mut f, AbilityTarget::Cell(CellCoord { x: 4, y: 1 }));
    assert_eq!(f.sim.health(f.under), Some((100, 100)));
    for id in [late, f.deck] {
        assert_eq!(f.sim.health(id), Some((60, 100)));
    }
    assert_eq!(f.sim.spatial_pose(late).unwrap().surface_id, 7);
    assert_eq!(f.sim.spatial_pose(f.deck).unwrap().surface_id, 0);
    assert_eq!(
        f.sim.position(f.deck),
        Some(center(CellCoord { x: 4, y: 1 }))
    );
}

#[test]
fn delayed_death_replacement_keeps_the_surface_and_never_reuses_the_old_handle() {
    let rules = RULES
        .replace("Target,40", "Target,100")
        .replace("Radius=2.5", "Radius=0.4")
        + "
[Event:Fatal]
Event=OnDeath
Global=yes
Condition=Cond_HitBy(Blast)
Effect=Eff_TransformEntity(Self,Shell)
[Entity:Shell]
SubCellSlots=3
Events=Delay,Complete
[Event:Delay]
Event=OnSpawn
Effect=Eff_ResetTimer(Self,Complete,3)
[Event:Complete]
Event=OnCustomSignal(Complete)
Effect=Eff_TransformEntity(Self,Restored)
[Entity:Restored]
SubCellSlots=3
Vitality.MaxHP=150
";
    let mut f = with_rules(&rules);
    let height = f.sim.spatial_pose(f.deck).unwrap().z;
    cast(&mut f, deck(3));
    let mut previous = f.deck;
    for name in ["Shell", "Restored"] {
        assert_eq!(f.sim.template(previous), None);
        let ids: Vec<_> = f
            .sim
            .entities()
            .filter(|&e| f.sim.template(e) == f.symbols.template(name))
            .collect();
        assert_eq!(ids.len(), 1, "{name} {:?}", f.sim.diagnostics());
        let id = ids[0];
        assert_ne!(id, previous);
        let pose = f.sim.spatial_pose(id).unwrap();
        assert_eq!(pose.surface_id, 7);
        assert_eq!(pose.z, height);
        assert_eq!(pose.position.cell_floor(), CellCoord { x: 3, y: 1 });
        assert_eq!(f.sim.health(f.under), Some((100, 100)));
        previous = id;
        for _ in 0..3 {
            f.sim.step(&[]).unwrap();
        }
    }
}

#[test]
fn terrain_mismatch_can_be_nonlethal_and_cannot_remove_a_lease_during_commit() {
    use engine_schema::CastStepId;
    use engine_sim::{
        AbilityEffectSite, PresentationEvent, RuntimeUnsupportedEffect, RuntimeUnsupportedReason,
    };
    let (base, _) = RULES.split_once("CastSteps=").unwrap();
    let rules = format!(
        "{}CastSteps=Pick,Move
[CastStep:Pick]
Input=Cell
[CastStep:Move]
Input=Cell
CaptureArea=ContactArea
CaptureOrigin=Previous
Effects=Eff_Relocate(TargetGroup,TargetCell,Available,OnTerrainMismatch=Blast)
[SurfaceSpan:Pool]
SurfaceId=8
From=3,2
To=3,2
Height=1
LandType=Water
",
        base.replace("Radius=2.5", "Radius=0.4")
    );
    let mut f = with_rules(&rules);
    f.sim.set_presentation_enabled(true);
    cast(&mut f, deck(3));
    let cell = CellCoord { x: 3, y: 2 };
    confirm(
        &mut f,
        AbilityTarget::Surface(SurfaceTarget {
            node: SurfaceNode {
                cell,
                surface: SurfaceId(8),
            },
            position: center(cell),
        }),
    );
    assert_eq!(f.sim.health(f.deck), Some((60, 100)));
    assert_eq!(f.sim.health(f.under), Some((100, 100)));
    let pose = f.sim.spatial_pose(f.deck).unwrap();
    assert_eq!(pose.surface_id, 7);
    assert_eq!(pose.position, center(CellCoord { x: 3, y: 1 }));
    assert!(f.sim.presentation_events().iter().any(|e| matches!(e,
        PresentationEvent::DamageApplied{entity,pose:Some(hit),..} if *entity==f.deck && *hit==pose
    )));
    let invalid = rules.replace(
        "Eff_DealDamage(Target,40,Warhead=Blast)",
        "Eff_DestroyEntity(Target)",
    );
    let c = compile_ini("invalid-relocation.ini", &invalid).unwrap();
    let ability = c.symbols.ability("Pulse").unwrap();
    let error = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .unwrap();
    assert!(
        error.details.iter().any(|detail| matches!(detail.reason,
            RuntimeUnsupportedReason::AbilityEffect(id,AbilityEffectSite::CastStep(CastStepId(_)),
                RuntimeUnsupportedEffect::Operation{named:Some(_),..}) if id==ability
        )),
        "{error:?}"
    );
}

#[test]
fn unavailable_tail_does_not_vacate_source_for_the_next_offset() {
    let (base, _) = RULES.split_once("CastSteps=").unwrap();
    let rules = format!(
        "{}CastSteps=Pick,Move
[CastStep:Pick]
Input=Cell
[CastStep:Move]
Input=Cell
CaptureArea=ContactArea
CaptureOrigin=Previous
Effects=Eff_Relocate(TargetGroup,TargetCell,Available)
",
        base.replace("Radius=2.5", "Radius=1.1")
    );
    let mut f = with_rules(&rules);
    let rear = spawn_deck(
        &mut f.sim,
        &f.symbols,
        "DeckVictim",
        CellCoord { x: 2, y: 1 },
    );
    let blocker = spawn_deck(
        &mut f.sim,
        &f.symbols,
        "DeckVictim",
        CellCoord { x: 4, y: 1 },
    );
    cast(&mut f, deck(2));
    confirm(&mut f, deck(3));
    for (id, x) in [(rear, 2), (f.deck, 3), (blocker, 4)] {
        assert_eq!(f.sim.position(id), Some(center(CellCoord { x, y: 1 })));
    }
    let invalid = rules
        .replace("CaptureArea=ContactArea", "")
        .replace("CaptureOrigin=Previous", "");
    assert!(compile_ini("no-group.ini", &invalid).is_err());
    let invalid = rules.replacen("Input=Cell", "Input=Entity", 1).replace(
        "Effects=Eff_Relocate",
        "Effects=Eff_SearchArea(PreviousCell,ContactArea,Blast),Eff_Relocate",
    );
    assert!(compile_ini("previous-entity.ini", &invalid).is_err());
}
