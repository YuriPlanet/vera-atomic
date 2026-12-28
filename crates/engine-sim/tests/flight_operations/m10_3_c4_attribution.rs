// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C4: nested destruct/cargo loss attribution, rescue survivors and
//! recipient priority (open carrier, qualified gunner, untrainable missile).
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, IniLayer, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, Position, ScopeTarget, Sim,
};

const LAYER: &str = r#"
[Tag:C4AirHunter]
[Tag:C4GroundHunter]
[Tag:C4PreyTarget]

[Entity:C4Executioner]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=32
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4AirHunter
Events=C4ExecuteAir

[Event:C4ExecuteAir]
Event=OnSpawn
Effect=Eff_SearchArea(Self,C4AirRange,C4ExecuteHit)

[SearchArea:C4AirRange]
Radius=32
MaxTargets=1
TargetFilter=C4AirFilter

[Filter:C4AirFilter]
AllowRelation=Enemy
RequireTags=Combat_AirTarget

[Entity:C4GroundExecutioner]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=32
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4GroundHunter
Events=C4ExecuteGround

[Event:C4ExecuteGround]
Event=OnSpawn
Effect=Eff_SearchArea(Self,C4GroundRange,C4ExecuteHit)

[SearchArea:C4GroundRange]
Radius=32
MaxTargets=1
TargetFilter=C4GroundFilter

[Filter:C4GroundFilter]
AllowRelation=Self,Ally,Enemy
RequireTags=Transport_TroopCarrier

[Effect:C4ExecuteHit]
Op=Eff_DealDamage(Target,10000)

[Entity:C4Prey]
Vitality.MaxHP=10
Vitality.Armor=None
Vision.Radius=1
Tags=Combat_Unit,Match_Asset,C4PreyTarget
Events=C4PreyPrice

[Event:C4PreyPrice]
Event=OnSpawn
Effect=Eff_SetCounter(Self,Economy_StandardPrice,200)

[Filter:C4OpenCarrierFilter]
AllowRelation=Self,Ally,Enemy
RequireTags=Garrison_OpenCarrier

[CastStep:C4SeizeHostTarget]
Input=Entity
Context=yes
Approach=Adjacent
TargetFilter=C4OpenCarrierFilter
Effects=Eff_TransferOwner(Target,CasterHouse)

[Ability:C4SeizeHost]
TriggerMode=Active
CastSteps=C4SeizeHostTarget

[Entity:C4Captor]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=C4SeizeHost

[Entity:C4PlainCarrier]
Vitality.MaxHP=1000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5),YRVehicleSlot(Size=6)
Container.Capacity=5
Container.SizeLimit=2
Container.FireFromHost=yes
Container.RangeBonus=2
Tags=Combat_Machine,Transport_TroopCarrier,Garrison_OpenCarrier

[Locomotor:C4DroneArc]
Mode=Ballistic
Arc.Frames=4
Arc.Height=1

[Entity:C4LaunchPlatform]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=Combat_Unit,Match_Asset
Abilities=C4DroneLaunch

[SearchArea:C4PlatformRange]
Radius=12
TargetFilter=C4PreyEnemy

[Filter:C4PreyEnemy]
AllowRelation=Enemy
RequireTags=Combat_Unit,Match_Asset,C4PreyTarget

[Ability:C4DroneLaunch]
TriggerMode=Auto
SearchArea=C4PlatformRange
Cooldown=1000
Effects=Eff_SpawnEntity(C4Drone)

[Entity:C4Drone]
Locomotor=C4DroneArc
Events=C4DroneBorn

[Event:C4DroneBorn]
Event=OnSpawn
Effect=Eff_SearchArea(Self,C4DroneArea,C4DroneHit)

[SearchArea:C4DroneArea]
Radius=16
Layer=Ground
MaxTargets=1
TargetFilter=C4PreyEnemy

[Effect:C4DroneHit]
Op=Eff_DealDamage(Target,100)
"#;

fn scenario_with(blocked: &[CellCoord], alliances: [u32; 3]) -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "c4-attribution.ini",
        text: LAYER,
    });
    let compiled = compile_layers(&layers).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| {
                let at = CellCoord { x, y };
                (
                    at,
                    TerrainCell {
                        blocked: blocked.contains(&at),
                        ..terrain
                    },
                )
            })
        })
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: alliances[0],
            },
            HouseSetup {
                side: 5,
                alliance: alliances[1],
            },
            HouseSetup {
                side: 5,
                alliance: alliances[2],
            },
        ],
        map,
        &InitialScene::default(),
        &[],
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn scenario(blocked: &[CellCoord]) -> (Sim, engine_schema::Symbols) {
    scenario_with(blocked, [0, 1, 2])
}

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: center(at),
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn request_targeted(
    sim: &mut Sim,
    house: HouseId,
    caster: EntityId,
    ability: AbilityId,
    target: EntityId,
) -> bool {
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let Some(cast) = sim
        .cast_sessions(caster)
        .into_iter()
        .find(|session| session.ability == ability)
        .map(|session| session.id)
    else {
        return false;
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    true
}

fn load(sim: &mut Sim, house: HouseId, host: EntityId, passenger: EntityId) -> bool {
    if sim.position(passenger).is_none() {
        return true;
    }
    let Some(ability) = sim.context_cast(house, passenger, host) else {
        return false;
    };
    if !request_targeted(sim, house, passenger, ability, host) {
        return false;
    }
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_none() {
            return true;
        }
    }
    false
}

fn pick_up_sling(sim: &mut Sim, house: HouseId, hind: EntityId, vehicle: EntityId) -> bool {
    let Some(ability) = sim.context_cast(house, hind, vehicle) else {
        return false;
    };
    if !request_targeted(sim, house, hind, ability, vehicle) {
        return false;
    }
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.spatial_pose(vehicle).is_some()
            && sim.spatial_pose(vehicle) == sim.spatial_pose(hind)
            && sim.cast_sessions(hind).is_empty()
        {
            return true;
        }
    }
    false
}

fn slung(sim: &Sim, hind: EntityId, vehicle: EntityId) -> bool {
    sim.spatial_pose(vehicle).is_some() && sim.spatial_pose(vehicle) == sim.spatial_pose(hind)
}

fn wait_landed(sim: &mut Sim, entity: EntityId, at: CellCoord, frames: usize) -> bool {
    for _ in 0..frames {
        sim.step(&[]).unwrap();
        if sim
            .spatial_pose(entity)
            .is_some_and(|pose| pose.position.cell_floor() == at && pose.z.to_bits() == 0)
        {
            return true;
        }
    }
    false
}

fn ring(center: CellCoord) -> Vec<CellCoord> {
    let mut cells = Vec::new();
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx != 0 || dy != 0 {
                cells.push(CellCoord {
                    x: center.x + dx,
                    y: center.y + dy,
                });
            }
        }
    }
    cells
}

fn xp(sim: &Sim, symbols: &engine_schema::Symbols, entity: EntityId) -> Option<i64> {
    sim.counter(
        ScopeTarget::Entity(entity),
        symbols.counter("Rank_Experience").unwrap(),
    )
}

fn price(sim: &Sim, symbols: &engine_schema::Symbols, entity: EntityId) -> Option<i64> {
    sim.counter(
        ScopeTarget::Entity(entity),
        symbols.counter("Economy_StandardPrice").unwrap(),
    )
}

fn counter_add(
    sim: &mut Sim,
    symbols: &engine_schema::Symbols,
    entity: EntityId,
    name: &str,
    delta: i64,
) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: symbols.counter(name).unwrap(),
        delta,
    }])
    .unwrap();
}

/// Build HIND + ten GI, sling a BFRT carrying five GI, and land the stack on a
/// one-cell island so Transport_RescueContents cannot release any passenger.
fn nested_hind_stack(
    sim: &mut Sim,
    symbols: &engine_schema::Symbols,
    sling: bool,
) -> (EntityId, Vec<EntityId>, EntityId, Vec<EntityId>) {
    let house = HouseId(0);
    let hind_t = symbols.template("HIND").unwrap();
    let gi_t = symbols.template("E1").unwrap();
    let bfrt_t = symbols.template("BFRT").unwrap();
    let hind = spawn(sim, hind_t, 0, CellCoord { x: 4, y: 16 });
    let mut crew = Vec::new();
    for at in [
        CellCoord { x: 3, y: 15 },
        CellCoord { x: 4, y: 15 },
        CellCoord { x: 5, y: 15 },
        CellCoord { x: 3, y: 16 },
        CellCoord { x: 5, y: 16 },
        CellCoord { x: 3, y: 17 },
        CellCoord { x: 4, y: 17 },
        CellCoord { x: 5, y: 17 },
        CellCoord { x: 2, y: 16 },
        CellCoord { x: 6, y: 16 },
    ] {
        let gi = spawn(sim, gi_t, 0, at);
        assert!(
            load(sim, house, hind, gi),
            "HIND should load GI: {:?}",
            sim.ability_diagnostics()
        );
        crew.push(gi);
    }
    assert_eq!(sim.container_templates(hind).count(), 10);

    let bfrt = spawn(sim, bfrt_t, 0, CellCoord { x: 10, y: 16 });
    let mut inner = Vec::new();
    for _ in 0..5 {
        let gi = spawn(sim, gi_t, 0, CellCoord { x: 9, y: 15 });
        assert!(
            load(sim, house, bfrt, gi),
            "BFRT should load GI: {:?}",
            sim.ability_diagnostics()
        );
        inner.push(gi);
    }
    assert_eq!(sim.container_templates(bfrt).count(), 5);
    if sling {
        assert!(
            pick_up_sling(sim, house, hind, bfrt),
            "HIND should sling loaded BFRT: {:?}",
            sim.ability_diagnostics()
        );
        assert!(slung(sim, hind, bfrt));
    }
    (hind, crew, bfrt, inner)
}

#[test]
fn pack_nested_17_loss_sum_and_safe_sling_detach_11() {
    let stranded = CellCoord { x: 20, y: 20 };
    let blocked = ring(stranded);
    let house = HouseId(0);

    // Full stack: HIND 1000 + BFRT 2000 + fifteen GI 200 each = 6000.
    {
        let (mut sim, symbols) = scenario(&blocked);
        let (hind, crew, bfrt, inner) = nested_hind_stack(&mut sim, &symbols, true);
        assert_eq!(price(&sim, &symbols, hind), Some(1000));
        assert_eq!(price(&sim, &symbols, bfrt), Some(2000));
        assert!(
            crew.iter()
                .chain(inner.iter())
                .all(|&id| price(&sim, &symbols, id) == Some(200))
        );
        sim.step(&[Command::Move {
            house,
            entities: vec![hind],
            target: stranded,
            append: false,
        }])
        .unwrap();
        assert!(
            wait_landed(&mut sim, hind, stranded, 400),
            "HIND should land on the island: {:?}",
            sim.diagnostics()
        );
        assert!(slung(&sim, hind, bfrt));
        assert_eq!(sim.container_templates(hind).count(), 10);
        assert_eq!(sim.container_templates(bfrt).count(), 5);

        let executioner = spawn(
            &mut sim,
            symbols.template("C4Executioner").unwrap(),
            1,
            CellCoord { x: 20, y: 15 },
        );
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(hind));
        assert!(!sim.is_alive(bfrt));
        assert!(crew.iter().chain(inner.iter()).all(|&id| !sim.is_alive(id)));
        assert_eq!(
            xp(&sim, &symbols, executioner),
            Some(6000),
            "all 17 real losses must be attributed once"
        );
    }

    // Safe detach of the slung BFRT leaves 11 losses: HIND + ten GI = 3000.
    {
        let (mut sim, symbols) = scenario(&blocked);
        let (hind, crew, bfrt, inner) = nested_hind_stack(&mut sim, &symbols, true);
        sim.step(&[Command::RequestAbility {
            house,
            caster: hind.into(),
            ability: symbols.ability("Ability_ExitSling").unwrap(),
        }])
        .unwrap();
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert!(
            !slung(&sim, hind, bfrt),
            "Ability_ExitSling must release BFRT"
        );
        assert!(sim.is_alive(bfrt));
        assert_eq!(sim.container_templates(bfrt).count(), 5);

        sim.step(&[Command::Move {
            house,
            entities: vec![hind],
            target: stranded,
            append: false,
        }])
        .unwrap();
        assert!(
            wait_landed(&mut sim, hind, stranded, 400),
            "HIND should land on the island: {:?}",
            sim.diagnostics()
        );
        let executioner = spawn(
            &mut sim,
            symbols.template("C4Executioner").unwrap(),
            1,
            CellCoord { x: 20, y: 15 },
        );
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(hind));
        assert!(crew.iter().all(|&id| !sim.is_alive(id)));
        assert!(sim.is_alive(bfrt));
        assert!(inner.iter().all(|&id| sim.is_alive(id)));
        assert_eq!(
            xp(&sim, &symbols, executioner),
            Some(3000),
            "safe BFRT detach leaves only HIND and ten GI losses"
        );
    }
}

#[test]
fn pack_rescue_survivor_excluded_and_host_alliance_checked_per_loss() {
    // Open ground: Transport_RescueContents releases the GI before retirement; the dead
    // BFRT alone is credited (no synthetic death for the survivor).
    {
        let (mut sim, symbols) = scenario(&[]);
        let house = HouseId(0);
        let bfrt = spawn(
            &mut sim,
            symbols.template("BFRT").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let crew = spawn(
            &mut sim,
            symbols.template("E1").unwrap(),
            0,
            CellCoord { x: 11, y: 10 },
        );
        assert!(load(&mut sim, house, bfrt, crew));
        assert_eq!(sim.container_templates(bfrt).count(), 1);
        let executioner = spawn(
            &mut sim,
            symbols.template("C4GroundExecutioner").unwrap(),
            1,
            CellCoord { x: 18, y: 10 },
        );
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(bfrt));
        assert!(
            sim.is_alive(crew),
            "Transport_RescueContents must save the crew"
        );
        assert!(sim.position(crew).is_some());
        assert_eq!(
            xp(&sim, &symbols, executioner),
            Some(2000),
            "survivor must not be counted as a loss"
        );
    }

    // Host BFRT is captured by the shooter's ally while retaining an enemy GI.
    // The allied host grants no XP; the hostile passenger still grants 200.
    {
        let host_at = CellCoord { x: 10, y: 10 };
        let open_neighbor = CellCoord { x: 11, y: 10 };
        let mut blocked = ring(host_at);
        blocked.retain(|&cell| cell != open_neighbor);
        let (mut sim, symbols) = scenario_with(&blocked, [0, 1, 1]);
        let house0 = HouseId(0);
        let bfrt = spawn(&mut sim, symbols.template("BFRT").unwrap(), 0, host_at);
        let crew = spawn(&mut sim, symbols.template("E1").unwrap(), 0, open_neighbor);
        assert!(load(&mut sim, house0, bfrt, crew));
        let captor = spawn(
            &mut sim,
            symbols.template("C4Captor").unwrap(),
            2,
            open_neighbor,
        );
        let seize = symbols.ability("C4SeizeHost").unwrap();
        assert!(request_targeted(&mut sim, HouseId(2), captor, seize, bfrt));
        for _ in 0..30 {
            if sim.owner(bfrt) == Some(HouseId(2)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.owner(bfrt), Some(HouseId(2)));
        assert_eq!(sim.owner(crew), Some(HouseId(0)));
        // Keep the exit neighbor occupied so the GI cannot be rescued.
        assert!(sim.is_alive(captor));
        let executioner = spawn(
            &mut sim,
            symbols.template("C4GroundExecutioner").unwrap(),
            1,
            CellCoord { x: 10, y: 5 },
        );
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(bfrt));
        assert!(!sim.is_alive(crew), "blocked crew is lost with the host");
        assert_eq!(
            xp(&sim, &symbols, executioner),
            Some(200),
            "allied host is rejected while the enemy passenger is still credited"
        );
    }
}

#[test]
fn port_gunner_prefers_trainable_open_carrier_and_falls_back_to_gunner() {
    // Real BFRT is trainable (RankProgression.Counter=Rank_Experience): GI's kill is credited to
    // the open carrier, not the gunner.
    {
        let (mut sim, symbols) = scenario(&[]);
        let house = HouseId(0);
        let bfrt = spawn(
            &mut sim,
            symbols.template("BFRT").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("E1").unwrap(),
            0,
            CellCoord { x: 11, y: 10 },
        );
        assert!(load(&mut sim, house, bfrt, gi));
        sim.step(&[Command::Spawn {
            template: symbols.template("C4Prey").unwrap(),
            house: HouseId(1),
            position: center(CellCoord { x: 15, y: 10 }),
        }])
        .unwrap();
        for _ in 0..30 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(xp(&sim, &symbols, bfrt), Some(200));
        assert_eq!(xp(&sim, &symbols, gi), Some(0));
    }

    // Without promotion hooks on the carrier, the qualified GI is the fallback.
    {
        let (mut sim, symbols) = scenario(&[]);
        let house = HouseId(0);
        let carrier = spawn(
            &mut sim,
            symbols.template("C4PlainCarrier").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        let gi = spawn(
            &mut sim,
            symbols.template("E1").unwrap(),
            0,
            CellCoord { x: 11, y: 10 },
        );
        assert!(load(&mut sim, house, carrier, gi));
        sim.step(&[Command::Spawn {
            template: symbols.template("C4Prey").unwrap(),
            house: HouseId(1),
            position: center(CellCoord { x: 15, y: 10 }),
        }])
        .unwrap();
        for _ in 0..30 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(xp(&sim, &symbols, gi), Some(200));
        assert_eq!(xp(&sim, &symbols, carrier), Some(0));
    }
}

#[test]
fn untrainable_missile_child_falls_back_to_trainable_launch_platform() {
    let (mut sim, symbols) = scenario(&[]);
    let platform = spawn(
        &mut sim,
        symbols.template("C4LaunchPlatform").unwrap(),
        0,
        CellCoord { x: 10, y: 10 },
    );
    counter_add(&mut sim, &symbols, platform, "Economy_StandardPrice", 50);
    let rare = |sim: &Sim| {
        sim.counter(
            ScopeTarget::Entity(platform),
            symbols.counter("Rank_Experience").unwrap(),
        )
    };
    assert_eq!(rare(&sim), Some(0));
    spawn(
        &mut sim,
        symbols.template("C4Prey").unwrap(),
        1,
        CellCoord { x: 14, y: 10 },
    );
    for _ in 0..15 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.entities().any(|id| {
        sim.template(id) == Some(symbols.template("C4Prey").unwrap()) && sim.is_alive(id)
    }));
    assert_eq!(
        rare(&sim),
        Some(200),
        "missile child has no promotion hooks, so its trainable launcher is credited"
    );
    assert!(sim.has_tag(
        ScopeTarget::Entity(platform),
        symbols.tag("Rank_Veteran").unwrap()
    ));
}
