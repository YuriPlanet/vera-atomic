// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{ModifierKind, TemplateId, compile_ini};
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

fn spawn(template: TemplateId, house: u32, x: i64, y: i64) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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

#[test]
fn active_cell_summon_waits_for_space_then_transfers_and_detaches() {
    let compiled = compile_ini(
        "active-summon-transfer.ini",
        include_str!("../../fixtures/active_summon_transfer.ini"),
    )
    .unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let backup_off = compiled.symbols.template("BackupOff").unwrap();
    let backup_on = compiled.symbols.template("BackupOn").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let ability = compiled.symbols.ability("Summon").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let born = compiled.symbols.counter("SpawnCount").unwrap();
    let born_linked = compiled.symbols.counter("SpawnLinked").unwrap();
    let completed = compiled.symbols.counter("Completed").unwrap();
    let linked = compiled.symbols.tag("Linked").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 0,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        spawn(caster, 0, 1, 1),
        spawn(backup_off, 0, 4, 1),
        spawn(backup_on, 0, 6, 1),
        spawn(backup_on, 1, 6, 3),
        spawn(blocker, 0, 3, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (source, off, on, obstacle) = (ids[0], ids[1], ids[2], ids[4]);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: source.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(source).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(source),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    }])
    .unwrap();
    let house = ScopeTarget::House(HouseId(0));
    assert_eq!(sim.counter(house, money), Some(100));
    assert_eq!(sim.counter(house, born), Some(0));
    assert_eq!(sim.counter(house, completed), Some(0));
    assert!(sim.entities().all(|id| sim.template(id) != Some(child)));
    let session = sim
        .cast_sessions(source)
        .into_iter()
        .next()
        .expect("blocked cast waits for another target");
    assert_eq!(session.id, cast);
    assert!(session.selected.is_none());
    sim.step(&[Command::Despawn { entity: obstacle }]).unwrap();
    assert_eq!(session.attempt, 1);
    sim.step(&[Command::SelectAbilityTarget {
        stage: session.stage,
        attempt: session.attempt,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(source),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    }])
    .unwrap();
    for _ in 0..4 {
        if sim.entities().any(|id| sim.template(id) == Some(child)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let children: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(child))
        .collect();
    assert_eq!(children.len(), 1);
    let product = children[0];
    assert_eq!(sim.position(product), Some(position(3, 3)));
    assert_eq!(sim.counter(house, money), Some(70));
    assert_eq!(sim.counter(house, born), Some(1));
    assert_eq!(sim.counter(house, born_linked), Some(1));
    assert_eq!(sim.counter(house, completed), Some(1));
    assert!(sim.has_tag(ScopeTarget::Entity(product), linked));
    assert_eq!(
        sim.modifier_factor(product, ModifierKind::WeaponDamage),
        Some(5_i64 << 30)
    );
    sim.step(&[Command::Despawn { entity: source }]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(product), linked));
    assert_eq!(
        sim.modifier_factor(product, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
    sim.step(&[Command::Despawn { entity: off }]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(product), linked));
    assert_eq!(
        sim.modifier_factor(product, ModifierKind::WeaponDamage),
        Some(5_i64 << 30)
    );
    sim.step(&[Command::Despawn { entity: on }]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(product), linked));
    assert_eq!(
        sim.modifier_factor(product, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
    sim.step(&[spawn(caster, 0, 1, 1)]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(product), linked));
    assert_eq!(sim.counter(house, born), Some(1));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), money),
        Some(100)
    );
    assert!(!sim.data_link_transfer_work_exhausted());
}

#[test]
fn newborn_rebinds_when_its_caster_destroys_itself_in_the_birth_bucket() {
    let ini = include_str!("../../fixtures/active_summon_transfer.ini").replace(
        "Effects=Eff_AddCounter(OwnerHouse,Completed,1)",
        "Effects=Eff_DestroyEntity(Self)",
    );
    let compiled = compile_ini("self-destruct-summon.ini", &ini).unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let backup = compiled.symbols.template("BackupOn").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let ability = compiled.symbols.ability("Summon").unwrap();
    let linked = compiled.symbols.tag("Linked").unwrap();
    let born_linked = compiled.symbols.counter("SpawnLinked").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(caster, 0, 1, 1), spawn(backup, 0, 5, 1)])
        .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(ids[0]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    }])
    .unwrap();
    assert!(!sim.is_alive(ids[0]));
    let products: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(child))
        .collect();
    assert_eq!(products.len(), 1);
    assert!(sim.has_tag(ScopeTarget::Entity(products[0]), linked));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), born_linked),
        Some(1)
    );
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(products[0]), linked));
}

#[test]
fn simultaneous_losses_filter_candidates_after_all_detach_contributions() {
    let compiled = compile_ini(
        "same-bucket-links.ini",
        include_str!("../../fixtures/data_link_same_bucket.ini"),
    )
    .unwrap();
    let a = compiled.symbols.template("A").unwrap();
    let b = compiled.symbols.template("B").unwrap();
    let dependent = compiled.symbols.template("Dependent").unwrap();
    let temporary = compiled.symbols.template("TemporarySuccessor").unwrap();
    let stable = compiled.symbols.template("StableSuccessor").unwrap();
    let make_a = compiled.symbols.ability("MakeA").unwrap();
    let make_b = compiled.symbols.ability("MakeB").unwrap();
    let burn = compiled.symbols.ability("Burn").unwrap();
    let eligible = compiled.symbols.tag("Eligible").unwrap();
    let linked = compiled.symbols.tag("Linked").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(a, 0, 1, 1), spawn(b, 0, 6, 1)]).unwrap();
    let sources: Vec<_> = sim.entities().collect();
    for (source, ability, cell) in [
        (sources[1], make_b, CellCoord { x: 4, y: 3 }),
        (sources[0], make_a, CellCoord { x: 3, y: 3 }),
    ] {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: source.into(),
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(source).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: source.into(),
            cast,
            target: AbilityTarget::Cell(cell),
        }])
        .unwrap();
    }
    let temporary = sim
        .entities()
        .find(|&id| sim.template(id) == Some(temporary))
        .unwrap();
    let dependent = sim
        .entities()
        .find(|&id| sim.template(id) == Some(dependent))
        .unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(temporary), eligible));
    sim.step(&[spawn(stable, 0, 6, 5)]).unwrap();
    let stable = sim
        .entities()
        .find(|&id| sim.template(id) == Some(stable))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: sources[0].into(),
        ability: burn,
    }])
    .unwrap();
    let cast = sim.cast_sessions(sources[0]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: sources[0].into(),
        cast,
        target: AbilityTarget::Entity(sources[1]),
    }])
    .unwrap();
    assert!(!sim.is_alive(sources[0]));
    assert!(!sim.is_alive(sources[1]));
    assert!(!sim.has_tag(ScopeTarget::Entity(temporary), eligible));
    assert!(sim.has_tag(ScopeTarget::Entity(dependent), linked));
    sim.step(&[Command::Despawn { entity: stable }]).unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(dependent), linked));
}

#[test]
fn simultaneous_transfers_skip_a_planned_cycle_and_choose_the_third_candidate() {
    let ini = include_str!("../../fixtures/data_link_same_bucket.ini")
        .replace("[Entity:Dependent]", "[Entity:Dependent]\nTags=Eligible")
        .replace(
            "[Entity:TemporarySuccessor]",
            "[Entity:TemporarySuccessor]\nTags=Eligible",
        )
        .replace("DataLink=Temporary", "DataLink=Transfer");
    let compiled = compile_ini("planned-transfer-cycle.ini", &ini).unwrap();
    let a = compiled.symbols.template("A").unwrap();
    let b = compiled.symbols.template("B").unwrap();
    let x_type = compiled.symbols.template("Dependent").unwrap();
    let y_type = compiled.symbols.template("TemporarySuccessor").unwrap();
    let z_type = compiled.symbols.template("StableSuccessor").unwrap();
    let make_a = compiled.symbols.ability("MakeA").unwrap();
    let make_b = compiled.symbols.ability("MakeB").unwrap();
    let burn = compiled.symbols.ability("Burn").unwrap();
    let linked = compiled.symbols.tag("Linked").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(a, 0, 1, 1), spawn(b, 0, 6, 1)]).unwrap();
    let sources: Vec<_> = sim.entities().collect();
    for (source, ability, cell) in [
        (sources[0], make_a, CellCoord { x: 3, y: 3 }),
        (sources[1], make_b, CellCoord { x: 4, y: 3 }),
    ] {
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: source.into(),
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(source).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: source.into(),
            cast,
            target: AbilityTarget::Cell(cell),
        }])
        .unwrap();
    }
    let x = sim
        .entities()
        .find(|&id| sim.template(id) == Some(x_type))
        .unwrap();
    let y = sim
        .entities()
        .find(|&id| sim.template(id) == Some(y_type))
        .unwrap();
    sim.step(&[spawn(z_type, 0, 6, 5)]).unwrap();
    let z = sim
        .entities()
        .find(|&id| sim.template(id) == Some(z_type))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: sources[0].into(),
        ability: burn,
    }])
    .unwrap();
    let cast = sim.cast_sessions(sources[0]).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: sources[0].into(),
        cast,
        target: AbilityTarget::Entity(sources[1]),
    }])
    .unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(x), linked));
    assert!(sim.has_tag(ScopeTarget::Entity(y), linked));
    sim.step(&[Command::Despawn { entity: z }]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(x), linked));
    assert!(!sim.has_tag(ScopeTarget::Entity(y), linked));
}
