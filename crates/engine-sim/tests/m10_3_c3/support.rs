// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared M10-3 C3 test setup and helpers.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, IniLayer, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, Position,
    PresentationEvent, Sim,
};

pub(crate) const LAYER: &str = r#"
[Tag:HostPriority]

[Effect:C3Impact]
Op=Eff_DealDamage(Target,15,Warhead=SA)

[Counter:C3Wallet]
Scope=House
Min=0
Max=100000
Initial=1000

[Counter:FireSwitch]
Scope=Entity
Min=0
Max=1
Initial=0

[Status:FireLock]
Duration=1000

[Status:HostOffline]
Duration=1000000
Modifiers=AttackSpeed(0)

[Entity:C3AllyGunner]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=E1_Primary

[Filter:CarrierFilter]
RequireTags=Garrison_OpenCarrier

[CastStep:TakeHostTarget]
Input=Entity
Context=yes
Approach=Adjacent
TargetFilter=CarrierFilter
Effects=Eff_TransferOwner(Target,CasterHouse)

[Ability:TakeHost]
TriggerMode=Active
CastSteps=TakeHostTarget

[Entity:C3Captor]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=TakeHost

[Entity:C3Target]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=1
Tags=Combat_Unit,Match_Asset

[Entity:C3PriorityTarget]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=1
Tags=Combat_Unit,Match_Asset,HostPriority

[Entity:C3AirTarget]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=1
@Preset=YRAirUnit(Motion=Motion_LiftJUMPJET)
Tags=Combat_AirTarget

[Filter:HostPriorityFilter]
RequireTags=HostPriority,Combat_Unit

[SearchArea:C3Range6Priority]
Radius=6
TargetFilter=HostPriorityFilter

[SearchArea:C3Range1Ground]
Radius=1
TargetFilter=Filter_GroundCombatants

[Ability:C3FocusPrimary]
TriggerMode=Auto
SearchArea=C3Range6Priority
Cooldown=100
Effects=C3Impact,Eff_SearchArea(TargetCell,Area_DirectImpact,C3Impact)

[Entity:C3FocusCarrier]
Vitality.MaxHP=100000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5),YRVehicleSlot(Size=6)
Container.Capacity=5
Container.SizeLimit=2
Container.FireFromHost=yes
Container.RangeBonus=2
Tags=Combat_Machine,Transport_TroopCarrier,Garrison_OpenCarrier
Abilities=C3FocusPrimary

[SearchArea:C3Range6Air]
Radius=6
Layer=Air
TargetFilter=Filter_AirCombatants

[Ability:C3AirShot]
TriggerMode=Auto
SearchArea=C3Range6Air
Cooldown=20
Effects=C3Impact,Eff_SearchArea(TargetCell,Area_DirectImpact,C3Impact)

[Entity:C3Flak]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=C3AirShot

[Entity:C3ChargedGunner]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=C3ChargedShot

[Entity:C3PortGunner]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=C3PortShot
Counters=FireSwitch
Events=BoostClock

[Event:BoostClock]
Event=OnCounterChanged(FireSwitch)
Effect=Eff_SetModifier(Self,Self,RechargeSpeed,200%)

[Entity:C3SeatFiller]
Vitality.MaxHP=100000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)

[Event:LockFireGate]
Event=OnCounterChanged(FireSwitch)
Condition=Cond_ValueGTE(Counter(Self,FireSwitch),1)
Effect=Eff_ApplyStatus(Self,FireLock)

[Event:UnlockFireGate]
Event=OnCounterChanged(FireSwitch)
Condition=Cond_ValueLT(Counter(Self,FireSwitch),1)
Effect=Eff_RemoveStatus(Self,FireLock)

[Ability:C3CarrierDummy]
TriggerMode=Auto
SearchArea=C3Range1Ground
Cooldown=100
Effects=C3Impact

[Ability:C3ChargedShot]
TriggerMode=Auto
SearchArea=Area_Range4Ground
ChargeTime=4
Cooldown=20
CostMode=Prepay
Cost=C3Wallet(30)
Effects=C3Impact,Eff_SearchArea(TargetCell,Area_DirectImpact,C3Impact)

[Ability:C3PortShot]
TriggerMode=Auto
SearchArea=Area_Range4Ground
ChargeTime=60
Cooldown=20
CostMode=Prepay
Cost=C3Wallet(30)
Effects=C3Impact,Eff_SearchArea(TargetCell,Area_DirectImpact,C3Impact)

[Entity:C3AuthCarrier]
Vitality.MaxHP=100000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5),YRVehicleSlot(Size=6)
Container.Capacity=5
Container.SizeLimit=2
Container.FireFromHost=yes
Container.FireBlockedBy=FireLock
Container.AlternateFire=yes
Container.RangeBonus=2
Muzzle.FireFLH=220,0,130
AlternateFLH0=45,190,90
AlternateFLH1=45,-190,90
AlternateFLH2=-120,200,80
AlternateFLH3=-120,-200,80
AlternateFLH4=220,0,130
Tags=Combat_Machine,Transport_TroopCarrier,Garrison_OpenCarrier
Statuses=HostOffline
Counters=FireSwitch
Events=LockFireGate,UnlockFireGate
Abilities=C3CarrierDummy,Ability_ExitCarrier

[Entity:C3ShelterHost]
Vitality.MaxHP=100000
Vitality.Armor=Heavy
Vision.Radius=12
@Preset=YRGroundVehicle(Motion=Motion_Drive4Turn5),YRVehicleSlot(Size=6)
Container.Capacity=2
Container.SizeLimit=2
Container.FireFromHost=yes
Container.RangeBonus=2
Tags=Combat_Machine,Transport_TroopCarrier,Garrison_OpenCarrier,Garrison_VacantShelter
Abilities=C3CarrierDummy
"#;

pub(crate) fn position_cells(x: f64, y: f64) -> Position {
    Position {
        x: SimFixed::from_bits((x * 4_294_967_296.0).round() as i64),
        y: SimFixed::from_bits((y * 4_294_967_296.0).round() as i64),
    }
}

pub(crate) fn center(at: CellCoord) -> Position {
    position_cells(f64::from(at.x) + 0.5, f64::from(at.y) + 0.5)
}

pub(crate) fn scenario() -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "c3-permissions.ini",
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
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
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

pub(crate) fn spawn_at(
    sim: &mut Sim,
    template: TemplateId,
    house: u32,
    position: Position,
) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position,
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

pub(crate) fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: CellCoord) -> EntityId {
    spawn_at(sim, template, house, center(at))
}

pub(crate) fn request_targeted(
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

pub(crate) fn load(sim: &mut Sim, house: HouseId, host: EntityId, passenger: EntityId) -> bool {
    if sim.position(passenger).is_none() {
        return true;
    }
    let Some(ability) = sim.context_cast(house, passenger, host) else {
        return false;
    };
    if !request_targeted(sim, house, passenger, ability, host) {
        return false;
    }
    for _ in 0..160 {
        sim.step(&[]).unwrap();
        if sim.position(passenger).is_none() {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shot {
    pub(crate) source: EntityId,
    pub(crate) ability: AbilityId,
    pub(crate) target: Option<EntityId>,
    pub(crate) port: Option<u8>,
}

pub(crate) fn shots(sim: &Sim) -> Vec<Shot> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::WeaponFired {
                source,
                ability,
                target,
                port,
                ..
            } => Some(Shot {
                source: *source,
                ability: *ability,
                target: *target,
                port: *port,
            }),
            _ => None,
        })
        .collect()
}

pub(crate) fn step_shots(sim: &mut Sim, commands: &[Command]) -> Vec<Shot> {
    sim.step(commands).unwrap();
    shots(sim)
}

pub(crate) fn collect_shots(sim: &mut Sim, frames: usize) -> Vec<(usize, Shot)> {
    let mut all = Vec::new();
    for frame in 1..=frames {
        sim.step(&[]).unwrap();
        for shot in shots(sim) {
            all.push((frame, shot));
        }
    }
    all
}
