// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::compile_ini;

const INI: &str = "[Locomotor:Shell]\nMode=Ballistic\nSpeed=0.5\n\
[Entity:Attacker]\nComponents=Transform\n\
[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n\
[Entity:Shot]\nComponents=Transform,Collider,EcaHost\nLocomotor=Shell\nEvents=Impact\n\
[Event:Impact]\nEvent=OnReachTarget\nCondition=Cond_Always\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n";

fn setup() -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    setup_with("Speed=0.5")
}

fn setup_with(profile: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    let ini = INI.replace("Speed=0.5", profile);
    setup_ini(&ini)
}

fn setup_ini(ini: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    let compiled = compile_ini("projectile.ini", ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    (sim, source, target, shot)
}

fn pos(x: i32) -> Position {
    Position {
        x: SimFixed::from_int(x),
        y: SimFixed::from_int(0),
    }
}

fn set_position(sim: &mut Sim, entity: SlotHandle, position: Position) {
    let pose = sim.spatial_pose_slot(entity).unwrap();
    sim.commit_spatial_pose(entity, SpatialPose { position, ..pose });
}

#[test]
fn flight_reaches_fixed_aim_and_commits_damage_and_destruction() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let target_id = sim.registry.id(target).unwrap();
    let first_hash = sim.state_hash();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.position_slot(projectile).unwrap().x.to_bits(),
        1_i64 << 31
    );
    assert_ne!(sim.state_hash(), first_hash);
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target_id), Some((100, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(target_id), Some((60, 100)));
    assert!(!sim.is_alive_slot(projectile));
    assert!(sim.entities.projectiles.get(projectile.slot).is_none());
}

#[test]
fn arrival_always_retires_even_without_destroy_or_when_condition_fails() {
    let no_destroy = INI.replace(",Eff_DestroyEntity(Self)", "");
    let failed = format!(
        "[Tag:Never]\n{}",
        INI.replace("Cond_Always", "Cond_HasTag(Self,Never,true)")
    );
    for (ini, hp) in [(no_destroy, 60), (failed, 100)] {
        let (mut sim, source, target, shot) = setup_ini(&ini);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.entities.health.get(target.slot), Some(&hp));
        let reused = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        assert_eq!(reused.slot, projectile.slot);
        assert_ne!(reused.generation, projectile.generation);
    }
}

#[test]
fn physical_flight_advances_and_retires_even_after_event_fuse() {
    let (mut sim, source, target, shot) = setup_with("Speed=1");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let mut derived = 0;
    let mut fused = true;
    sim.advance_projectiles::<false>(&mut derived, &mut fused);
    assert_eq!(sim.position_slot(projectile), Some(pos(1)));
    sim.advance_projectiles::<false>(&mut derived, &mut fused);
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
}

#[test]
fn real_frame_fuse_still_retires_arriving_projectile() {
    let ini = format!(
        "{INI}[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Entity:Overflow]\nEvents=Increment\n[Event:Increment]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,C,1)\n"
    );
    let (mut sim, source, target, shot) = setup_ini(&ini.replace("Speed=0.5", "Speed=1"));
    set_position(&mut sim, target, pos(1));
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let compiled = compile_ini("overflow.ini", &ini).unwrap();
    let overflow = compiled.symbols.template("Overflow").unwrap();
    let command = Command::Spawn {
        template: overflow,
        house: HouseId(0),
        position: pos(0),
    };
    sim.step(&vec![command; MAX_FRAME_DERIVED_EVENTS + 1])
        .unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::FrameEventLimit)
    );
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
}

#[test]
fn guided_projectiles_read_the_same_pre_movement_positions() {
    let (mut sim, left, right, shot) = setup_with("Trajectory=Guided\nSpeed=0.5\nTurnRate=1");
    let a = sim
        .launch_projectile(left, right, shot, 1_i64 << 32)
        .unwrap();
    let b = sim
        .launch_projectile(right, left, shot, 1_i64 << 32)
        .unwrap();
    sim.entities.projectiles.get_mut(a.slot).unwrap().target = Some(b);
    sim.entities.projectiles.get_mut(b.slot).unwrap().target = Some(a);
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities.projectiles.get(a.slot).unwrap().aim, pos(2));
    assert_eq!(sim.entities.projectiles.get(b.slot).unwrap().aim, pos(0));
}

#[test]
fn sparse_iteration_order_keeps_hash_and_events_stable_and_reuses_buffer() {
    let (mut a, source_a, target_a, shot_a) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    let first_a = a
        .launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    let first_b = b
        .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    assert_eq!(first_a.slot, first_b.slot);
    let flight = b.entities.projectiles.remove(first_b.slot).unwrap();
    b.entities.projectiles.insert(first_b.slot, flight);
    assert_ne!(a.entities.projectiles.slots, b.entities.projectiles.slots);
    assert_eq!(a.state_hash(), b.state_hash());
    a.step(&[]).unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let buffer = a.projectile_updates.as_ptr();
    assert!(a.projectile_updates.capacity() >= 2);
    a.step(&[]).unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.projectile_updates.as_ptr(), buffer);
    assert_eq!(a.state_hash(), b.state_hash());
    for _ in 0..2 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
}

#[test]
fn destroy_commits_after_modifiers_and_reused_source_has_no_links() {
    let ini = INI.replace(
        "Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)",
        "Eff_DestroyEntity(Self),Eff_SetModifier(Target,Self,WeaponDamage,2)",
    );
    let compiled = compile_ini("destroy.ini", &ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target_template = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(1),
        },
        Command::Spawn {
            template: target_template,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[2]).unwrap();
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    assert!(projectile.slot < target.slot);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(
        sim.entities
            .modifiers
            .factor(target, engine_schema::ModifierKind::WeaponDamage),
        1_i64 << 32
    );
    let reused = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    assert_eq!(reused.slot, projectile.slot);
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.entities
            .modifiers
            .factor(target, engine_schema::ModifierKind::WeaponDamage),
        1_i64 << 32
    );
    sim.despawn_entity::<false>(reused);
}

#[test]
fn target_reuse_does_not_redirect_a_projectile() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let target_id = sim.registry.id(target).unwrap();
    let template = sim.template_slot(target).unwrap();
    sim.step(&[
        Command::Despawn { entity: target_id },
        Command::Spawn {
            template,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template))
        .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
    assert!(!sim.is_alive_slot(projectile));
}

#[test]
fn deterministic_state_and_moving_target_miss() {
    let (mut a, source, target, shot) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    a.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    set_position(&mut a, target, pos(3));
    set_position(&mut b, target_b, pos(3));
    for _ in 0..4 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    assert_eq!(a.entities.health.get(target.slot), Some(&100));
}

#[test]
fn in_flight_aim_participates_in_hash() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let before = sim.state_hash();
    sim.entities
        .projectiles
        .get_mut(projectile.slot)
        .unwrap()
        .aim = pos(3);
    assert_ne!(sim.state_hash(), before);
}

#[test]
fn launch_firepower_participates_in_hash_before_impact() {
    let (mut a, source_a, target_a, shot_a) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 2_i64 << 32)
        .unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn projectile_does_not_claim_or_release_ground_occupancy() {
    use engine_map::TerrainCell;
    let compiled = compile_ini("projectile.ini", INI).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        map,
    )
    .unwrap();
    let center = |x| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: center(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: center(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    sim.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(0)));
    assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(2)));
    assert!(sim.movement.can_spawn(sim.map.as_deref(), center(1)));
}

#[test]
fn arc_height_and_time_are_ini_driven() {
    let (mut sim, source, target, shot) = setup_with("Trajectory=Arc\nHeight=2\nFlightTime=4");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let id = sim.registry.id(projectile).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.projectile_altitude(id).unwrap().to_bits(), 3_i64 << 31);
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(id), Some(pos(1)));
    assert_eq!(sim.projectile_altitude(id), Some(SimFixed::from_int(2)));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    assert!(!sim.is_alive(id));
}

#[test]
fn guided_turns_toward_moving_target_with_limit() {
    let (mut sim, source, target, shot) =
        setup_with("Trajectory=Guided\nSpeed=0.5\nTurnRate=0.25\nLifetime=200");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(2),
            y: SimFixed::from_int(2),
        },
    );
    sim.step(&[]).unwrap();
    let flight = sim.entities.projectiles.get(projectile.slot).unwrap();
    assert!(flight.heading.0 < 1_i64 << 32);
    assert_eq!(flight.heading.1, 1_i64 << 30);
    for _ in 0..199 {
        if !sim.is_alive_slot(projectile) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn diagonal_flights_keep_euclidean_speed_and_reach_the_target() {
    for profile in [
        "Trajectory=Linear\nSpeed=1",
        "Trajectory=Guided\nSpeed=1\nTurnRate=1",
        "Trajectory=Raise\nHeight=2\nSpeed=1",
    ] {
        let (mut sim, source, target, shot) = setup_with(profile);
        set_position(
            &mut sim,
            target,
            Position {
                x: SimFixed::from_int(2),
                y: SimFixed::from_int(2),
            },
        );
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let mut previous = sim.position_slot(projectile).unwrap();
        for _ in 0..16 {
            sim.step(&[]).unwrap();
            let Some(next) = sim.position_slot(projectile) else {
                break;
            };
            let dx = i128::from(next.x.to_bits()) - i128::from(previous.x.to_bits());
            let dy = i128::from(next.y.to_bits()) - i128::from(previous.y.to_bits());
            assert!(dx * dx + dy * dy <= (1_i128 << 64), "{profile}");
            previous = next;
        }
        assert!(!sim.is_alive_slot(projectile), "{profile}");
        assert_eq!(sim.entities.health.get(target.slot), Some(&60), "{profile}");
    }
}

#[test]
fn guided_flight_with_minimum_turn_rate_lands_on_a_forward_target() {
    let profile = "Trajectory=Guided\nSpeed=1\nTurnRate=0.0000000003";
    let (mut sim, source, target, shot) = setup_with(profile);
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(1),
            y: SimFixed::from_int(2),
        },
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn vertical_approaches_then_descends_while_raise_lifts_before_cruise() {
    for (profile, first_x) in [("Vertical", 1), ("Raise", 0)] {
        let config = format!("Trajectory={profile}\nHeight=2\nSpeed=1");
        let (mut sim, source, target, shot) = setup_with(&config);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let id = sim.registry.id(projectile).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(id), Some(pos(first_x)));
        assert_eq!(sim.projectile_altitude(id), Some(SimFixed::from_int(1)));
        for _ in 0..12 {
            if !sim.is_alive(id) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(id));
        assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    }
}

#[test]
fn seeded_scatter_is_reproducible_and_changes_aim() {
    let (mut a, source, target, shot) = setup_with("Speed=0.5\nScatter=1");
    let (mut b, source_b, target_b, shot_b) = setup_with("Speed=0.5\nScatter=1");
    let first = a
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let same = b
        .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    let second = a
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let flight = a.entities.projectiles.get(first.slot).unwrap();
    let copied = b.entities.projectiles.get(same.slot).unwrap();
    assert_eq!(flight.aim, copied.aim);
    assert_ne!(
        flight.aim,
        a.entities.projectiles.get(second.slot).unwrap().aim
    );
    assert!((flight.aim.x.to_bits() - pos(2).x.to_bits()).abs() <= 1_i64 << 32);
    assert!(flight.aim.y.to_bits().abs() <= 1_i64 << 32);
}

#[test]
fn lifetime_expires_without_emitting_impact() {
    let (mut sim, source, target, shot) = setup_with("Speed=0.5\nLifetime=2");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
}

#[test]
fn vertical_diagonal_horizontal_step_respects_euclidean_speed() {
    let (mut sim, source, target, shot) = setup_with("Trajectory=Vertical\nHeight=2\nSpeed=1");
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(2),
            y: SimFixed::from_int(2),
        },
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let before = sim.position_slot(projectile).unwrap();
    sim.step(&[]).unwrap();
    let after = sim.position_slot(projectile).unwrap();
    let dx = i128::from(after.x.to_bits()) - i128::from(before.x.to_bits());
    let dy = i128::from(after.y.to_bits()) - i128::from(before.y.to_bits());
    assert!(dx > 0 && dy > 0);
    assert!(dx * dx + dy * dy <= (1_i128 << 32).pow(2));
    for _ in 0..12 {
        if !sim.is_alive_slot(projectile) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}
