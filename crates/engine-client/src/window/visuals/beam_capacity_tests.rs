// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Only eligible draws refused by a budget contribute to the opt-in audit.
use super::*;

const CAMERA: Camera = Camera {
    center: [0.; 2],
    zoom: 1.,
    size: [160.; 2],
};

#[test]
fn a_partially_drawn_beam_is_refused_once_and_a_culled_beam_never_counts() {
    let sprites = SpriteScene::default();
    let ray = ([0.; 3], [1., 0., 0.]);
    for kind in [BeamKind::Electric, BeamKind::Laser, BeamKind::Radiation] {
        let mut g = Geometry::empty(&sprites);
        g.audit_effects(&CAMERA);
        // Leave only the first span. Electric forks and parallel passes
        // may encounter the same limit repeatedly within one request.
        g.world_effect_vertices = geometry::MAX_WORLD_EFFECT_VERTICES - 6;
        draw_in_view(&mut g, &CAMERA, ray, style(kind), 41, 0, 1.);
        assert_eq!(g.vertices.len(), 6);
        assert_eq!(g.effect_refusals(), (0, 1));
        for (line, alpha) in [
            (([1_000., 0., 0.], [1_001., 0., 0.]), 1.),
            (([0.; 3], [0.; 3]), 1.),
            (ray, 0.),
        ] {
            draw_in_view(&mut g, &CAMERA, line, style(kind), 42, 0, alpha);
        }
        assert_eq!(g.effect_refusals(), (0, 1));
        draw_in_view(&mut g, &CAMERA, ray, style(kind), 43, 0, 1.);
        legacy(&mut g, &CAMERA, ray.0, ray.1, [1.; 4]);
        assert_eq!(g.effect_refusals(), (0, 3));
        assert_eq!(g.vertices.len(), 6);
    }
}

#[test]
fn ground_capacity_respects_shroud_viewport_and_the_cell_budget() {
    let sprites = SpriteScene::default();
    let terrain = TerrainIndex::new(&TerrainPacket {
        cells: [0, 1_000]
            .map(|x| Cell {
                x,
                y: 0,
                height: 0,
                blocked: false,
            })
            .into(),
    });
    let mut g = Geometry::empty(&sprites);
    g.audit_effects(&CAMERA);
    g.world_effect_vertices = geometry::MAX_WORLD_EFFECT_VERTICES;
    let mut seen = 0;
    let radiation = style(BeamKind::Radiation);
    ground(
        &mut g,
        &CAMERA,
        &terrain,
        (1_000, 0),
        radiation,
        1.,
        &mut seen,
    );
    g.set_fog(Some(FogRender::new(
        FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 1,
            height: 1,
            cells: vec![0].into(),
        },
        [0; 3],
        0.5,
    )));
    ground(&mut g, &CAMERA, &terrain, (0, 0), radiation, 1., &mut seen);
    assert_eq!((seen, g.effect_refusals()), (0, (0, 0)));
    g.set_fog(None);
    seen = MAX_GROUND_CELLS - 1;
    for _ in 0..2 {
        ground(&mut g, &CAMERA, &terrain, (0, 0), radiation, 1., &mut seen);
    }
    assert_eq!((seen, g.effect_refusals()), (MAX_GROUND_CELLS, (0, 1)));
    assert!(g.vertices.is_empty());
}

#[test]
fn world_batch_refusals_exclude_malformed_invisible_and_offscreen_samples() {
    let sprites = SpriteScene::default();
    let mut g = Geometry::empty(&sprites);
    g.world_effect_vertices = geometry::MAX_WORLD_EFFECT_VERTICES;
    let vertex = Vertex {
        position: [0.; 2],
        color: [1.; 4],
        depth: 0.,
    };
    let triangle = [[-1., -1.], [1., -1.], [0., 1.]].map(|position| Vertex { position, ..vertex });
    let fog = [[0.; 2]; 3];
    g.append_world_effect(&triangle, &fog);
    assert_eq!(g.effect_refusals(), (0, 0));
    g.audit_effects(&CAMERA);
    g.append_world_effect(&triangle, &fog[..2]);
    g.append_world_effect(&triangle, &[[f32::NAN; 2]; 3]);
    g.append_world_effect(
        &[Vertex {
            depth: f32::NAN,
            ..vertex
        }; 3],
        &fog,
    );
    g.append_world_effect(
        &[Vertex {
            position: [1_000.; 2],
            ..vertex
        }; 3],
        &fog,
    );
    g.append_world_effect(
        &[Vertex {
            color: [0.; 4],
            ..vertex
        }; 3],
        &fog,
    );
    assert_eq!(g.effect_refusals(), (0, 0));
    g.append_world_effect(&triangle, &fog);
    g.append_world_surface_effect(&triangle, &fog);
    g.append_emission(&triangle, &fog);
    assert_eq!(g.effect_refusals(), (3, 0));
    assert!(g.vertices.is_empty());
    g.set_world_clip([0., 0., 160., 160.]);
    g.append_overlay(&triangle);
    let (limited, truncated) = g.bounded_vertices(3);
    assert!(!truncated);
    assert_eq!(limited.effect_refusals(), (3, 0));
    assert_eq!(limited.vertices, triangle);
}
