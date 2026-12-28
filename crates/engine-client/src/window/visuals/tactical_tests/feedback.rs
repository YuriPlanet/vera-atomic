// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::sidebar::SidebarDraw;
use crate::window::controls::{
    ControlGroups,
    tactical::{Feedback, Hud, Orders},
};
use engine_render_proto::{AimIntent, AimTarget};
use std::time::{Duration, Instant};

mod emphasis;

const STYLE: &str = r"
[TacticalFeedback]
Message.Rejected=Denied
Message.Lost=Lost
MessageLines=2
Name.Cart=NAME:TEST|Cart
Name.Depot=Depot
";

fn hud<'a>(
    scene: &'a SceneVisuals,
    frame: &'a RenderFramePacket,
    groups: &'a ControlGroups,
) -> Hud<'a> {
    Hud {
        producer: None,
        health_numbers: false,
        style: scene.config().unwrap().tactical.as_ref().unwrap(),
        frame,
        groups,
        hidden: scene.hidden_entities(),
        clip: [0., 0., 284., 192.],
        draws: vec![],
    }
}

fn labels(hud: &Hud<'_>) -> Vec<String> {
    hud.draws
        .iter()
        .filter_map(|draw| match draw {
            SidebarDraw::ClippedText { text, color, .. } if color[..3] != [0.; 3] => {
                Some(text.clone())
            }
            _ => None,
        })
        .collect()
}

fn label_ink(hud: &Hud<'_>, label: &str) -> [u8; 4] {
    hud.draws
        .iter()
        .rev()
        .find_map(|d| match d {
            SidebarDraw::ClippedText { text, color, .. } if text == label => {
                Some(color.map(|v| (v * 255.).round() as u8))
            }
            _ => None,
        })
        .expect("visible foreground label")
}

#[test]
fn tactical_tips_and_producer_retain_authored_ink_beside_linear_borders() {
    use crate::window::controls::tactical::{ProducerLabel, append_tip};
    let rules = format!("{RULES}\n[Condition:Preferred]\nOp=Cond_HasTag(Self,Rank)\n");
    let colors = ["3990c8"; 16].join(",");
    let (host, scene, _) = fixture_with(
        &rules,
        &format!("{STYLE}TipText=#DA7540\n[House:0]\nColors={colors}\n"),
    );
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let member = Handle(id(&host, "Cart", 0).to_wire());
    let cart = frame.entities.iter().find(|e| e.handle == member).unwrap();
    let condition = host
        .symbols()
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::Condition && s.name == "Preferred")
        .unwrap();
    let mut selection = crate::sidebar::SelectionRules::default();
    selection.preferred_producer =
        Some((engine_schema::ConditionId(condition.id), "Primary".into()));
    let groups = ControlGroups::default();
    let mut view = hud(&scene, &frame, &groups);
    view.producer = ProducerLabel::new(&selection, host.sim(), scene.config().unwrap(), 1.);
    view.producer_label(cart, [96., 48.]);
    assert_eq!(label_ink(&view, "Primary"), [0x39, 0x90, 0xC8, 255]);
    assert!(matches!(view.draws[0], SidebarDraw::Rect { color, .. }
        if color == crate::geometry::linear_rgba([0x39, 0x90, 0xC8])));
    append_tip(view.style, &mut view.draws, [20., 20.], "Cart", view.clip);
    assert_eq!(label_ink(&view, "Cart"), [0xDA, 0x75, 0x40, 255]);
}

#[test]
fn hover_delay_rechecks_visibility_and_pending_status_without_pointer_motion() {
    let (host, scene, _) = fixture_with(RULES, STYLE);
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let groups = ControlGroups::default();
    let mut state = Feedback::default();
    let handle = Handle(id(&host, "Cart", 0).to_wire());
    let start = Instant::now();
    let hidden = BTreeSet::from([handle]);
    let mut draw = |frame: &RenderFramePacket, t, cloak| {
        let mut view = hud(&scene, frame, &groups);
        if cloak {
            view.hidden = &hidden;
        }
        state.append_text(
            &mut view,
            start + Duration::from_millis(t),
            [282., 190.],
            Some(handle),
        );
        for d in &view.draws {
            if let SidebarDraw::Rect {
                rect: [l, t, r, b], ..
            } = d
            {
                assert!(*l >= 0. && *t >= 0. && *r <= 284. && *b <= 192.);
            }
        }
        labels(&view)
    };
    assert!(draw(&frame, 0, false).is_empty());
    assert!(draw(&frame, 999, false).is_empty());
    assert_eq!(draw(&frame, 1000, false), ["Cart"]);
    assert!(draw(&frame, 11000, false).is_empty());
    assert!(draw(&frame, 11001, true).is_empty());
    assert!(draw(&frame, 11002, false).is_empty());
    assert_eq!(draw(&frame, 12002, false), ["Cart"]);
    let mut pending = frame.clone();
    pending
        .entities
        .iter_mut()
        .find(|e| e.handle == handle)
        .unwrap()
        .blueprint_pending = true;
    assert!(draw(&pending, 12003, false).is_empty());
    assert!(draw(&pending, 14000, false).is_empty());
    hide(&mut frame, 3, 3);
    assert!(draw(&frame, 15000, false).is_empty());
    assert!(draw(&frame, 16001, false).is_empty());
}

#[test]
fn messages_limit_lifetime_and_previous_generation_ownership() {
    let (host, scene, _) = fixture_with(RULES, STYLE);
    let previous = host.snapshot_for(LOCAL_HOUSE, None);
    let groups = ControlGroups::default();
    let mut state = Feedback::default();
    let now = Instant::now();
    let lost = |name, owner| Cue {
        frame: previous.frame + 1,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
            entity: Handle(id(&host, name, owner).to_wire()),
            template: host.symbols().template(name).unwrap().0,
            pose: None,
            warhead: None,
        },
    };
    let mut current = previous.clone();
    current.entities.clear();
    let mut view = hud(&scene, &current, &groups);
    state.submitted(
        view.style,
        &Command::Stop {
            house: LOCAL_HOUSE,
            entities: vec![],
        },
        1,
        true,
        now,
    );
    state.observe(
        view.style,
        &previous,
        &current,
        &[lost("Cart", 0), lost("Depot", 1)],
        now,
    );
    state.append_text(&mut view, now, [0.; 2], None);
    assert_eq!(labels(&view), ["Denied", "Lost  Cart"]);
    view.draws.clear();
    state.observe(view.style, &previous, &current, &[lost("Depot", 0)], now);
    state.append_text(&mut view, now + Duration::from_millis(8639), [0.; 2], None);
    assert_eq!(labels(&view), ["Lost  Cart", "Lost  Depot"]);
    view.draws.clear();
    state.append_text(&mut view, now + Duration::from_millis(8640), [0.; 2], None);
    assert!(view.draws.is_empty());
}

#[test]
fn feedback_reads_committed_waypoints_aim_priority_and_exact_expiry() {
    let (mut host, scene, camera) = fixture_with(RULES, STYLE);
    let cart = id(&host, "Cart", 0);
    let handle = Handle(cart.to_wire());
    let selected = BTreeSet::from([handle]);
    let groups = ControlGroups::default();
    let mut state = Feedback::default();
    let terrain = TerrainIndex::new(host.terrain());
    for (append, x, y) in [(false, 6, 3), (true, 6, 6)] {
        let cmd = Command::Move {
            house: LOCAL_HOUSE,
            entities: vec![cart],
            target: CellCoord { x, y },
            append,
        };
        host.step(std::slice::from_ref(&cmd)).unwrap();
        state.submitted(
            scene.config().unwrap().tactical.as_ref().unwrap(),
            &cmd,
            host.sim().frame(),
            false,
            Instant::now(),
        );
    }
    let before = host.sim().state_hash();
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let draw = |f: &RenderFramePacket, selection: &BTreeSet<Handle>| {
        let mut geo = Geometry::empty(&scene.sprites);
        state.append_lines(
            &mut geo,
            &camera,
            &hud(&scene, f, &groups),
            Orders {
                scene: &scene,
                sim: host.sim(),
                terrain: &terrain,
                selection,
            },
        );
        geo.vertices
    };
    assert!(draw(&frame, &BTreeSet::new()).is_empty());
    let verts = draw(&frame, &selected);
    assert_eq!(verts.len(), 36);
    assert!(verts.iter().all(|v| v.color == [0., 1., 0., 1.]));
    assert_eq!(verts[12].position, verts[24].position);
    frame.frame += 24;
    let enemy = Handle(id(&host, "Depot", 1).to_wire());
    frame.aim_intents = Arc::from([AimIntent {
        source: handle,
        target: AimTarget::Entity(enemy),
    }]);
    let verts = draw(&frame, &selected);
    assert_eq!(verts.len(), 18);
    assert!(verts.iter().all(|v| v.color == [1., 0., 0., 1.]));
    hide(&mut frame, 1, 1);
    assert!(draw(&frame, &selected).is_empty());
    frame.aim_intents = Arc::from([AimIntent {
        source: handle,
        target: AimTarget::Cell { x: 4, y: 4 },
    }]);
    assert_eq!(draw(&frame, &selected).len(), 18);
    frame.frame += 1;
    assert!(draw(&frame, &selected).is_empty());
    assert_eq!(before, host.sim().state_hash());
}

#[test]
fn passenger_slots_read_actual_container_and_depleted_counter_hides_pip() {
    let rules = RULES
        .replace(
            "[Entity:Depot]",
            "[Tag:Host]\n[Entity:Depot]\nTags=Host\nContainer.Capacity=2",
        )
        .replace("[Entity:Cart]", "[Entity:Cart]\nEvents=Board")
        .replace("Initial=4", "Initial=0")
        + r"
[Filter:Host]
RequireTags=Host
[SearchArea:Nearby]
Radius=2
IndexTag=Host
TargetFilter=Host
[Effect:Board]
Op=Eff_EnterContainer(Self,Target)
[Event:Board]
Event=OnSpawn
Effect=Eff_SearchArea(Self,Nearby,Board)
";
    let visual = r"
[Pips:Depot]
Image=practice.shp
Palette=practice.pal
PassengerFrame=3
PassengerFrame.Cart=5
EmptyFrame=0
Columns=1
Offset=-12,12
Spacing=12,12
[Pips:Cart]
Image=practice.shp
Palette=practice.pal
Counter=Load
Slots=1
EmptyFrame=None
FullFrames=13
Offset=0,8
Spacing=4,5
";
    let (host, scene, camera) = fixture_with(&rules, visual);
    let depot = id(&host, "Depot", 0);
    let handle = Handle(depot.to_wire());
    assert_eq!(
        host.sim().container_templates(depot).collect::<Vec<_>>(),
        [host.symbols().template("Cart").unwrap()]
    );
    let draw = |host: &SessionHost, scene: &SceneVisuals, selection: BTreeSet<Handle>| {
        let frame = host.snapshot_for(LOCAL_HOUSE, None);
        let mut geo = Geometry::empty(&scene.sprites);
        append_meters_excluding(
            &mut geo,
            &camera,
            &frame,
            &scene.sprites,
            (scene.hidden_entities(), Some((scene, host))),
            &[],
            (&selection, None, None),
        );
        geo.textures
    };
    let p = &scene.config().unwrap().insignia.pips[&host.sim().template(depot).unwrap().0];
    let textures = draw(&host, &scene, BTreeSet::from([handle]));
    assert_eq!(textures.len(), 2);
    for i in [0, 5] {
        assert!(
            textures
                .iter()
                .any(|t| Arc::ptr_eq(&t.frame, scene.overlay_frame(&p.art, i).unwrap()))
        );
    }
    assert!(
        draw(
            &host,
            &scene,
            BTreeSet::from([Handle(id(&host, "Depot", 1).to_wire())])
        )
        .is_empty()
    );
    for (amount, expected) in [(0, 0), (10, 1)] {
        let base = RULES.replace("Initial=4", &format!("Initial={amount}"));
        let ammo = &visual[visual.find("[Pips:Cart]").unwrap()..];
        let (host, scene, _) = fixture_with(&base, ammo);
        let selected = BTreeSet::from([Handle(id(&host, "Cart", 0).to_wire())]);
        assert_eq!(draw(&host, &scene, selected).len(), expected);
    }
}

#[test]
fn reject_ambiguous_or_unbounded_feedback() {
    let c = compile_ini("r", RULES).unwrap();
    for field in [
        "GroupNumbers=1",
        "Name.NoSuch=Name",
        "Name.Cart=|fallback",
        "MessageLines=15",
        "MessageLines=0",
        "MessageDurationMs=0",
        "AttackColor=bad",
        "TargetLineTicks=9999",
    ] {
        let text = format!("[TacticalFeedback]\n{field}");
        assert!(
            VisualConfig::compile("v", &text, &c.rules, &c.symbols).is_err(),
            "{field}"
        );
    }
    assert!(
        VisualConfig::compile(
            "v",
            &VISUAL.replace("Counter=Load", "PassengerFrame=5"),
            &c.rules,
            &c.symbols
        )
        .is_err()
    );
}

#[test]
fn group_digit_fits_the_world_board_across_ui_sizes_and_viewport_edges() {
    use crate::sidebar_render::{append_sidebar, install_fonts, measure_height, measure_role};
    use crate::ui_canvas::{CanvasConfig, FontRole};

    let (host, scene, mut camera) = fixture_with(
        RULES,
        &format!("{STYLE}GroupNumbers=yes\nGroupX=-14\nGroupY=-26\nGroupColor=#A74D20\n"),
    );
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let member = Handle(id(&host, "Cart", 0).to_wire());
    let cart = frame.entities.iter().find(|e| e.handle == member).unwrap();
    let groups = ControlGroups::with_number(member, 9);
    camera.size = [1024., 768.];
    for zoom in [1., 1.5, 2., 12.] {
        camera.zoom = zoom;
        let draw = |percent: u16, body: &str, clip| {
            let ini = format!(
                "[UiLayouts]\nDefault=View\nFont.Body={body}\nFont.Group=System\nFontScale={percent}\n\
                [UiLayout:View]\nWidth=1024\nHeight=768\nRoots=Field\n[UiRegion:Field]\nType=Tactical\nDock=Fill\n"
            );
            let config = CanvasConfig::compile("group.ini", &ini, host.symbols()).unwrap();
            assert_eq!(config.display.font, percent);
            install_fonts(&config.fonts, None, None);
            let mut view = hud(&scene, &frame, &groups);
            view.clip = clip;
            view.number(&camera, cart, camera.center, None);
            view.draws
        };
        let full = [0., 0., 1024., 768.];
        let draws = draw(50, "GAME.FNT", full);
        assert_eq!(draws, draw(200, "System", full));
        let [
            SidebarDraw::Rect {
                rect: outer,
                color: rim,
            },
            SidebarDraw::Rect { rect: inner, .. },
            SidebarDraw::ClippedText {
                role,
                origin,
                text,
                scale,
                clip,
                ..
            },
        ] = &draws[..]
        else {
            panic!("group frame, fill and digit expected")
        };
        assert_eq!(*role, FontRole::Group);
        assert_eq!(text, "0");
        assert_eq!(*rim, crate::geometry::linear_rgba([0xA7, 0x4D, 0x20]));
        assert_eq!(outer[1], 384. - 24. * zoom, "flush with the health board");
        assert_eq!(*clip, inner.map(f32::round));
        let w = measure_role(*role, text, *scale);
        let h = measure_height(*role, text, *scale);
        assert!(origin[0] >= inner[0] - 0.01 && origin[0] + w <= inner[2] + 0.01);
        assert!(origin[1] >= inner[1] - 0.01 && origin[1] + h <= inner[3] + 0.01);

        let edge = ((inner[0] + inner[2]) * 0.5).round();
        let partial = draw(200, "System", [edge, 0., 1024., 768.]);
        let SidebarDraw::ClippedText {
            origin: same, clip, ..
        } = &partial[2]
        else {
            panic!("partly visible group digit expected")
        };
        assert_eq!(same, origin);
        assert_eq!(clip[0], edge);
        let mut geometry = Geometry::empty(&scene.sprites);
        append_sidebar(&mut geometry, &camera, &partial);
        assert_eq!(geometry.textures.len(), 1, "configured face at zoom {zoom}");
        let ink = geometry.textures[0].frame.rgba().as_chunks::<4>().0;
        assert!(ink.iter().any(|p| p[3] > 0));
        for pixel in ink.iter().filter(|p| p[3] > 0) {
            assert_eq!(
                pixel[..3],
                [0xA7, 0x4D, 0x20],
                "glyph cache must retain authored sRGB"
            );
        }
        let [x0, y0, x1, y1] = geometry.textures[0].rect;
        let [l, t] = camera.screen([x0, y0]);
        let [r, b] = camera.screen([x1, y1]);
        assert!(l >= clip[0] - 0.01 && t >= clip[1] - 0.01);
        assert!(r <= clip[2] + 0.01 && b <= clip[3] + 0.01);
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn gpu_tactical_group_route_hover_and_notices_stay_in_world_view() {
    let (mut host, scene, camera) = fixture_with(
        RULES,
        &format!("{VISUAL}{STYLE}HoverDelayMs=0\nGroupColor=#FF00FF\n"),
    );
    let cart = id(&host, "Cart", 0);
    let member = Handle(cart.to_wire());
    let selection = BTreeSet::from([member]);
    let groups = ControlGroups::with_member(member);
    let cmd = Command::Move {
        house: LOCAL_HOUSE,
        entities: vec![cart],
        target: CellCoord { x: 7, y: 3 },
        append: false,
    };
    host.step(std::slice::from_ref(&cmd)).unwrap();
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let mut view = hud(&scene, &frame, &groups);
    let mut feedback = Feedback::default();
    let now = Instant::now();
    feedback.confirm(frame.frame);
    feedback.submitted(view.style, &cmd, frame.frame, true, now);
    let mut geo = Geometry::empty(&scene.sprites);
    feedback.append_lines(
        &mut geo,
        &camera,
        &view,
        Orders {
            scene: &scene,
            sim: host.sim(),
            selection: &selection,
            terrain: &TerrainIndex::new(host.terrain()),
        },
    );
    append_meters_excluding(
        &mut geo,
        &camera,
        &frame,
        &scene.sprites,
        (scene.hidden_entities(), Some((&scene, &host))),
        &[],
        (&selection, None, Some(&mut view)),
    );
    feedback.append_text(&mut view, now, [267., 180.], Some(member));
    assert_eq!(labels(&view), ["9", "Denied", "Cart"]);
    crate::sidebar_render::append_sidebar(&mut geo, &camera, &view.draws);
    geo.set_world_clip(view.clip);
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let pixels = pollster::block_on(crate::gpu::render_offscreen(&camera, &terrain, &geo)).unwrap();
    let mut hits = [false; 4];
    for (i, p) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (i % 384, i / 384);
        if x >= 284 || y >= 192 {
            assert_eq!(p[..3], [0; 3]);
        }
        if x < 72 && y < 20 && p[1] > 200 {
            hits[0] = true;
        }
        if (167..194).contains(&x) && y < 96 && p[..3] == [255, 0, 255] {
            hits[1] = true;
        }
        if x > 230 && y > 118 && p[..3] == [0, 255, 0] {
            hits[2] = true;
        }
        if x > 235 && y > 155 && p[0] > 200 && p[1] > 160 {
            hits[3] = true;
        }
    }
    assert_eq!(hits, [true; 4]);
}

#[test]
fn tactical_localization_resolves_once_without_parsing_translated_text_as_ini() {
    let rules = compile_ini("r", RULES).unwrap();
    let mut style = VisualConfig::compile("v", STYLE, &rules.rules, &rules.symbols)
        .unwrap()
        .tactical
        .unwrap();
    let id = rules.symbols.template("Cart").unwrap().0;
    assert_eq!(style.label(id), Some("Cart"));
    let strings =
        crate::sidebar::StringTable::compile(None, Some(("s", "[Strings]\nName:Test=矿车|测试\n")))
            .unwrap();
    style.localize(&strings);
    assert_eq!(style.label(id), Some("矿车|测试"));
    assert_eq!(
        style.label(rules.symbols.template("Depot").unwrap().0),
        Some("Depot")
    );
}

#[test]
fn removal_consumers_choose_independently_without_a_reverse_layer() {
    use crate::presentation::audio::AudioConfig;
    use engine_render_proto::fx::{Point, Pose};
    let policy = "IgnoreDestroyedBy=Make\n";
    let (host, scene, _) = fixture_with(RULES, &format!("{STYLE}{policy}[DeathEffects]\n{policy}"));
    let cfg = scene.config().unwrap();
    let audio =
        "[Sound:Loss]\nAsset=loss.wav\nDuration=1\n[Cue:EntityDestroyed:Cart]\nSound=Loss\n";
    let quiet =
        AudioConfig::compile("a", &format!("[Audio]\n{policy}{audio}"), host.symbols()).unwrap();
    let loud = AudioConfig::compile("a", audio, host.symbols()).unwrap();
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    let mut after = before.clone();
    after.entities.clear();
    let destroyed = |ability| Cue {
        frame: before.frame + 1,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability,
            entity: Handle(id(&host, "Cart", 0).to_wire()),
            template: host.symbols().template("Cart").unwrap().0,
            pose: Some(Pose {
                position: Point { x: 0, y: 0, z: 0 },
                surface_id: 0,
                layer: engine_render_proto::Layer::Ground,
            }),
            warhead: None,
        },
    };
    let exit = destroyed(Some(host.symbols().ability("Make").unwrap().0));
    let loss = destroyed(None);
    assert!(cfg.exit_layer(&exit.kind).is_none());
    assert!(!cfg.death_effects.accepts(&exit.kind));
    assert!(cfg.death_effects.accepts(&loss.kind));
    assert_eq!(quiet.triggers(&[exit, loss]).len(), 1);
    assert_eq!(loud.triggers(&[exit, loss]).len(), 2);
    let groups = ControlGroups::default();
    let mut view = hud(&scene, &after, &groups);
    let mut feedback = Feedback::default();
    let now = Instant::now();
    feedback.observe(view.style, &before, &after, &[exit, loss], now);
    feedback.append_text(&mut view, now, [0.; 2], None);
    assert_eq!(labels(&view), ["Lost  Cart"]);
    for invalid in ["Make,Make", "Bogus", "Make,"] {
        let option = format!("IgnoreDestroyedBy={invalid}\n");
        assert!(AudioConfig::compile("a", &format!("[Audio]\n{option}"), host.symbols()).is_err());
        for section in ["TacticalFeedback", "DeathEffects"] {
            assert!(
                VisualConfig::compile(
                    "v",
                    &format!("[{section}]\n{option}"),
                    host.rules(),
                    host.symbols()
                )
                .is_err()
            );
        }
    }
}

#[test]
fn rings_follow_mobile_selection_aim_and_owned_placement() {
    let (host, scene, camera) = fixture_with(
        RULES,
        "[TacticalFeedback]\nRange.Cart=2,Pulse,Aim\nRange.Depot=1,Sweep,Select,Place\n",
    );
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let groups = ControlGroups::default();
    let terrain = TerrainIndex::new(host.terrain());
    let cart = Handle(id(&host, "Cart", 0).to_wire());
    let depot = Handle(id(&host, "Depot", 0).to_wire());
    let other = Handle(id(&host, "Depot", 1).to_wire());
    let draw = |frame: &RenderFramePacket, handle, aim, preview| {
        let mut geo = Geometry::empty(&scene.sprites);
        hud(&scene, frame, &groups).append_ranges(
            &mut geo,
            (&camera, &terrain),
            &BTreeSet::from([handle]),
            aim,
            preview,
            crate::window::controls::tactical::RangeContext {
                config: scene.config().unwrap(),
                sim: host.sim(),
                examined: None,
            },
        );
        geo.vertices.len()
    };
    assert_eq!(draw(&frame, cart, false, None), 0);
    let sweep = draw(&frame, depot, false, None);
    assert!(sweep > 0);
    assert!(draw(&frame, cart, true, None) > sweep);
    assert_eq!(draw(&frame, other, false, None), 0);
    frame
        .entities
        .iter_mut()
        .find(|e| e.handle == depot)
        .unwrap()
        .blueprint_pending = true;
    assert_eq!(draw(&frame, depot, false, None), 0);
    assert_eq!(draw(&frame, depot, false, Some((depot, [4., 4.]))), sweep);
    hide(&mut frame, 3, 3);
    assert_eq!(draw(&frame, cart, true, None), 0);
}

#[test]
fn receipt_merge_debits_visibility_and_expiry_use_independent_clocks() {
    let rules = format!(
        "{RULES}\n[Counter:Wallet]\nScope=House\nMin=0\nMax=1000\nInitial=0\n[Status:Pay]\nPeriod=10\nPulse=Earn\n[Event:Earn]\nEvent=OnCustomSignal(Earn)\nEffect=Eff_AddCounter(OwnerHouse,Wallet,1)\n"
    );
    let (host, scene, camera) = fixture_with(
        &rules,
        "[TacticalFeedback]\nAmount.Cart=Wallet,Pulse\nAmountCredit=#53BB60\nAmountDebit=#CF724A\n",
    );
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let groups = ControlGroups::default();
    let mut state = Feedback::default();
    let source = id(&host, "Cart", 0);
    let style = scene.config().unwrap().tactical.as_ref().unwrap();
    let item = |delta| engine_sim::CounterReceipt {
        source,
        pose: host.sim().spatial_pose(source).unwrap(),
        house: LOCAL_HOUSE,
        counter: host.symbols().counter("Wallet").unwrap(),
        event: engine_schema::EventId(style.receipts.values().next().unwrap().1[0]),
        delta,
    };
    let draw = |state: &Feedback, frame: &RenderFramePacket| {
        let mut view = hud(&scene, frame, &groups);
        state.append_amounts(&mut view, &camera);
        let values = labels(&view);
        for text in &values {
            let expected = if text.starts_with('+') {
                [0x53, 0xBB, 0x60, 255]
            } else {
                [0xCF, 0x72, 0x4A, 255]
            };
            assert_eq!(label_ink(&view, text), expected);
        }
        values
    };
    state.receipts(style, &frame, &[item(5), item(3)]);
    assert_eq!(draw(&state, &frame), ["+$8"]);
    for _ in 0..74 {
        state.advance_amounts();
    }
    assert_eq!(draw(&state, &frame), ["+$8"]);
    state.advance_amounts();
    assert!(draw(&state, &frame).is_empty());
    state.receipts(style, &frame, &[item(-2)]);
    assert_eq!(draw(&state, &frame), ["-$2"]);
    hide(&mut frame, 3, 3);
    state.receipts(style, &frame, &[]);
    frame.fog = None;
    assert!(draw(&state, &frame).is_empty());
}

#[test]
fn capture_notices_require_an_identified_ownership_change_and_do_not_repeat() {
    let style = format!("{STYLE}Message.OwnershipGained.Depot=NOTICE:TEST|Recovered\n");
    let (host, scene, _) = fixture_with(RULES, &style);
    let groups = ControlGroups::default();
    let current = host.snapshot_for(LOCAL_HOUSE, None);
    let depot = Handle(id(&host, "Depot", 0).to_wire());
    let now = Instant::now();
    for (known, authorized) in [(false, true), (true, false), (true, true)] {
        let mut state = Feedback::default();
        let mut before = current.clone();
        let mut after = current.clone();
        after.frame += 1;
        if known {
            before
                .entities
                .iter_mut()
                .find(|e| e.handle == depot)
                .unwrap()
                .identity = engine_render_proto::Identity::trusted(1);
        } else {
            before.entities.retain(|e| e.handle != depot);
        }
        if !authorized {
            before.observer = Some(1);
        }
        let mut view = hud(&scene, &after, &groups);
        for _ in 0..2 {
            state.observe(view.style, &before, &after, &[], now);
        }
        state.append_text(&mut view, now, [0.; 2], None);
        if known && authorized {
            assert_eq!(labels(&view), ["Recovered"]);
        } else {
            assert!(labels(&view).is_empty());
        }
    }
}
