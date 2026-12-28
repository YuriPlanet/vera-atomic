// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C4: four-frame old projectiles, launch-time firepower, shooter loss,
//! slot reuse, ownership capture and legal direct/splash kill attribution.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, IniLayer, RuleSources, TemplateId, compile_layers};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, Position,
    PresentationEvent, ScopeTarget, Sim,
};

const LAYER: &str = r#"
[Tag:C4ShooterTag]
[Tag:C4Targetable]

[Counter:BuffSwitch]
Scope=Entity
Min=0
Max=1
Initial=0

[Status:C4Double]
Modifiers=WeaponDamage(2)

[Locomotor:C4Arc4]
Mode=Ballistic
Arc.Frames=4
Arc.Height=1

[Locomotor:C4Arc16]
Mode=Ballistic
Arc.Frames=16
Arc.Height=1

[Entity:C4Prey]
Vitality.MaxHP=20
Vitality.Armor=None
Vision.Radius=1
Tags=Combat_Unit,Match_Asset,C4Targetable
Events=C4PreyPrice

[Entity:C4ToughPrey]
Vitality.MaxHP=100
Vitality.Armor=None
Vision.Radius=1
Tags=Combat_Unit,Match_Asset,C4Targetable
Events=C4PreyPrice

[Event:C4PreyPrice]
Event=OnSpawn
Effect=Eff_SetCounter(Self,Economy_StandardPrice,200)

[Entity:C4Round]
Locomotor=C4Arc4
Events=C4RoundImpact,C4RoundTimeout

[Event:C4RoundImpact]
Event=OnReachTarget
Effect=C4DirectHit,Eff_DestroyEntity(Self)

[Effect:C4DirectHit]
Op=Eff_DealDamage(Target,20)

[Event:C4RoundTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)

[Entity:C4AreaRound]
Locomotor=C4Arc4
Events=C4AreaImpact,C4RoundTimeout

[Event:C4AreaImpact]
Event=OnReachTarget
Effect=Eff_SearchArea(Target,C4BlastArea,C4BlastHit),Eff_DestroyEntity(Self)

[SearchArea:C4BlastArea]
Radius=1
MaxTargets=8

[Effect:C4BlastHit]
Op=Eff_DealDamage(Target,20)

[Entity:C4SlowRound]
Locomotor=C4Arc16
Events=C4SlowImpact,C4RoundTimeout

[Event:C4SlowImpact]
Event=OnReachTarget
Effect=C4DirectHit,Eff_DestroyEntity(Self)

[Filter:C4EnemyFilter]
AllowRelation=Enemy
RequireTags=C4Targetable

[SearchArea:C4Range16]
Radius=16
TargetFilter=C4EnemyFilter

[Ability:C4DirectCannon]
TriggerMode=Auto
SearchArea=C4Range16
Cooldown=1000
Effects=Eff_SpawnEntity(C4Round)

[Ability:C4AreaCannon]
TriggerMode=Auto
SearchArea=C4Range16
Cooldown=1000
Effects=Eff_SpawnEntity(C4AreaRound)

[Ability:C4SlowCannon]
TriggerMode=Auto
SearchArea=C4Range16
Cooldown=1000
Effects=Eff_SpawnEntity(C4SlowRound)

[Entity:C4DirectShooter]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4ShooterTag
Abilities=C4DirectCannon

[Entity:C4AreaShooter]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4ShooterTag
Abilities=C4AreaCannon

[Entity:C4BuffedShooter]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice,BuffSwitch
Statuses=C4Double
Tags=C4ShooterTag
Events=RemoveDouble
Abilities=C4SlowCannon

[Event:RemoveDouble]
Event=OnCounterChanged(BuffSwitch)
Condition=Cond_ValueGTE(Counter(Self,BuffSwitch),1)
Effect=Eff_RemoveStatus(Self,C4Double)

[Entity:C4CapturedShooter]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4ShooterTag
Abilities=C4SlowCannon

[Entity:C4QuietReplacement]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=12
@Preset=YRInfantry(Motion=Motion_Foot)
RankProgression.Counter=Rank_Experience
Counters=Economy_StandardPrice
Tags=C4ShooterTag

[Filter:C4ShooterFilter]
AllowRelation=Self,Ally,Enemy
RequireTags=C4ShooterTag

[CastStep:C4TakeShooterTarget]
Input=Entity
Context=yes
Approach=Adjacent
TargetFilter=C4ShooterFilter
Effects=Eff_TransferOwner(Target,CasterHouse)

[Ability:C4TakeShooter]
TriggerMode=Active
CastSteps=C4TakeShooterTarget

[Entity:C4Captor]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=8
@Preset=YRInfantry(Motion=Motion_Foot)
Abilities=C4TakeShooter

[Entity:C4KillerExecutioner]
Vitality.MaxHP=1000
Vitality.Armor=None
Vision.Radius=32
@Preset=YRInfantry(Motion=Motion_Foot)
Events=C4KillShooterEvent

[Event:C4KillShooterEvent]
Event=OnSpawn
Effect=Eff_SearchArea(Self,C4KillShooterRange,C4KillShooterHit)

[SearchArea:C4KillShooterRange]
Radius=32
MaxTargets=1
TargetFilter=C4ShooterKillFilter

[Filter:C4ShooterKillFilter]
AllowRelation=Enemy
RequireTags=C4ShooterTag

[Effect:C4KillShooterHit]
Op=Eff_DealDamage(Target,10000)
"#;

fn scenario(alliances: [u32; 3]) -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(IniLayer {
        name: "c4-projectiles.ini",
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

fn xp(sim: &Sim, symbols: &engine_schema::Symbols, entity: EntityId) -> Option<i64> {
    sim.counter(
        ScopeTarget::Entity(entity),
        symbols.counter("Rank_Experience").unwrap(),
    )
}

fn fired(sim: &Sim, shooter: EntityId, ability: AbilityId) -> bool {
    sim.presentation_events().iter().any(|event| {
        matches!(
            event,
            PresentationEvent::WeaponFired {
                source,
                ability: fired_ability,
                ..
            } if *source == shooter && *fired_ability == ability
        )
    })
}

fn wait_launch(sim: &mut Sim, shooter: EntityId, ability: AbilityId, limit: usize) -> usize {
    if fired(sim, shooter, ability) {
        return 0;
    }
    for frame in 1..=limit {
        sim.step(&[]).unwrap();
        if fired(sim, shooter, ability) {
            return frame;
        }
    }
    panic!(
        "ability never launched: template={:?} owner={:?} alive={} ability_diag={:?} diag={:?}",
        sim.template(shooter),
        sim.owner(shooter),
        sim.is_alive(shooter),
        sim.ability_diagnostics(),
        sim.diagnostics()
    );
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

#[test]
fn four_frame_old_projectile_direct_and_legal_area_each_award_200() {
    for (shooter_name, ability_name) in [
        ("C4DirectShooter", "C4DirectCannon"),
        ("C4AreaShooter", "C4AreaCannon"),
    ] {
        let (mut sim, symbols) = scenario([0, 1, 2]);
        let shooter = spawn(
            &mut sim,
            symbols.template(shooter_name).unwrap(),
            0,
            CellCoord { x: 8, y: 10 },
        );
        counter_add(&mut sim, &symbols, shooter, "Economy_StandardPrice", 50);
        let ability = symbols.ability(ability_name).unwrap();
        let target = spawn(
            &mut sim,
            symbols.template("C4Prey").unwrap(),
            1,
            CellCoord { x: 12, y: 10 },
        );
        let launch = wait_launch(&mut sim, shooter, ability, 5);
        let mut hit = None;
        for frame in launch + 1..=launch + 10 {
            if !sim.is_alive(target) {
                hit = Some(frame - 1);
                break;
            }
            sim.step(&[]).unwrap();
            if !sim.is_alive(target) {
                hit = Some(frame);
                break;
            }
        }
        let hit = hit.expect("old projectile must land");
        assert_eq!(
            hit - launch,
            4,
            "{shooter_name}: Arc.Frames=4 must land after four frames"
        );
        assert_eq!(
            xp(&sim, &symbols, shooter),
            Some(200),
            "{shooter_name}: target price 200 credited exactly once"
        );
        assert!(
            sim.has_tag(
                ScopeTarget::Entity(shooter),
                symbols.tag("Rank_Veteran").unwrap()
            ),
            "{shooter_name}: price 50 shooter promotes after a 200 kill"
        );
    }
}

#[test]
fn launch_firepower_survives_buff_removal_and_shooter_death() {
    // Buff is removed while the shooter is still alive: hit must stay 20*2=40.
    {
        let (mut sim, symbols) = scenario([0, 1, 2]);
        let shooter = spawn(
            &mut sim,
            symbols.template("C4BuffedShooter").unwrap(),
            0,
            CellCoord { x: 8, y: 10 },
        );
        let ability = symbols.ability("C4SlowCannon").unwrap();
        let target = spawn(
            &mut sim,
            symbols.template("C4ToughPrey").unwrap(),
            1,
            CellCoord { x: 12, y: 10 },
        );
        let _launch = wait_launch(&mut sim, shooter, ability, 5);
        assert_eq!(sim.health(target), Some((100, 100)));
        counter_add(&mut sim, &symbols, shooter, "BuffSwitch", 1);
        let mut hp = None;
        for _ in 0..30 {
            if let Some((current, _)) = sim.health(target)
                && current < 100
            {
                hp = Some(current);
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(hp, Some(60), "removed buff must not re-read live firepower");
        assert!(sim.is_alive(shooter));
    }
    // Shooter is killed while the projectile is in flight: damage remains 40.
    {
        let (mut sim, symbols) = scenario([0, 1, 2]);
        let shooter = spawn(
            &mut sim,
            symbols.template("C4BuffedShooter").unwrap(),
            0,
            CellCoord { x: 8, y: 10 },
        );
        let ability = symbols.ability("C4SlowCannon").unwrap();
        let target = spawn(
            &mut sim,
            symbols.template("C4ToughPrey").unwrap(),
            1,
            CellCoord { x: 12, y: 10 },
        );
        let _launch = wait_launch(&mut sim, shooter, ability, 5);
        spawn(
            &mut sim,
            symbols.template("C4KillerExecutioner").unwrap(),
            1,
            CellCoord { x: 8, y: 14 },
        );
        assert!(!sim.is_alive(shooter), "executioner must kill the shooter");
        let mut hp = None;
        for _ in 0..30 {
            if let Some((current, _)) = sim.health(target)
                && current < 100
            {
                hp = Some(current);
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            hp,
            Some(60),
            "dead shooter must not cancel the in-flight 40 damage"
        );
    }
}

#[test]
fn despawn_and_slot_reuse_keeps_old_damage_but_skips_replacement_reward() {
    let (mut sim, symbols) = scenario([0, 1, 2]);
    let shooter = spawn(
        &mut sim,
        symbols.template("C4DirectShooter").unwrap(),
        0,
        CellCoord { x: 8, y: 10 },
    );
    counter_add(&mut sim, &symbols, shooter, "Economy_StandardPrice", 50);
    let ability = symbols.ability("C4DirectCannon").unwrap();
    let target = spawn(
        &mut sim,
        symbols.template("C4Prey").unwrap(),
        1,
        CellCoord { x: 12, y: 10 },
    );
    let launch = wait_launch(&mut sim, shooter, ability, 5);
    let replacement_t = symbols.template("C4QuietReplacement").unwrap();
    sim.step(&[
        Command::Despawn { entity: shooter },
        Command::Spawn {
            template: replacement_t,
            house: HouseId(0),
            position: center(CellCoord { x: 8, y: 10 }),
        },
    ])
    .unwrap();
    assert!(!sim.is_alive(shooter));
    let replacement = sim
        .entities()
        .find(|id| sim.template(*id) == Some(replacement_t))
        .expect("replacement shooter");
    assert_ne!(replacement, shooter);
    let mut hit = None;
    for frame in launch + 1..=launch + 10 {
        if !sim.is_alive(target) {
            hit = Some(frame);
            break;
        }
        sim.step(&[]).unwrap();
        if !sim.is_alive(target) {
            hit = Some(frame);
            break;
        }
    }
    assert!(
        hit.is_some(),
        "despawned shooter's projectile must still land"
    );
    assert_eq!(
        xp(&sim, &symbols, replacement),
        Some(0),
        "new slot occupant must not inherit the old projectile's reward"
    );
    assert_eq!(xp(&sim, &symbols, shooter), None);
}

fn capture_with(
    sim: &mut Sim,
    ability: AbilityId,
    house: HouseId,
    captor: EntityId,
    shooter: EntityId,
) -> bool {
    if !request_targeted(sim, house, captor, ability, shooter) {
        return false;
    }
    for _ in 0..10 {
        if sim.owner(shooter) == Some(house) {
            return true;
        }
        sim.step(&[]).unwrap();
    }
    sim.owner(shooter) == Some(house)
}

#[test]
fn captured_shooter_reward_follows_current_owner_and_recapture() {
    for (label, alliances, recapture, expected) in [
        ("hostile captor", [0, 1, 2], false, 200),
        ("friendly captor", [0, 1, 1], false, 0),
        ("recaptured", [0, 1, 2], true, 200),
    ] {
        let (mut sim, symbols) = scenario(alliances);
        let shooter = spawn(
            &mut sim,
            symbols.template("C4CapturedShooter").unwrap(),
            0,
            CellCoord { x: 10, y: 10 },
        );
        counter_add(&mut sim, &symbols, shooter, "Economy_StandardPrice", 50);
        let captor2 = spawn(
            &mut sim,
            symbols.template("C4Captor").unwrap(),
            2,
            CellCoord { x: 11, y: 10 },
        );
        let captor0 = recapture.then(|| {
            spawn(
                &mut sim,
                symbols.template("C4Captor").unwrap(),
                0,
                CellCoord { x: 9, y: 10 },
            )
        });
        let ability = symbols.ability("C4SlowCannon").unwrap();
        let target = spawn(
            &mut sim,
            symbols.template("C4Prey").unwrap(),
            1,
            CellCoord { x: 14, y: 10 },
        );
        let _launch = wait_launch(&mut sim, shooter, ability, 5);
        assert_eq!(sim.owner(shooter), Some(HouseId(0)));
        let seize = symbols.ability("C4TakeShooter").unwrap();
        assert!(
            capture_with(&mut sim, seize, HouseId(2), captor2, shooter),
            "{label}: captor 2 should take the shooter"
        );
        if let Some(captor0) = captor0 {
            assert!(
                capture_with(&mut sim, seize, HouseId(0), captor0, shooter),
                "{label}: original owner should recapture the shooter"
            );
        }
        let mut died = false;
        for _ in 0..40 {
            if !sim.is_alive(target) {
                died = true;
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(
            died,
            "{label}: in-flight projectile must still kill the target"
        );
        assert_eq!(
            xp(&sim, &symbols, shooter),
            Some(expected),
            "{label}: kill reward uses the ownership at impact"
        );
        assert_eq!(
            sim.owner(shooter),
            Some(HouseId(if recapture { 0 } else { 2 }))
        );
    }
}
