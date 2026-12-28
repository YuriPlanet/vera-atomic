// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use engine_render_proto::Identity;
use engine_sim::{HouseId, HouseSetup};

const RULES: &str = "[FogOfWar]\nEnabled=yes\n[Tag:Pulse]\n[Entity:Site]\nVision.Radius=4\nAbilities=Wave\n\
[Ability:Wave]\nTriggerMode=Active\nCooldown=8\n\
Effects=Eff_Notify(Observed,Self,Pulse),Eff_Notify(Observed,Self,Pulse)\n";
const VIEWS: &str = "[Visual:Site]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nFireFLH.Wave=0,0,128\n\
[Animation:Echo]\nImage=anim.shp\nPalette=anim.pal\nFrames=2\nTicksPerFrame=1\n\
[AnimationBinding:Echo]\nTrigger=Notice\nSubject=Pulse\nOrigin=Port(Wave)\nAnimList=Echo\n";

#[test]
fn notice_binding_validates_the_grant_and_optional_mounted_port() {
    let p = compile_ini("rules", RULES).unwrap();
    let compile = |text: &str| VisualConfig::compile("views", text, &p.rules, &p.symbols);
    compile(VIEWS).unwrap();
    compile(&VIEWS.replace("Origin=Port(Wave)\n", "")).unwrap();
    for text in [
        VIEWS.replace("Subject=Pulse", "Subject=Missing"),
        VIEWS.replace("Subject=Pulse", "Subject=Pulse,Pulse"),
        VIEWS.replace("Port(Wave)", "Port(Absent)"),
        VIEWS.replace("Port(Wave)", "Aim"),
        VIEWS.replace("FireFLH.Wave=0,0,128\n", ""),
        VIEWS.replace("Trigger=Notice", "Trigger=TagEntered"),
        VIEWS
            .replace("Trigger=Notice", "Trigger=WeaponFired")
            .replace("Subject=Pulse", "Subject=Wave"),
        format!("{VIEWS}Follow=yes\n"),
        format!("{VIEWS}FlashTicks=8\n"),
    ] {
        assert!(compile(&text).is_err(), "{text}");
    }
}

fn field(pack: engine_schema::Compilation) -> SessionHost {
    let land = TerrainCell {
        height: 0,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (0..16)
            .flat_map(|y| (0..16).map(move |x| (CellCoord { x, y }, land)))
            .collect(),
    )
    .unwrap();
    let houses = [0, 1].map(|alliance| HouseSetup { side: 0, alliance });
    let mut host = SessionHost::new(map, pack, houses.to_vec(), vec![]).unwrap();
    host.enable_presentation();
    host
}

#[test]
fn only_one_visible_release_starts_at_the_committed_port_and_expires_in_place() {
    use crate::app::skirmish::pack::{request, spawn_at};
    let mut host = field(compile_ini("rules", RULES).unwrap());
    let ours = HouseId(0);
    let site = spawn_at(&mut host, "Site", ours, CellCoord { x: 6, y: 7 });
    let cfg = VisualConfig::compile("views", VIEWS, host.rules(), host.symbols()).unwrap();
    let view = || SceneVisuals::load(cfg.clone(), &Source, host.map().bounds()).unwrap();
    let mut live = view();
    let mut masked = view();
    let mut swapped = view();
    let mut stale = view();
    let observe = |scene: &mut SceneVisuals, host: &SessionHost, packet: &RenderFramePacket| {
        let before = host.sim().state_hash();
        assert_eq!(
            scene
                .update_with_terrain(packet, &[], &[], None, Some(host))
                .unwrap(),
            0
        );
        assert_eq!(host.sim().state_hash(), before);
        scene.animation_pool.len()
    };
    let before = host.snapshot_for(ours, None);
    assert_eq!(observe(&mut live, &host, &before), 0);
    host.step(&[request(&host, site, "Wave")]).unwrap();
    let release = host.snapshot_for(ours, None);
    assert!(host.sim().notices(ours).next().is_some());
    assert_eq!(host.sim().notices(HouseId(1)).count(), 0);
    let mut substitute = host.snapshot_for(ours, None);
    substitute.entities[0].identity = Identity::Appearance {
        house: None,
        manual_attack: false,
    };
    assert_eq!(observe(&mut masked, &host, &substitute), 0);
    assert_eq!(observe(&mut masked, &host, &release), 0);
    assert_eq!(observe(&mut swapped, &host, &release), 1);
    let enemy = host.snapshot_for(HouseId(1), None);
    assert_eq!(observe(&mut swapped, &host, &enemy), 0);
    assert_eq!(observe(&mut swapped, &host, &release), 0);
    for _ in 0..2 {
        assert_eq!(observe(&mut live, &host, &release), 1);
    }
    let point = live.animation_pool.instances[0].position;
    assert_eq!(point, [6.5, 7.5, 0.5]);
    assert_eq!(live.animation_pool.instances[0].owner, None);
    host.step(&[request(&host, site, "Wave")]).unwrap();
    assert_eq!(host.sim().notices(ours).count(), 0);
    assert_eq!(observe(&mut stale, &host, &release), 0);
    let mut next = host.snapshot_for(ours, None);
    next.entities[0].x += 1 << 32;
    assert_eq!(observe(&mut live, &host, &next), 1);
    assert_eq!(live.animation_pool.instances[0].position, point);
    host.step(&[]).unwrap();
    assert_eq!(observe(&mut live, &host, &host.snapshot_for(ours, None)), 0);
}

#[test]
fn psychic_deploy_commits_one_ring_body_sequence_and_sound_without_a_target() {
    use crate::app::skirmish::pack::{compiled_pack, request, scenario_file, spawn_at};
    use crate::presentation::audio::{AudioConfig, AudioEvent};
    use crate::window::visuals::building::Slots;
    let pack = compiled_pack();
    let text = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    let config = VisualConfig::compile("views", &text, &pack.rules, &pack.symbols).unwrap();
    let audio = crate::ini::read_bundle(&scenario_file("audio.ini"), 2 * 1024 * 1024).unwrap();
    let sound = AudioConfig::compile("audio", &audio, &pack.symbols).unwrap();
    for (name, skill, tag, start, z) in [
        ("YURI", "PsiWave", "Control_PulseReleased", 292, 140),
        (
            "YURIPR",
            "SuperPsiWave",
            "Control_SuperPulseReleased",
            265,
            330,
        ),
    ] {
        let mut host = field(pack.clone());
        let ours = HouseId(0);
        let actor = spawn_at(&mut host, name, ours, CellCoord { x: 5, y: 5 });
        let mut pool = Pool::default();
        let mut slots = Slots::default();
        host.step(&[request(&host, actor, skill)]).unwrap();
        let id = pack.symbols.tag(tag).unwrap();
        assert_eq!(host.sim().notices(ours).filter(|n| n.tag == id).count(), 1);
        let prompt = sound
            .trigger_ui(
                AudioEvent::Notice(id.0),
                None,
                host.sim().frame(),
                1,
                Point { x: 0, y: 0, z: 0 },
            )
            .unwrap();
        assert_eq!(sound.sound(prompt.sound).unwrap().asset, "iyurat2a");
        for age in 0..=15 {
            let frame = host.snapshot_for(ours, None);
            let mut obs = pool.begin(&config, &frame, Some(host.sim()));
            slots.begin();
            assert!(slots.observe_cues(Some(&config), &frame, &[]));
            slots.observe_notices(&frame, Some(&host), |notice| {
                assert_eq!(
                    pool.accept_notice(&config, &mut obs, notice, host.map().bounds()),
                    0
                );
            });
            let e = frame
                .entities
                .iter()
                .find(|e| e.handle == Handle(actor.to_wire()))
                .unwrap();
            let def = config.definition(e.template_id).unwrap();
            let pose = slots.notice_pose(def, e, None, &[], frame.frame);
            if age < 15 {
                let Some(VisualPose::Action {
                    action,
                    elapsed_frames,
                }) = pose
                else {
                    panic!("{name} {age}")
                };
                let seq = def.infantry.as_ref().unwrap();
                assert_eq!(seq.action("Deploy"), Some(action));
                assert_eq!(
                    seq.layout(action).unwrap().frame(0, elapsed_frames),
                    Some(start + age)
                );
            } else {
                assert!(pose.is_none());
            }
            slots.finish();
            assert_eq!(pool.len(), 1);
            let ring = &pool.instances[0];
            assert_eq!(config.animations.clips[ring.clip].visual.image, "ring1.shp");
            assert_eq!(
                ring.position[2],
                (e.z as f64 / CELL) as f32 + z as f32 / 256.
            );
            host.step(&[]).unwrap();
        }
    }
}
