// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::Cell;

#[test]
fn opaque_bezel_precedes_map_and_markers_and_uses_same_hit_rect() {
    use engine_render_proto::{Entity, Handle, Layer};
    let mut map = Minimap::new(&TerrainPacket::default());
    let layout = crate::sidebar::hud_layout::HudLayout::new([800, 600], 240, true, true);
    let rect = layout.radar_outer.unwrap();
    let inner = layout.radar_inner.unwrap();
    assert_eq!(
        inner,
        [rect[0] + 4.0, rect[1] + 4.0, rect[2] - 4.0, rect[3] - 4.0]
    );
    assert!(!crate::sidebar::hud_layout::HudLayout::contains(
        inner,
        [rect[0] + 1.0, rect[1] + 1.0]
    ));
    let world = [0.0, 0.0];
    let screen = map.screen(inner, world);
    let back = map.world_at(inner, screen);
    assert!((back[0] - world[0]).abs() < 0.001 && (back[1] - world[1]).abs() < 0.001);
    let frame = RenderFramePacket {
        entities: vec![Entity {
            handle: Handle(1),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }],
        ..Default::default()
    };
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [120.0, 120.0],
    };
    let draws = map.draws(rect, inner, layout.tactical, &camera, &frame);
    assert!(matches!(draws.first(), Some(SidebarDraw::Rect { rect: drawn, .. }) if *drawn == rect));
    assert!(draws.iter().skip(1).any(
        |draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == map.house_colors[0])
    ));
    // A hit on the old identity must not light up its substitute.
    let mut frame = frame;
    map.pulses.push_back(Pulse {
        at: 0,
        point: Point { x: 0, y: 0, z: 0 },
        hit: Some(Handle(1)),
        shown: 12,
        color: [255; 3],
        spin: 0.,
    });
    let [r, g, b] = crate::geometry::UNOWNED_RGB;
    for (house, expected) in [(Some(1), map.house_colors[1]), (None, [r, g, b, 1.])] {
        frame.entities[0].identity = engine_render_proto::Identity::Appearance {
            house,
            manual_attack: true,
        };
        let draws = map.draws(rect, inner, layout.tactical, &camera, &frame);
        assert!(
            draws
                .iter()
                .any(|d| matches!(d, SidebarDraw::Rect {color,..} if *color == expected))
        );
        assert!(
            !draws.iter().any(
                |d| matches!(d, SidebarDraw::Rect {color,..} if *color == map.house_colors[0])
            )
        );
    }
}

#[test]
fn projection_round_trips_and_drag_clamps() {
    let map = Minimap::new(&TerrainPacket {
        cells: vec![
            Cell {
                x: -2,
                y: 3,
                height: 1,
                blocked: false,
            },
            Cell {
                x: 8,
                y: 9,
                height: 0,
                blocked: true,
            },
        ],
    });
    let rect = [500.0, 4.0, 700.0, 140.0];
    let world = project_cell(-2, 3, 1);
    let back = map.world_at(rect, map.screen(rect, world));
    assert!((world[0] - back[0]).abs() < 0.001 && (world[1] - back[1]).abs() < 0.001);
    assert_eq!(map.world_at(rect, [-100.0, -100.0]), map.min);
    assert!(!crate::sidebar::hud_layout::HudLayout::contains(
        rect,
        [700.0, 30.0]
    ));
    assert!(map.terrain.len() <= GRID * GRID);
}

#[test]
fn aspect_fit_uses_same_rectangle_for_draw_hit_and_inverse() {
    let map = Minimap::new(&TerrainPacket {
        cells: vec![
            Cell {
                x: -8,
                y: 3,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 8,
                y: 9,
                height: 0,
                blocked: false,
            },
        ],
    });
    let rect = [0.0, 0.0, 400.0, 100.0];
    let content = map.content_rect(rect);
    assert!((content[2] - content[0]) < 400.0 || (content[3] - content[1]) < 100.0);
    assert!(!map.contains_map(rect, [0.0, 0.0]));
    let world = project_cell(0, 5, 0);
    let point = map.screen(rect, world);
    assert!(map.contains_map(rect, point));
    let inverse = map.world_at(rect, point);
    assert!((inverse[0] - world[0]).abs() < 0.001 && (inverse[1] - world[1]).abs() < 0.001);
    let zoomed = [20.0, 30.0, 220.0, 230.0];
    let inverse_zoomed = map.world_at(zoomed, map.screen(zoomed, world));
    assert!(
        (inverse_zoomed[0] - world[0]).abs() < 0.001
            && (inverse_zoomed[1] - world[1]).abs() < 0.001
    );
}

#[test]
fn event_pulses_are_bounded_and_expire() {
    use engine_render_proto::{
        Handle, Layer,
        fx::{Cue, Pose},
    };
    let mut map = Minimap::new(&TerrainPacket::default());
    let cue = Cue {
        frame: 10,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
            entity: Handle(1),
            template: 0,
            warhead: None,
            pose: Some(Pose {
                position: Point { x: 0, y: 0, z: 0 },
                layer: Layer::Ground,
                surface_id: 0,
            }),
        },
    };
    map.observe(
        &CueFrame {
            frame: 10,
            cues: vec![cue; MAX_PULSES + 10],
            ..Default::default()
        },
        &RenderFramePacket::default(),
        None,
    );
    assert_eq!(map.pulses.len(), MAX_PULSES);
    map.observe(
        &CueFrame {
            frame: 10 + PULSE_FRAMES,
            ..Default::default()
        },
        &RenderFramePacket::default(),
        None,
    );
    assert!(map.pulses.is_empty());
}

#[test]
fn fallback_colors_are_distinct_for_all_player_slots() {
    let map = Minimap::new(&TerrainPacket::default());
    for first in 0..32 {
        for second in first + 1..32 {
            assert_ne!(
                map.house_colors[first], map.house_colors[second],
                "slots {first} and {second}"
            );
        }
    }
    assert_ne!(map.house_colors[0], map.house_colors[8]);
}

#[test]
fn configured_house_colors_drive_dots_and_reset_after_removal() {
    use engine_render_proto::{Entity, Handle, Layer};
    use engine_schema::compile_ini;
    let compiled = compile_ini("demo.ini", crate::app::session::BASE_RULES).unwrap();
    let blue = vec!["0000ff"; 16].join(",");
    let red = vec!["ff0000"; 16].join(",");
    let text = format!("[House:0]\nColors={blue}\n[House:31]\nColors={red}\n");
    let config =
        VisualConfig::compile("colors.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
    let empty = VisualConfig::compile("empty.ini", "", &compiled.rules, &compiled.symbols).unwrap();
    let mut map = Minimap::new(&TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    });
    let fallback = map.house_colors;
    map.set_house_colors(Some(&config));
    assert_eq!(map.house_colors[0], [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(map.house_colors[31], [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(map.house_colors[1], fallback[1]);
    let frame = RenderFramePacket {
        entities: vec![Entity {
            handle: Handle(1),
            x: 1_i64 << 31,
            y: 1_i64 << 31,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: None,
        }],
        ..Default::default()
    };
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [800.0, 600.0],
    };
    let rect = [500.0, 0.0, 700.0, 150.0];
    let draws = map.draws(rect, rect, [0.0, 0.0, 500.0, 600.0], &camera, &frame);
    assert!(draws.iter().any(
        |draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == [0.0, 0.0, 1.0, 1.0])
    ));
    map.set_house_colors(Some(&empty));
    assert_eq!(map.house_colors, fallback);
    map.set_house_colors(Some(&config));
    map.set_house_colors(None);
    assert_eq!(map.house_colors, fallback);
}

#[test]
fn varying_ramp_selects_a_middle_bright_entry() {
    let compiled = engine_schema::compile_ini("demo.ini", crate::app::session::BASE_RULES).unwrap();
    let ramp = (0..16)
        .map(|i| format!("0000{:02x}", i * 16))
        .collect::<Vec<_>>()
        .join(",");
    let config = VisualConfig::compile(
        "colors.ini",
        &format!("[House:0]\nColors={ramp}\n"),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let mut map = Minimap::new(&TerrainPacket::default());
    map.set_house_colors(Some(&config));
    assert_eq!(map.house_colors[0], [0.0, 0.0, 192.0 / 255.0, 1.0]);
}
