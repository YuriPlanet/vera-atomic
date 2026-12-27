// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 C1: SCHP deploy/retract stays on one ground/air entity.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{RuleSources, TemplateId, compile_layers};
use engine_sim::{
    Command, HouseId, HouseSetup, InitialScene, Position, PresentationEvent, ScopeTarget, Sim,
};

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

fn scenario() -> (Sim, engine_schema::Symbols) {
    scenario_with_blocked(&[])
}

fn scenario_with_blocked(blocked: &[CellCoord]) -> (Sim, engine_schema::Symbols) {
    scenario_with_layer(blocked, "")
}

fn scenario_with_layer(blocked: &[CellCoord], layer: &str) -> (Sim, engine_schema::Symbols) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    let mut layers = sources.layers().collect::<Vec<_>>();
    if !layer.is_empty() {
        layers.push(engine_schema::IniLayer {
            name: "test-owner.ini",
            text: layer,
        });
    }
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
                alliance: 0,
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

fn spawn(sim: &mut Sim, template: TemplateId, house: u32, at: CellCoord) {
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: center(at),
    }])
    .unwrap();
}

fn owned_entity(sim: &Sim, template: TemplateId, house: u32) -> Option<engine_sim::EntityId> {
    sim.entities()
        .find(|&id| sim.template(id) == Some(template) && sim.owner(id) == Some(HouseId(house)))
}

fn launches_in_frame(sim: &Sim) -> Vec<TemplateId> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::ProjectileLaunched { template, .. } => Some(*template),
            _ => None,
        })
        .collect()
}

fn launch_frames_in_frame(sim: &Sim) -> Vec<(u64, TemplateId)> {
    let frame = sim.frame();
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::ProjectileLaunched { template, .. } => Some((frame, *template)),
            _ => None,
        })
        .collect()
}

fn weapon_muzzle_z_offsets(sim: &Sim) -> Vec<i64> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| {
            let PresentationEvent::WeaponFired {
                source,
                source_pose,
                ..
            } = event
            else {
                return None;
            };
            let base = sim.spatial_pose(*source)?;
            Some(source_pose.z.to_bits() - base.z.to_bits())
        })
        .collect()
}

fn damage_events_in_frame(sim: &Sim) -> Vec<(i64, i64)> {
    sim.presentation_events()
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::DamageApplied {
                previous, current, ..
            } => Some((*previous, *current)),
            _ => None,
        })
        .collect()
}

#[test]
fn schp_air_and_ground_share_identity_facing_and_life() {
    let (mut sim, symbols) = scenario();
    let template = symbols.template("SCHP").unwrap();
    spawn(&mut sim, template, 0, CellCoord { x: 10, y: 10 });
    let id = sim.entities().next().unwrap();
    let xp = symbols.counter("Rank_Experience").unwrap();
    let before_hp = sim.health(id).unwrap().0;
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: xp,
        delta: 150,
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(id), xp), Some(150));
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: id.into(),
        ability: deploy,
    }])
    .unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let mut transitioned = false;
    let mut samples = Vec::new();
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        samples.push((sim.template(id), sim.facing(id)));
        if sim.template(id) == Some(ground_template) {
            transitioned = true;
            break;
        }
    }
    assert!(
        transitioned,
        "SCHP should deploy onto SCHP_FormDeployed: {:?}",
        sim.diagnostics()
    );
    assert!(
        samples
            .iter()
            .all(|(template, facing)| *template != Some(ground_template)
                || *facing == Some(2 * 8192)),
        "landing only completes after requested heading: {samples:?}"
    );
    assert!(
        samples.windows(2).any(|pair| pair[0].1 != pair[1].1),
        "deploy turns gradually instead of snapping: {samples:?}"
    );
    assert!(
        samples.windows(2).all(|pair| {
            let delta = pair[1].1.unwrap().wrapping_sub(pair[0].1.unwrap()) as i16;
            delta.unsigned_abs() <= 1536
        }),
        "one TurnSpeed budget per tick: {samples:?}"
    );
    assert_eq!(sim.health(id).unwrap().0, before_hp);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), xp), Some(150));
    assert_eq!(
        sim.position(id).unwrap().cell_floor(),
        CellCoord { x: 10, y: 10 }
    );

    let anchored = sim.spatial_pose(id);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 15, y: 10 },
        append: false,
    }])
    .unwrap();
    for _ in 0..32 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.spatial_pose(id),
        anchored,
        "deployed artillery cannot drive"
    );
    let undeploy = symbols.ability("SCHP_Undeploy").unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: id.into(),
        ability: undeploy,
    }])
    .unwrap();
    let packing = symbols.tag("Weapon_Packing").unwrap();
    if !sim.has_tag(ScopeTarget::Entity(id), packing) {
        sim.step(&[]).unwrap();
    }
    for _ in 0..11 {
        assert!(
            sim.has_tag(ScopeTarget::Entity(id), packing),
            "{:?}",
            sim.diagnostics()
        );
        assert_eq!(sim.template(id), Some(ground_template));
        assert_eq!(sim.spatial_pose(id), anchored);
        sim.step(&[]).unwrap();
    }
    assert!(!sim.has_tag(ScopeTarget::Entity(id), packing));
    assert_eq!(sim.template(id).unwrap(), template);
    assert_eq!(sim.health(id).unwrap().0, before_hp);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), xp), Some(150));
}

#[test]
fn schp_descent_blocks_fire_until_cancelled_and_then_can_shoot_again() {
    let (mut sim, symbols) = scenario();
    let schp_template = symbols.template("SCHP").unwrap();
    let gi_template = symbols.template("E1").unwrap();
    let round = symbols.template("BlackHawkCannon_Projectile").unwrap();
    spawn(&mut sim, schp_template, 0, CellCoord { x: 8, y: 8 });
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    sim.step(&[
        Command::Spawn {
            template: gi_template,
            house: HouseId(1),
            position: center(CellCoord { x: 12, y: 8 }),
        },
        Command::RequestAbility {
            house: HouseId(0),
            caster: schp.into(),
            ability: deploy,
        },
    ])
    .unwrap();
    let gi = owned_entity(&sim, gi_template, 1).unwrap();
    let mut launched_during_descent = Vec::new();
    let mut damage_during_descent = Vec::new();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        launched_during_descent.extend(launches_in_frame(&sim));
        damage_during_descent.extend(damage_events_in_frame(&sim));
    }
    assert_eq!(sim.template(schp), Some(schp_template));
    assert!(
        launched_during_descent.is_empty(),
        "descent must disable SCHP_Primary: {launched_during_descent:?}"
    );
    assert!(
        damage_during_descent.is_empty(),
        "blocked weapon must not deal damage: {damage_during_descent:?}"
    );

    // Re-issuing a ground move while descending aborts the landing instead of
    // silently landing later or leaving a stale reservation behind.
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![schp],
        target: CellCoord { x: 10, y: 8 },
        append: false,
    }])
    .unwrap();
    let mut launched = launch_frames_in_frame(&sim);
    let mut damage = damage_events_in_frame(&sim);
    let mut muzzle_offsets = weapon_muzzle_z_offsets(&sim);
    let mut became_ground = false;
    for _ in 0..160 {
        sim.step(&[]).unwrap();
        launched.extend(launch_frames_in_frame(&sim));
        damage.extend(damage_events_in_frame(&sim));
        muzzle_offsets.extend(weapon_muzzle_z_offsets(&sim));
        if sim.template(schp) != Some(schp_template) {
            became_ground = true;
            break;
        }
        let round_launches = launched
            .iter()
            .filter(|(_, template)| *template == round)
            .count();
        if round_launches >= 2
            && damage
                .iter()
                .any(|(previous, current)| *previous == 125 && *current == 90)
        {
            break;
        }
    }
    assert!(
        !became_ground,
        "ground move must cancel an in-progress descent: {:?}",
        sim.diagnostics()
    );
    let round_launches: Vec<u64> = launched
        .iter()
        .filter(|(_, template)| *template == round)
        .map(|(frame, _)| *frame)
        .collect();
    assert!(
        round_launches.len() >= 2,
        "cancelled SCHP must regain air fire at gi={gi:?}: {launched:?}, diag={:?}, weapon={:?}, pos={:?}",
        sim.diagnostics(),
        sim.weapon_diagnostics(),
        sim.position(schp)
    );
    assert!(
        damage
            .iter()
            .any(|(previous, current)| *previous == 125 && *current == 90),
        "35 SA should deal 35 to GI: {damage:?}"
    );
    assert_eq!(
        round_launches[1] - round_launches[0],
        40,
        "air cannon ROF is 40 frames: {round_launches:?}"
    );
    assert!(
        muzzle_offsets.contains(&(50_i64 << 24)),
        "air cannon uses Muzzle.FireFLH height 50: {muzzle_offsets:?}"
    );
}

#[test]
fn schp_elite_air_shot_and_ground_shell_apply_expected_damage() {
    let (mut sim, symbols) = scenario();
    let schp_template = symbols.template("SCHP").unwrap();
    let gi_template = symbols.template("E1").unwrap();
    let round_air = symbols.template("BlackHawkCannonE_Projectile").unwrap();
    let round_ground = symbols.template("160mmE_Projectile").unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let price = symbols.counter("Economy_StandardPrice").unwrap();
    let xp = symbols.counter("Rank_Experience").unwrap();

    spawn(&mut sim, schp_template, 0, CellCoord { x: 8, y: 8 });
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(schp), price),
        Some(1100),
        "on-spawn quote should initialize Economy_StandardPrice once"
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(schp),
        counter: xp,
        delta: 6600,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(schp), xp), Some(6600));
    assert_eq!(sim.counter(ScopeTarget::Entity(schp), price), Some(1100));
    let elite = symbols.tag("Rank_Elite").unwrap();
    assert!(
        sim.has_tag(ScopeTarget::Entity(schp), elite),
        "counter threshold should promote SCHP to Elite"
    );

    sim.step(&[
        Command::Spawn {
            template: gi_template,
            house: HouseId(1),
            position: center(CellCoord { x: 12, y: 8 }),
        },
        Command::Spawn {
            template: gi_template,
            house: HouseId(1),
            position: center(CellCoord { x: 20, y: 8 }),
        },
    ])
    .unwrap();
    let near_gi = owned_entity(&sim, gi_template, 1).unwrap();
    let far_gi = sim
        .entities()
        .find(|&id| id != near_gi && sim.template(id) == Some(gi_template))
        .unwrap();
    let mut air_launched = launches_in_frame(&sim);
    let mut air_damage = damage_events_in_frame(&sim);

    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![schp],
        target: near_gi,
    }])
    .unwrap();
    air_launched.extend(launches_in_frame(&sim));
    air_damage.extend(damage_events_in_frame(&sim));
    for _ in 0..120 {
        if air_damage.iter().any(|(previous, _)| *previous == 125) {
            break;
        }
        sim.step(&[]).unwrap();
        air_launched.extend(launches_in_frame(&sim));
        air_damage.extend(damage_events_in_frame(&sim));
        if air_damage.iter().any(|(previous, _)| *previous == 125) {
            break;
        }
    }
    assert!(
        air_launched.contains(&round_air),
        "elite SCHP should launch BlackHawkCannonE_Projectile: {air_launched:?} damage={air_damage:?} hp={:?}",
        sim.health(near_gi)
    );
    assert!(
        air_damage
            .iter()
            .any(|(previous, current)| *previous == 125 && *current == 81),
        "40 SSA with firepower x1.1 should deal 44 to GI: {air_damage:?}"
    );

    sim.step(&[Command::Despawn { entity: near_gi }]).unwrap();
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![schp],
    }])
    .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: schp.into(),
        ability: symbols.ability("SCHP_Deploy").unwrap(),
    }])
    .unwrap();
    let mut ground_launched = sim
        .presentation_events()
        .iter()
        .filter(|event| {
            matches!(
                event,
                PresentationEvent::ProjectileLaunched { template, .. }
                    if *template == round_ground
            )
        })
        .count();
    let mut landed_events = Vec::new();
    let mut landed = false;
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        landed_events.extend(launches_in_frame(&sim));
        if sim.template(schp) == Some(ground_template) {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "SCHP should land as SCHP_FormDeployed: {:?}",
        sim.diagnostics()
    );
    ground_launched += landed_events
        .iter()
        .filter(|template| **template == round_ground)
        .count();

    // Ground range is 12, outside SCHP_FormDeployed's own sight 7; an unarmed
    // friendly structure supplies vision over the distant target.
    let spotter_template = symbols.template("CAARMY02").unwrap();
    spawn(&mut sim, spotter_template, 0, CellCoord { x: 17, y: 8 });

    sim.step(&[Command::Attack {
        house: HouseId(0),
        entities: vec![schp],
        target: far_gi,
    }])
    .unwrap();
    ground_launched += launches_in_frame(&sim)
        .iter()
        .filter(|template| **template == round_ground)
        .count();
    let mut destroyed_far = false;
    for _ in 0..300 {
        sim.step(&[]).unwrap();
        for event in sim.presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched { template, .. }
                    if *template == round_ground =>
                {
                    ground_launched += 1;
                }
                PresentationEvent::EntityDestroyed { entity, .. } if *entity == far_gi => {
                    destroyed_far = true;
                }
                _ => {}
            }
        }
        if destroyed_far && ground_launched >= 2 {
            break;
        }
    }
    assert_eq!(
        ground_launched,
        2,
        "elite 160mmE should fire its two-round burst: diag={:?}",
        sim.diagnostics()
    );
    assert!(
        destroyed_far,
        "two 90-damage shells should destroy 125 HP GI: hp={:?}",
        sim.health(far_gi)
    );
}

#[test]
fn schp_deployed_shell_deals_90_and_repeats_every_100_frames() {
    let (mut sim, symbols) = scenario();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let gi_template = symbols.template("E1").unwrap();
    let spotter_template = symbols.template("CAARMY02").unwrap();
    let round = symbols.template("160mm_Projectile").unwrap();
    spawn(&mut sim, ground_template, 0, CellCoord { x: 8, y: 8 });
    let grounded_at = sim.frame();
    spawn(&mut sim, gi_template, 1, CellCoord { x: 20, y: 8 });
    let gi = owned_entity(&sim, gi_template, 1).unwrap();
    // Target sits beyond SCHP_FormDeployed's own Sight 7 but inside ground range 12.
    spawn(&mut sim, spotter_template, 0, CellCoord { x: 17, y: 8 });

    let mut launched = launch_frames_in_frame(&sim);
    while sim.frame() < grounded_at + 10 {
        assert!(
            launches_in_frame(&sim).is_empty(),
            "opening strip blocks fire"
        );
        sim.step(&[]).unwrap();
    }
    let mut damage = damage_events_in_frame(&sim);
    let mut shots = Vec::new();
    for _ in 0..220 {
        sim.step(&[]).unwrap();
        launched.extend(launch_frames_in_frame(&sim));
        damage.extend(damage_events_in_frame(&sim));
        shots.extend(sim.presentation_events().iter().filter_map(|event| {
            let PresentationEvent::ProjectileLaunched {
                template,
                source,
                pose,
                ..
            } = event
            else {
                return None;
            };
            if *template != round {
                return None;
            }
            let base = sim.spatial_pose(*source).unwrap();
            let dx = i128::from(pose.position.x.to_bits() - base.position.x.to_bits());
            let dy = i128::from(pose.position.y.to_bits() - base.position.y.to_bits());
            let dz = pose.z.to_bits() - base.z.to_bits();
            Some((dx, dy, dz))
        }));
        if launched
            .iter()
            .filter(|(_, template)| *template == round)
            .count()
            >= 2
            && damage
                .iter()
                .any(|(previous, current)| *previous == 125 && *current == 35)
        {
            break;
        }
    }
    let frames: Vec<u64> = launched
        .iter()
        .filter(|(_, template)| *template == round)
        .map(|(frame, _)| *frame)
        .collect();
    assert!(
        frames.len() >= 2,
        "normal 160mm should fire twice: {launched:?}"
    );
    assert_eq!(
        frames[1] - frames[0],
        100,
        "ground ROF is 100 frames: {frames:?}"
    );
    assert!(
        damage
            .iter()
            .any(|(previous, current)| *previous == 125 && *current == 35),
        "90 damage SCHOPWH should hit GI for 90: {damage:?}"
    );
    assert_eq!(sim.health(gi), Some((35, 125)));
    // Test the spawned shell. The GI's sub-cell offsets the axis slightly.
    assert_eq!(shots.len(), 2);
    for (dx, dy, dz) in shots {
        assert!(dx > 0 && dy.abs() < (10 << 24));
        let length = (dx * dx + dy * dy).isqrt();
        assert!(
            (length - (210 << 24)).abs() < (1 << 24),
            "muzzle distance {length}"
        );
        assert_eq!(dz, 290 << 24);
    }
}

#[test]
fn schp_closed_terrain_and_mid_descent_loss_leave_no_ghost_or_reservation() {
    let at = CellCoord { x: 10, y: 10 };
    let (mut sim, symbols) = scenario_with_blocked(&[at]);
    let schp_template = symbols.template("SCHP").unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    spawn(&mut sim, schp_template, 0, at);
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: schp.into(),
        ability: deploy,
    }])
    .unwrap();
    for _ in 0..240 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.template(schp),
        Some(schp_template),
        "closed terrain must reject landing without replacement: {:?}",
        sim.diagnostics()
    );
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(ground_template))
            .count(),
        0
    );

    let (mut sim, symbols) = scenario();
    let schp_template = symbols.template("SCHP").unwrap();
    let ground_template = symbols.template("SCHP_FormDeployed").unwrap();
    let deploy = symbols.ability("SCHP_Deploy").unwrap();
    spawn(&mut sim, schp_template, 0, at);
    let schp = owned_entity(&sim, schp_template, 0).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: schp.into(),
        ability: deploy,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.template(schp), Some(schp_template));
    sim.step(&[Command::Despawn { entity: schp }]).unwrap();
    for _ in 0..240 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.entities().count(),
        0,
        "destroyed descent must not spawn a ghost"
    );
    // The same landing cell is immediately reusable: no stale reservation.
    spawn(&mut sim, schp_template, 0, at);
    let replacement = owned_entity(&sim, schp_template, 0).unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: replacement.into(),
        ability: deploy,
    }])
    .unwrap();
    let mut landed = false;
    for _ in 0..240 {
        sim.step(&[]).unwrap();
        if sim.template(replacement) == Some(ground_template) {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "cell must be reusable after destroyed descent: {:?}",
        sim.diagnostics()
    );
}

#[path = "m10_3_c1_schp/landing.rs"]
mod landing;
