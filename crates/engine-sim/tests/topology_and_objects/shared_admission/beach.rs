// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! rulesmd.ini [Beach], src/infantry.cpp and src/unit.cpp::Can_Enter_Cell.
//! Use the same free beach cell for admission, transport and forced relocation.
use super::*;
use engine_schema::{Compilation, LandType};

const PROFILES: &str = "
[Locomotor:Dry]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Ground|Water
SpeedByLand=Beach(0.6)
[Locomotor:Cross]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Ground|Beach|Water
SpeedByLand=Beach(0.6)
[Locomotor:Sand]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Beach
[Locomotor:Zero]
Mode=Ground
SpeedPerTick=0.25
Surfaces=Ground|Beach
SpeedByLand=Beach(0)
[Locomotor:Warp]
Mode=Teleport
[Locomotor:CoastalWarp]
Mode=Teleport
Surfaces=Ground|Beach
[Status:Grant]
OverrideLocomotor=Cross
[Status:Revoke]
OverrideLocomotor=Dry
[Entity:Beacon]
Abilities=Dispatch
[Ability:Dispatch]
TriggerMode=Active
CastSteps=Pick,Drop
[CastStep:Pick]
Input=Cell
[SearchArea:Rider]
IndexTag=Unit
Radius=0.25
MaxTargets=1
[CastStep:Drop]
Input=Cell
CaptureArea=Rider
CaptureOrigin=Previous
Effects=Eff_Relocate(TargetGroup,TargetCell,Available,OnTerrainMismatch=Hurt)
[Effect:Hurt]
Op=Eff_DealDamage(Target,40)
";

fn rules(profile: &str) -> Compilation {
    let ini = RIDE.replace(
        "[Entity:Unit]",
        &format!("[Entity:Unit]\nVitality.MaxHP=100\nLocomotor={profile}"),
    ) + PROFILES;
    compile_ini("beach.ini", &ini).unwrap()
}

fn coast(blocked: bool) -> Arc<StaticMap> {
    let beach = TerrainCell {
        land_type: LandType::Beach as u8,
        ..terrain(0, blocked)
    };
    let dry = terrain(0, false);
    Arc::new(StaticMap::from_cells(vec![(cell(0), dry), (cell(1), beach), (cell(2), dry)]).unwrap())
}

fn place(s: &Symbols, name: &str, x: i32) -> Command {
    Command::Spawn {
        house: PLAYER,
        template: s.template(name).unwrap(),
        position: pos(x, 0),
    }
}

#[test]
fn beach_scene_and_command_spawn_validate_the_template_before_statuses() {
    for (profile, allowed) in [
        ("Dry", false),
        ("Cross", true),
        ("Sand", true),
        ("Zero", false),
        ("Warp", false),
        ("CoastalWarp", true),
        ("Dry\nStatuses=Grant", false),
    ] {
        let c = rules(profile);
        let map = coast(false);
        let mut sim = Sim::try_new_on_map(c.rules.clone(), houses(), map.clone()).unwrap();
        let scene = InitialScene {
            spawns: vec![InitialEntitySpawn {
                cell: cell(1),
                ..spawn(c.symbols.template("Unit").unwrap(), 0)
            }],
            ..Default::default()
        };
        let initial = Sim::try_start_on_map(c.rules, houses(), map, &scene, &[]);
        let result = sim.step(&[place(&c.symbols, "Unit", 1)]);
        if allowed {
            result.unwrap();
            let initial = initial.unwrap();
            for world in [&initial, &sim] {
                let mover = unit(world, &c.symbols, "Unit");
                assert_eq!(world.position(mover), Some(pos(1, 0)), "{profile}");
            }
        } else {
            assert!(
                matches!(result, Err(StepError::InvalidPosition)),
                "{profile}"
            );
            assert_eq!(sim.entities().count(), 0);
            let Err(SceneInitError::Spawn {
                problem: SceneProblem::InvalidFootprint(at),
                ..
            }) = initial
            else {
                panic!("expected beach spawn rejection for {profile}");
            };
            assert_eq!(at, cell(1));
        }
    }
}

fn transfer(sim: &mut Sim, s: &Symbols) {
    let beacon = unit(sim, s, "Beacon");
    sim.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: beacon.into(),
        ability: s.ability("Dispatch").unwrap(),
    }])
    .unwrap();
    for x in [0, 1] {
        let cast = &sim.cast_sessions(beacon)[0];
        sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: beacon.into(),
            cast: cast.id,
            stage: cast.stage,
            attempt: cast.attempt,
            target: AbilityTarget::Cell(cell(x)),
        }])
        .unwrap();
    }
    tick(sim, 1);
}

#[test]
fn beach_exit_and_relocation_use_the_current_mover_and_distinguish_mismatch() {
    let node = SurfaceNode {
        cell: cell(1),
        surface: SurfaceId(0),
    };
    // Only an unsupported surface triggers the mismatch effect. A hard
    // obstacle or a zero speed on a supported surface just denies arrival.
    for (profile, blocked, allowed, hp) in [
        ("Dry", false, false, 60),
        ("Cross", false, true, 100),
        ("Cross", true, false, 100),
        ("Zero", false, false, 100),
        ("Warp", false, false, 60),
        ("CoastalWarp", false, true, 100),
        ("Dry\nStatuses=Grant", false, true, 100),
        ("Cross\nStatuses=Revoke", false, false, 60),
    ] {
        let c = rules(profile);
        let s = &c.symbols;
        let map = coast(blocked);
        let mut sim = Sim::try_new_on_map(c.rules.clone(), houses(), map.clone()).unwrap();
        sim.step(&[place(s, "Host", 2), place(s, "Unit", 0)])
            .unwrap();
        let host = unit(&sim, s, "Host");
        let rider = unit(&sim, s, "Unit");
        assert_eq!(sim.container_slots(host).count(), 1);
        tick(&mut sim, 2);
        assert_eq!(
            sim.container_slots(host).count(),
            usize::from(!allowed),
            "{profile}"
        );
        assert_eq!(
            sim.spatial_pose(rider).map(|p| p.position),
            allowed.then_some(pos(1, 0)),
            "{profile}"
        );
        assert_eq!(sim.debug_node_occupied(node), allowed);

        let mut sim = Sim::try_new_on_map(c.rules, houses(), map).unwrap();
        sim.step(&[place(s, "Unit", 0), place(s, "Beacon", 2)])
            .unwrap();
        let mover = unit(&sim, s, "Unit");
        assert_eq!(
            sim.surface_accepts_move_target(mover, node),
            allowed,
            "{profile}"
        );
        transfer(&mut sim, s);
        let expected = if allowed { pos(1, 0) } else { pos(0, 0) };
        assert_eq!(sim.position(mover), Some(expected), "{profile}");
        assert_eq!(sim.health(mover).unwrap().0, hp, "{profile}");
        assert_eq!(sim.debug_node_occupied(node), allowed);
    }
}

#[test]
fn beach_is_a_separate_teleport_destination_and_not_a_dry_landing_site() {
    let go = |mover, x| Command::Move {
        house: PLAYER,
        entities: vec![mover],
        target: cell(x),
        append: false,
    };
    for (profile, end) in [("Warp", 0), ("CoastalWarp", 1)] {
        let c = rules(profile);
        let mut sim = Sim::try_new_on_map(c.rules, houses(), coast(false)).unwrap();
        sim.step(&[place(&c.symbols, "Unit", 0)]).unwrap();
        let mover = unit(&sim, &c.symbols, "Unit");
        sim.step(&[go(mover, 1)]).unwrap();
        tick(&mut sim, 4);
        assert_eq!(sim.position(mover), Some(pos(end, 0)), "{profile}");
        sim.step(&[go(mover, 2)]).unwrap();
        tick(&mut sim, 4);
        assert_eq!(sim.position(mover), Some(pos(2, 0)), "{profile}");
    }

    // src/jumpjet.cpp::Process_Descent excludes beaches from ordinary landing.
    let c = compile_ini("coast-lift.ini", LIFT).unwrap();
    let mut sim = Sim::try_new_on_map(c.rules, houses(), coast(false)).unwrap();
    sim.step(&[place(&c.symbols, "Carrier", 0)]).unwrap();
    let carrier = unit(&sim, &c.symbols, "Carrier");
    for (x, layer) in [(1, Layer::Air), (2, Layer::Ground)] {
        sim.step(&[go(carrier, x)]).unwrap();
        tick(&mut sim, 80);
        let pose = sim.spatial_pose(carrier).unwrap();
        assert_eq!(pose.position.cell_floor(), cell(x));
        assert_eq!(pose.layer, layer);
        assert_eq!(pose.z.to_bits() > 0, layer == Layer::Air);
    }
}
