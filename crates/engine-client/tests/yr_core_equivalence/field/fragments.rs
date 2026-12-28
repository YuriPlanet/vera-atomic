// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn games() -> [Compilation; 3] {
    overlays::compile_scenario(IniLayer {
        name: "fragment-field.ini",
        text: include_str!("../../../scenarios/skirmish-pack/testing/fragment-field.ini"),
    })
}

#[test]
fn metal_uses_a_single_footprint_center_and_independent_physical_trajectories() {
    let paths = games();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    for (sim, n) in m.sims.iter_mut().zip([1, 4, 8]) {
        assert!(sim.set_simulation_workers(n));
        sim.set_presentation_enabled(n != 1);
    }
    m.step(&[spawn(&s, PLAYER, "Test_ScatterPanel", 11, 11)]);
    let alive = |sim: &Sim| sim.entities().collect::<Vec<_>>();
    let pieces = alive(&m.sims[0]);
    assert!(
        (4..=5).contains(&pieces.len()),
        "{pieces:?} {:?}",
        m.sims[0].diagnostics()
    );
    for &id in &pieces {
        let sim = &m.sims[0];
        assert!(
            [
                "DBRIS1LG_Debris",
                "DBRIS1SM_Debris",
                "DBRIS4LG_Debris",
                "DBRIS4SM_Debris",
                "DBRIS5LG_Debris",
                "DBRIS5SM_Debris"
            ]
            .iter()
            .any(|k| sim.template(id) == s.template(k))
        );
        let p = sim.spatial_pose(id).unwrap();
        assert_eq!(
            [p.position.x.to_bits(), p.position.y.to_bits()],
            [12_i64 << 32; 2]
        );
        assert_eq!(p.z.to_bits(), 30_i64 << 24);
    }
    m.until(12);
    let points: Vec<_> = pieces
        .iter()
        .map(|&id| m.sims[0].spatial_pose(id).unwrap())
        .collect();
    assert!(points.iter().any(|p| p.position != points[0].position));
    assert!(points.iter().all(|p| p.z.to_bits() > 30_i64 << 24));
    m.until(70);
    assert!(alive(&m.sims[0]).is_empty(), "{:?}", alive(&m.sims[0]));
    assert!(m.sims[0].diagnostics().is_empty());
}

#[test]
fn settled_impact_once_on_solid_contact_and_never_on_open_water() {
    let paths = games();
    let s = paths[0].symbols.clone();
    for (terrain, expected) in [
        (engine_schema::LandType::Clear, 80),
        (engine_schema::LandType::Water, 100),
    ] {
        let mut m = Match {
            sims: paths.clone().map(|input| {
                let ground = TerrainCell {
                    ramp: 0,
                    land_type: terrain as u8,
                    height: 0,
                    blocked: false,
                    edges: 15,
                };
                let cells = (0..16)
                    .flat_map(|x| (0..16).map(move |y| (CellCoord { x, y }, ground)))
                    .collect();
                let map = Arc::new(StaticMap::from_cells(cells).unwrap());
                Sim::try_start_on_map(
                    input.rules,
                    vec![HouseSetup {
                        side: 0,
                        alliance: 0,
                    }],
                    map,
                    &InitialScene::default(),
                    &[],
                )
                .unwrap()
            }),
            frame: 0,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[
            spawn(&s, PLAYER, "Test_Witness", 7, 7),
            spawn(&s, PLAYER, "Test_Witness", 8, 7),
            spawn(&s, PLAYER, "Test_DropSample", 7, 7),
        ]);
        let pieces = unit(&m.sims[0], &s, "Test_DropWeight");
        let units = find(&m.sims[0], &s, "Test_Witness");
        m.until(3);
        assert!(m.sims[0].spatial_pose(pieces).is_some());
        assert_eq!(m.sims[0].health(units[0]), Some((100, 100)));
        m.until(5);
        assert!(m.sims[0].spatial_pose(pieces).is_some());
        assert_eq!(m.sims[0].health(units[0]), Some((100, 100)));
        m.step(&[]);
        assert!(m.sims[0].spatial_pose(pieces).is_none());
        let check_contact = |sim: &Sim, piece, land| {
            use engine_sim::PresentationEvent;
            let mut impacts = sim.presentation_events().iter().filter_map(|e| match e {
                PresentationEvent::ProjectileArrived {
                    projectile,
                    contact_land,
                    pose,
                    ..
                } if *projectile == piece => Some((*pose, *contact_land)),
                _ => None,
            });
            let (pose, contact_land) = impacts.next().expect("contact");
            assert_eq!(impacts.next(), None);
            assert_eq!(contact_land, Some(land as u8));
            // Terrain attribution must not replace the physical flight pose.
            assert!(sim.presentation_events().iter().any(|event| matches!(event,
                PresentationEvent::EntityDestroyed { entity, pose: Some(last), .. }
                    if *entity == piece && *last == pose)));
        };
        check_contact(&m.sims[1], pieces, terrain);
        m.until(61);
        assert_eq!(
            m.sims[0].health(units[0]),
            Some((expected, 100)),
            "{terrain:?} {:?}",
            m.sims[0].diagnostics()
        );
        assert_eq!(m.sims[0].health(units[1]), Some((100, 100)));
        let on_deck = |unit| {
            let Command::Spawn {
                house,
                position,
                template,
            } = spawn(&s, PLAYER, unit, 12, 7)
            else {
                unreachable!()
            };
            Command::SpawnOnSurface {
                house,
                position,
                template,
                surface_id: 7,
            }
        };
        m.step(&[
            spawn(&s, PLAYER, "Test_Witness", 12, 7),
            on_deck("Test_Witness"),
            on_deck("Test_DropSample"),
        ]);
        let deck_piece = unit(&m.sims[0], &s, "Test_DropWeight");
        m.until(67);
        check_contact(&m.sims[1], deck_piece, engine_schema::LandType::Clear);
        let actors = find(&m.sims[0], &s, "Test_Witness");
        assert_eq!(actors.len(), 4);
        for id in actors {
            let at = m.sims[0].spatial_pose(id).unwrap();
            if at.position.cell_floor().x == 12 {
                assert_eq!(
                    m.sims[0].health(id),
                    Some((if at.surface_id == 7 { 80 } else { 100 }, 100))
                );
            }
        }
        assert!(m.sims[0].diagnostics().is_empty());
    }
}
