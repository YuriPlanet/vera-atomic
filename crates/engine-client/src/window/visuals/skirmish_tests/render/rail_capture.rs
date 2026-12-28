// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{alamo::Alamo, *};
use crate::window::hud::{FrameContext, draw_for_frame};

fn spawn(host: &mut SessionHost, template: &str, at: CellCoord) -> EntityId {
    use engine_math::SimFixed;
    let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1 << 31));
    host.step(&[Command::Spawn {
        template: host.symbols().template(template).unwrap(),
        house: PLAYER,
        position: engine_sim::Position {
            x: center(at.x),
            y: center(at.y),
        },
    }])
    .unwrap();
    one(host, PLAYER, template)
}
fn deploy(host: &mut SessionHost, template: &str, at: CellCoord) {
    let entity = spawn(host, template, at);
    assert!(
        host.sim()
            .preview_blueprint_at(PLAYER, entity, at)
            .unwrap()
            .valid
    );
    let mut cast = CanvasCast::default();
    let request = cast
        .request(
            host,
            entity,
            host.symbols().ability("Ability_PlaceBuilding").unwrap(),
        )
        .unwrap();
    let receipt = host
        .step_with_ability_receipts(std::slice::from_ref(&request))
        .unwrap()
        .single(0);
    cast.after_step(host, Some(&request), receipt);
    let target = cast.current(host).unwrap().choose(AbilityTarget::Cell(at));
    host.step(&[target]).unwrap();
    assert_eq!(
        host.sim().is_blueprint_pending(entity),
        Some(false),
        "{template}"
    );
}

fn grant(host: &mut SessionHost, mcv_start: CellCoord) {
    // The test harness supplies infrastructure and power. Authorization, clocks,
    // radar, visibility, the shot and the collapsed state use the real session.
    let near = |x, y| CellCoord {
        x: mcv_start.x + x,
        y: mcv_start.y + y,
    };
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: host.symbols().counter("Power_Supply").unwrap(),
        delta: 1800,
    }])
    .unwrap();
    deploy(host, "GATECH", near(-5, -1));
    deploy(host, "GAWEAT", near(-1, 3));
    deploy(host, "GACSPH", near(3, 0));
    deploy(host, "AMRADR", near(-1, -5));
    let airport = spawn(host, "CAAIRP", near(4, -5));
    assert!(host.sim().position(airport).is_some());
    for _ in 0..3700 {
        host.step(&[]).unwrap();
    }
}

#[test]
#[ignore = "requires the local retail YR assets and an offscreen GPU adapter"]
fn retail_support_rail_real_capture() {
    let Alamo {
        ref host,
        side: actual_side,
        mut sidebar,
        mut state,
        mut minimap,
        mut camera,
        art,
        index,
        visual_ini,
        ..
    } = Alamo::start(0, grant);
    let frame = host.snapshot_for(PLAYER, None);
    let selected = BTreeSet::new();
    camera.center[0] += 88.;
    let (terrain, mut visuals, display_sprites) =
        super::canvas_world::scene(host, &frame, &art, &index, &visual_ini, &[]);
    // Isolate the cursor preview from the placed structure in the real match.
    // Only this projection is marked pending. The captured frame is unmodified.
    {
        let mut pending = frame.clone();
        let tech = one(host, PLAYER, "GATECH");
        let entity = pending
            .entities
            .iter_mut()
            .find(|e| e.handle.0 == tech.to_wire())
            .unwrap();
        let anchor = ((entity.x >> 32) as i32, (entity.y >> 32) as i32);
        entity.blueprint_pending = true;
        let mut scene = crate::sprite::SpriteScene::default();
        assert!(
            visuals
                .append_blueprint_preview(&mut scene, &pending, &index, tech, anchor, true)
                .unwrap()
        );
        let ghost = &scene.instances[0];
        assert_eq!(ghost.opacity, 0.25);
        assert!(!ghost.pickable && ghost.pick_through);
        let style = visuals.config().unwrap().tactical.as_ref().unwrap();
        for art in style.placement.as_ref().unwrap() {
            for frame_index in [0, 2] {
                let cell = visuals.overlay_frame(art, frame_index).unwrap();
                assert_eq!(
                    cell.rgba().as_chunks::<4>().0.iter().map(|c| c[3]).max(),
                    Some(64)
                );
            }
        }
        let (config, assets) = visuals.assets.as_mut().unwrap();
        let (config, mut assets) = assets.at(config, anchor.0, anchor.1);
        let source = frame
            .entities
            .iter()
            .find(|e| e.handle.0 == tech.to_wire())
            .unwrap();
        let (idx, mk) = config
            .layers(source.template_id)
            .iter()
            .enumerate()
            .find(|(_, layer)| {
                layer.state.event == Some(crate::visuals::Placement::Blueprint)
                    && layer.state.replace_body
            })
            .unwrap();
        let pose = crate::visuals::VisualPose::Idle {
            elapsed_frames: mk.visual.idle.duration() - 1,
        };
        let built = assets
            .resolve_layer_on_ramp(config, source, idx, pose, index.ramp(anchor.0, anchor.1))
            .unwrap();
        assert!(ghost.frame.rgba() == built.frame.rgba());
    }
    let fog_view = frame.fog.as_ref().expect("pack observer fog");
    let style = visuals.config().unwrap().fog_visual();
    let fog = geometry::FogRender {
        view: fog_view.clone(),
        smooth_edges: style.smooth_edges,
        shroud_color: style.shroud_color,
        fog_opacity: style.fog_opacity,
        shroud_mask: visuals.shroud_mask().cloned(),
        fog_mask: visuals.fog_mask().cloned(),
    };

    for name in ["expanded", "tooltip", "collapsed"] {
        if name == "collapsed" {
            sidebar.toggle_rail();
        }
        let cursor = if name == "tooltip" {
            state.rail_position(Some(0)).unwrap().2
        } else {
            [-1., -1.]
        };
        let mut draws = draw_for_frame(
            &mut state,
            FrameContext {
                host,
                frame: &frame,
                selection: &selected,
                camera: &camera,
                sidebar: Some(&mut sidebar),
                minimap: Some(&mut minimap),
                visuals: Some(&visuals),
                cursor,
                settings: Default::default(),
                side: actual_side,
                target: None,
                tactical: None,
            },
        )
        .unwrap();

        state.commit_presented(false);
        sidebar.commit_canvas_presented(&selected);
        let rail = state
            .config
            .nodes
            .iter()
            .find(|node| node.name == "Widget_SupportRail")
            .unwrap();
        let visuals_grid = sidebar
            .canvas_grid_visuals(rail.id, frame.frame, &selected)
            .unwrap_or_default();
        println!(
            "rail frame={} {name}: {:?}",
            frame.frame,
            visuals_grid.iter().map(|v| &v.caption).collect::<Vec<_>>()
        );
        if name == "expanded" {
            assert!(visuals_grid.iter().filter(|v| v.enabled).count() >= 2);
            assert_eq!(
                visuals_grid.iter().filter(|v| v.progress.is_some()).count(),
                3
            );
            assert!(!draws.iter().any(
                |d| matches!(d,SidebarDraw::ClippedText{text,..} if text=="Planning unavailable")
            ));
        }
        assert_eq!(visuals_grid.len(), if name == "collapsed" { 0 } else { 5 });
        if name == "tooltip" {
            assert!(
                draws
                    .iter()
                    .any(|d| matches!(d, SidebarDraw::Backdrop { sigma: 80, .. }))
            );
            assert!(!draws.iter().any(|d|matches!(d,SidebarDraw::ClippedText{text,..} if text.contains("$1") || text.contains("Charge:"))));
        }
        let config = visuals.config().unwrap();
        let mut feedback = crate::window::controls::tactical::Hud {
            producer: None,
            health_numbers: false,
            style: config.tactical.as_ref().unwrap(),
            frame: &frame,
            groups: &Default::default(),
            hidden: visuals.hidden_entities(),
            clip: state.layout.as_ref().unwrap().tactical,
            draws: Vec::new(),
        };
        feedback.append_clocks(host.sim(), config, 1.);
        // Two public timers. The three other support actions stay private.
        let labels = feedback
            .draws
            .iter()
            .filter_map(|d| match d {
                SidebarDraw::ClippedText { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(labels.len(), 2, "{labels:?}");
        assert!(labels.iter().all(|text| text.ends_with('%')));
        println!("public clocks: {labels:?}");
        draws.extend(feedback.draws);
        let mut geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &terrain,
            (&frame, &[], &display_sprites),
            &selected,
            None,
            &[],
        );
        geometry.set_fog(Some(fog.clone()));
        geometry.set_world_clip(state.layout.as_ref().unwrap().tactical);
        crate::sidebar_render::append_sidebar_with_font(
            &mut geometry,
            &camera,
            &draws,
            sidebar.font_path(),
        );
        let capture =
            pollster::block_on(profile_offscreen(&camera, &terrain, &geometry, 1)).unwrap();
        assert!(capture.draw_calls.terrain > 0 && capture.draw_calls.textures > 0);

        crate::window::visuals::capture::png("f17-rail-art", name, SCREEN, &capture.rgba);
    }
}
