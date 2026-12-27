// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! B4 regression: cooldown keys, burst interval writes and uncommitted deferral.
//!
//! Pure INI, deterministic, no external assets. The plan table
//! (`docs/milestones/m10-ability-design.md` B4) is covered as follows:
//! - SCHP shared `CooldownKey`: the siege clock blocks the air weapon until the
//!   earliest shared deadline; an independent key lets the air weapon fire while
//!   the original cannon still waits for its own deadline.
//! - IFV burst: an effective intermediate shot writes the short inter-shot
//!   interval, so an interrupted burst keeps the shared key until that interval;
//!   the normal final shot writes the full reload cooldown.
//! - Uncommitted / rejected / deferred shots never write a deadline, and a
//!   deferred shot does not deduct the cooldown twice on retry.
//! - A new entity generation never inherits the previous cooldown row.
//! - Carrier-style five-shot burst with one ammo: the first effective shot
//!   consumes the single charge and the remaining shots continue; zero effective
//!   shots consume nothing.

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, CastPhase, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};

fn pos(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn test_map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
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
                .collect(),
        )
        .unwrap(),
    )
}

fn setup(ini: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("b4-cooldown-retry.ini", ini).unwrap();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        test_map(),
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, template: engine_schema::TemplateId, house: u32, x: i64, y: i64) {
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: pos(x, y),
    }])
    .unwrap();
}

fn advance_to(sim: &mut Sim, frame: u64) {
    while sim.frame() < frame {
        sim.step(&[]).unwrap();
    }
}

fn fired(sim: &Sim, counter: engine_schema::CounterId) -> i64 {
    sim.counter(ScopeTarget::House(HouseId(0)), counter)
        .unwrap_or(0)
}

fn wait_fired(sim: &mut Sim, counter: engine_schema::CounterId, expected: i64, frames: u64) {
    for _ in 0..frames {
        if fired(sim, counter) == expected {
            return;
        }
        sim.step(&[]).unwrap();
    }
    panic!(
        "expected fired={expected}, got {} at frame {}",
        fired(sim, counter),
        sim.frame()
    );
}

/// Issue a manual Active weapon order and select the entity target.
fn order_shot(
    sim: &mut Sim,
    caster: engine_sim::EntityId,
    ability: engine_schema::AbilityId,
    target: engine_sim::EntityId,
) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = {
        let mut cast = None;
        for _ in 0..20 {
            if let Some(session) = sim.cast_sessions(caster).first()
                && session.phase == CastPhase::WaitingForTarget
            {
                cast = Some(session.id);
                break;
            }
            sim.step(&[]).unwrap();
        }
        cast.expect("weapon cast reaches WaitingForTarget")
    };
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
}

fn request_ability(sim: &mut Sim, caster: engine_sim::EntityId, ability: engine_schema::AbilityId) {
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
}

const COMMON: &str = "\
[Tag:Victim]\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=32\nInitial=0\n\
[Entity:Target]\nTags=Victim\nVitality.MaxHP=1000\n\
[Event:Fired]\nEvent=OnFire\nCondition=Cond_HasTag(Target,Victim)\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=8\n";

const PICK_STEP: &str = "\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";

/// The shared key anchor is a real ability id; it need not be mounted.
const SHARED_CLOCK: &str = "[Ability:Clock]\nCooldown=100\n";

#[test]
fn schp_shared_cooldown_key_holds_both_weapons_until_earliest_deadline() {
    let ini = format!(
        "{COMMON}{SHARED_CLOCK}\
[Entity:Caster]\nAbilities=Siege,Air\nEvents=Fired\n\
[Ability:Siege]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=100\nCooldownKey=Clock\nCastSteps=Pick\n\
[Ability:Air]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=100\nCooldownKey=Clock\nCastSteps=Pick\n\
{PICK_STEP}"
    );
    let (mut sim, symbols) = setup(&ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let siege = symbols.ability("Siege").unwrap();
    let air = symbols.ability("Air").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let caster = sim.entities().next().unwrap();
    let target = sim.entities().nth(1).unwrap();

    // Plan frame 100: siege cannon fires and writes the shared deadline 200.
    advance_to(&mut sim, 99);
    order_shot(&mut sim, caster, siege, target);
    wait_fired(&mut sim, fired_c, 1, 12);
    let siege_due = sim
        .ability_cooldown_until(caster, siege)
        .expect("siege writes its deadline");
    assert_eq!(siege_due, sim.frame() + 100);
    assert_eq!(
        sim.ability_cooldown_until(caster, air),
        Some(siege_due),
        "shared CooldownKey makes the air weapon see the same deadline"
    );

    // Plan frame 140: the air weapon must not fire while the shared key is held.
    advance_to(&mut sim, siege_due - 60);
    request_ability(&mut sim, caster, air);
    sim.step(&[]).unwrap();
    assert_eq!(fired(&sim, fired_c), 1, "shared key blocks the air weapon");
    assert_eq!(
        sim.ability_cooldown_until(caster, air),
        Some(siege_due),
        "blocked air attempt must not rewrite the shared deadline"
    );

    // The deadline persists under the original key even though the air weapon
    // was never mounted/fired in this round.
    advance_to(&mut sim, siege_due - 1);
    assert_eq!(
        sim.ability_cooldown_until(caster, siege),
        Some(siege_due),
        "deadline still counted on the frame before expiry"
    );
    advance_to(&mut sim, siege_due);
    assert_eq!(
        sim.ability_cooldown_until(caster, siege),
        None,
        "shared key expires at the earliest deadline"
    );
    order_shot(&mut sim, caster, siege, target);
    wait_fired(&mut sim, fired_c, 2, 12);
}

#[test]
fn schp_independent_keys_let_air_fire_while_original_cannon_waits() {
    let ini = format!(
        "{COMMON}\
[Entity:Caster]\nAbilities=Siege,Air\nEvents=Fired\n\
[Ability:Siege]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=100\nCastSteps=Pick\n\
[Ability:Air]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=100\nCastSteps=Pick\n\
{PICK_STEP}"
    );
    let (mut sim, symbols) = setup(&ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let siege = symbols.ability("Siege").unwrap();
    let air = symbols.ability("Air").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let caster = sim.entities().next().unwrap();
    let target = sim.entities().nth(1).unwrap();

    advance_to(&mut sim, 99);
    order_shot(&mut sim, caster, siege, target);
    wait_fired(&mut sim, fired_c, 1, 12);
    let siege_due = sim.ability_cooldown_until(caster, siege).unwrap();
    assert_eq!(siege_due, sim.frame() + 100);

    // Independent air key: the air weapon can fire ~40 frames later while the
    // original siege key still runs to its own deadline.
    advance_to(&mut sim, siege_due - 60);
    order_shot(&mut sim, caster, air, target);
    wait_fired(&mut sim, fired_c, 2, 12);
    let air_due = sim.ability_cooldown_until(caster, air).unwrap();
    assert_eq!(air_due, sim.frame() + 100);
    assert_eq!(
        sim.ability_cooldown_until(caster, siege),
        Some(siege_due),
        "the original cannon deadline is untouched by the independent air key"
    );

    // Switching back to the original cannon still waits until its deadline.
    request_ability(&mut sim, caster, siege);
    sim.step(&[]).unwrap();
    assert_eq!(
        fired(&sim, fired_c),
        2,
        "siege still blocked before its deadline"
    );
    assert_eq!(sim.ability_cooldown_until(caster, siege), Some(siege_due));

    advance_to(&mut sim, siege_due);
    assert_eq!(sim.ability_cooldown_until(caster, siege), None);
    order_shot(&mut sim, caster, siege, target);
    wait_fired(&mut sim, fired_c, 3, 12);
}

#[test]
fn ifv_interrupted_burst_keeps_short_interval_deadline() {
    let ini = format!(
        "{COMMON}\
[Entity:Caster]\nAbilities=IFV\nEvents=Fired\n\
[Ability:IFV]\nTriggerMode=Active\nSearchArea=Aim\nBurst=2\nBurstDelay=4\nCooldown=50\nCastSteps=Pick\n\
{PICK_STEP}"
    );
    let (mut sim, symbols) = setup(&ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let ifv = symbols.ability("IFV").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let caster = sim.entities().next().unwrap();
    let target = sim.entities().nth(1).unwrap();

    // First effective shot writes the short inter-shot interval (4 frames).
    sim.set_presentation_enabled(true);
    order_shot(&mut sim, caster, ifv, target);
    wait_fired(&mut sim, fired_c, 1, 12);
    let feedback = |s: &Sim| {
        s.operation_feedback(HouseId(0))
            .map(|u| u.phase)
            .collect::<Vec<_>>()
    };
    assert_eq!(feedback(&sim), [engine_sim::OperationPhase::FirstEffect]);
    let first_frame = sim.frame();
    let short_due = sim.ability_cooldown_until(caster, ifv).unwrap();
    assert_eq!(short_due, first_frame + 4);

    // 失靶 one frame later cancels the un-fired burst portion; the deadline
    // written by the effective first shot survives.
    sim.step(&[Command::Despawn { entity: target }]).unwrap();
    advance_to(&mut sim, short_due - 2);
    assert_eq!(
        fired(&sim, fired_c),
        1,
        "interrupted burst must not fire the remainder"
    );
    assert_eq!(
        sim.ability_cooldown_until(caster, ifv),
        Some(short_due),
        "interrupt must not clear the committed short interval"
    );

    // At the frame before the short interval elapses the same key rejects a
    // new order (the request step lands on short_due - 1).
    request_ability(&mut sim, caster, ifv);
    assert_eq!(sim.frame(), short_due - 1);
    assert_eq!(fired(&sim, fired_c), 1);
    assert_eq!(sim.ability_cooldown_until(caster, ifv), Some(short_due));

    // Earliest re-fire is exactly the short interval.
    advance_to(&mut sim, short_due);
    assert_eq!(sim.ability_cooldown_until(caster, ifv), None);
    spawn(&mut sim, target_t, 1, 4, 1);
    let fresh_target = sim.entities().last().unwrap();
    order_shot(&mut sim, caster, ifv, fresh_target);
    wait_fired(&mut sim, fired_c, 2, 12);
}

#[test]
fn ifv_normal_final_shot_writes_full_reload_cooldown() {
    let ini = format!(
        "{COMMON}\
[Entity:Caster]\nAbilities=IFV\nEvents=Fired\n\
[Ability:IFV]\nTriggerMode=Active\nSearchArea=Aim\nBurst=2\nBurstDelay=4\nCooldown=50\nCastSteps=Pick\n\
{PICK_STEP}"
    );
    let (mut sim, symbols) = setup(&ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let ifv = symbols.ability("IFV").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let caster = sim.entities().next().unwrap();
    let target = sim.entities().nth(1).unwrap();

    sim.set_presentation_enabled(true);
    order_shot(&mut sim, caster, ifv, target);
    wait_fired(&mut sim, fired_c, 1, 12);
    let feedback = |s: &Sim| {
        s.operation_feedback(HouseId(0))
            .map(|u| u.phase)
            .collect::<Vec<_>>()
    };
    assert_eq!(feedback(&sim), [engine_sim::OperationPhase::FirstEffect]);
    let first_frame = sim.frame();
    assert_eq!(
        sim.ability_cooldown_until(caster, ifv),
        Some(first_frame + 4),
        "intermediate shot writes the short interval"
    );

    // The burst completes normally: the second (final) shot lands at +4 and
    // the full reload cooldown (50) is written from that frame.
    wait_fired(&mut sim, fired_c, 2, 12);
    assert_eq!(
        feedback(&sim),
        [engine_sim::OperationPhase::Completed],
        "only the first round publishes FirstEffect"
    );
    let final_frame = sim.frame();
    let full_due = sim.ability_cooldown_until(caster, ifv).unwrap();
    assert_eq!(final_frame, first_frame + 4);
    assert_eq!(full_due, final_frame + 50);

    advance_to(&mut sim, full_due - 1);
    request_ability(&mut sim, caster, ifv);
    sim.step(&[]).unwrap();
    assert_eq!(fired(&sim, fired_c), 2, "full cooldown still blocks");
    advance_to(&mut sim, full_due);
    assert_eq!(sim.ability_cooldown_until(caster, ifv), None);
}

#[test]
fn unfunded_and_rejected_shots_write_no_deadline_and_debit_once() {
    let ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Caster]\nAbilities=Shot\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=8\n\
[Ability:Shot]\nTriggerMode=Auto\nSearchArea=Aim\nChargeTime=2\nCooldown=10\nCostMode=PayOnCast\nCost=Ammo(1)\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let shot = symbols.ability("Shot").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let caster = sim.entities().next().unwrap();

    // No funds: the auto weapon cannot start a paid shot and writes no deadline.
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(fired(&sim, fired_c), 0);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(sim.ability_cooldown_until(caster, shot), None);

    // Funding starts the operation; exactly one debit and one cooldown write
    // happen on the effective commit.
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ammo,
        delta: 1,
    }])
    .unwrap();
    wait_fired(&mut sim, fired_c, 1, 20);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    let due = sim.ability_cooldown_until(caster, shot).unwrap();
    assert_eq!(due, sim.frame() + 10);
    // Within the cooldown window the deferred commit is not re-deducted or
    // rewritten: one shot, one debit, the same deadline.
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        fired(&sim, fired_c),
        1,
        "deferred retry must not fire twice"
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), ammo), Some(0));
    assert_eq!(sim.ability_cooldown_until(caster, shot), Some(due));

    // A target destroyed during charge rejects the shot without a deadline
    // and without debiting the prepaid/committed charge.
    let (mut sim2, symbols2) = setup(ini);
    let caster_t2 = symbols2.template("Caster").unwrap();
    let target_t2 = symbols2.template("Target").unwrap();
    let shot2 = symbols2.ability("Shot").unwrap();
    let ammo2 = symbols2.counter("Ammo").unwrap();
    let fired2 = symbols2.counter("Fired").unwrap();
    spawn(&mut sim2, caster_t2, 0, 1, 1);
    spawn(&mut sim2, target_t2, 1, 4, 1);
    let caster2 = sim2.entities().next().unwrap();
    let target2 = sim2.entities().nth(1).unwrap();
    sim2.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ammo2,
        delta: 1,
    }])
    .unwrap();
    sim2.step(&[Command::Despawn { entity: target2 }]).unwrap();
    for _ in 0..12 {
        sim2.step(&[]).unwrap();
    }
    assert_eq!(fired(&sim2, fired2), 0);
    assert_eq!(sim2.ability_cooldown_until(caster2, shot2), None);
    assert_eq!(sim2.counter(ScopeTarget::House(HouseId(0)), ammo2), Some(1));
}

#[test]
fn new_generation_does_not_inherit_cooldown() {
    let ini = format!(
        "{COMMON}\
[Entity:Caster]\nAbilities=Shot\nEvents=Fired\n\
[Ability:Shot]\nTriggerMode=Active\nSearchArea=Aim\nCooldown=100\nCastSteps=Pick\n\
{PICK_STEP}"
    );
    let (mut sim, symbols) = setup(&ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let shot = symbols.ability("Shot").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();

    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    let old = sim.entities().next().unwrap();
    let target = sim.entities().nth(1).unwrap();
    order_shot(&mut sim, old, shot, target);
    wait_fired(&mut sim, fired_c, 1, 12);
    assert!(sim.ability_cooldown_until(old, shot).is_some());

    sim.step(&[Command::Despawn { entity: old }]).unwrap();
    spawn(&mut sim, caster_t, 0, 1, 1);
    let replacement = sim.entities().next().unwrap();
    assert_ne!(replacement, old);
    assert_eq!(
        sim.ability_cooldown_until(replacement, shot),
        None,
        "a fresh generation must not inherit the previous cooldown row"
    );
}

#[test]
fn carrier_five_shot_burst_with_one_ammo_continues_and_zero_effect_debits_nothing() {
    let burst_ini = "\
[Counter:Ammo]\nScope=House\nMin=0\nMax=1\nInitial=1\n\
[Counter:Fired]\nScope=House\nMin=0\nMax=16\nInitial=0\n\
[Entity:Caster]\nAbilities=Volley\nEvents=Fired\n\
[Entity:Target]\nVitality.MaxHP=1000\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(OwnerHouse,Fired,1)\n\
[SearchArea:Aim]\nRadius=8\n\
[Ability:Volley]\nTriggerMode=Auto\nSearchArea=Aim\nBurst=5\nBurstDelay=1\nCooldown=100\nCostMode=PayOnCast\nCostScope=Operation\nCost=Ammo(1)\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(burst_ini);
    let caster_t = symbols.template("Caster").unwrap();
    let target_t = symbols.template("Target").unwrap();
    let ammo = symbols.counter("Ammo").unwrap();
    let fired_c = symbols.counter("Fired").unwrap();
    spawn(&mut sim, caster_t, 0, 1, 1);
    spawn(&mut sim, target_t, 1, 4, 1);
    wait_fired(&mut sim, fired_c, 5, 30);
    assert_eq!(fired(&sim, fired_c), 5, "all five burst shots commit");
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), ammo),
        Some(0),
        "the single operation-scoped charge is debited once"
    );

    // Zero effective shots (no target) must not debit the charge.
    let (mut sim2, symbols2) = setup(burst_ini);
    let caster_t2 = symbols2.template("Caster").unwrap();
    let ammo2 = symbols2.counter("Ammo").unwrap();
    let fired2 = symbols2.counter("Fired").unwrap();
    spawn(&mut sim2, caster_t2, 0, 1, 1);
    for _ in 0..20 {
        sim2.step(&[]).unwrap();
    }
    assert_eq!(fired(&sim2, fired2), 0);
    assert_eq!(
        sim2.counter(ScopeTarget::House(HouseId(0)), ammo2),
        Some(1),
        "no effective shot means no debit"
    );
}
