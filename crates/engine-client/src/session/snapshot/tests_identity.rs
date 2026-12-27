// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The same borrowed appearance must yield the same observation, regardless of
//! the actor behind it. Exercise the real simulation, command and packet paths.
use super::*;
use crate::session::input::{InputCapability, InputRelation};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, EntityId, HouseSetup, Position};
use std::collections::BTreeSet;

const LOCAL: HouseId = HouseId(0);
const OTHER: HouseId = HouseId(1);
const RULES: &str = r#"
[FogOfWar]
Enabled=yes
ShareAllianceVision=no
[Tag:Identify]
[Tag:Private]
[UiSlot:Cargo]
[UiBinding:Stock]
Source=EntityCounter(Load)
VisualSlot=Cargo
[Counter:Load]
Scope=Entity
Min=0
Max=10
Initial=4
[SearchArea:Nearby]
Radius=6
[Ability:Shoot]
TriggerMode=Active
SearchArea=Nearby
[Entity:Scout]
Vitality.MaxHP=101
Vision.Radius=7
Abilities=Shoot
[Entity:Inspector]
Tags=Identify
Abilities=Shoot
[Entity:Beacon]
Tags=Identify
Vision.IdentityRadius=4
[Entity:First]
Vision.Radius=7
Vitality.MaxHP=80
Visibility.IdentityDetectorTag=Identify
Visibility.ManualAttack=yes
Tags=Private
Counters=Load
UiBindings=Stock
Abilities=Borrow,InjureA,Remove
[Entity:Second]
Vision.Radius=7
Vitality.MaxHP=200
Visibility.IdentityDetectorTag=Identify
Visibility.ManualAttack=yes
Abilities=Borrow,InjureB,Remove
[Entity:Tree]
[Entity:Hidden]
Visibility.IdentityDetectorTag=Identify
Visibility.StationaryOnly=yes
Vitality.MaxHP=120
Events=Blend
[Event:Blend]
Event=OnSpawn
Effect=Eff_SetAppearance(Self,Template(Tree,None))
[Ability:Borrow]
TriggerMode=Active
CastSteps=Choose
[CastStep:Choose]
Input=Entity
TargetFilter=Source
Context=yes
Effects=Eff_SetAppearance(Self,Copy(Target))
[Filter:Source]
RequireTags=Scout
[Ability:InjureA]
TriggerMode=Active
Effects=Eff_DealDamage(Self,40)
[Ability:InjureB]
TriggerMode=Active
Effects=Eff_DealDamage(Self,100)
[Ability:Remove]
TriggerMode=Active
Effects=Eff_DestroyEntity(Self)
"#;

fn pos(x: i32) -> Position {
    let center = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    Position {
        x: center(x),
        y: center(1),
    }
}

fn scene(actor: &str) -> SessionHost {
    let rules = compile_ini("identity.ini", RULES).unwrap();
    let map = StaticMap::from_cells(
        (0..10)
            .flat_map(|x| {
                (0..3).map(move |y| {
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
    .unwrap();
    let setup = [
        ("Scout", LOCAL, 1),
        ("Inspector", LOCAL, 2),
        (actor, OTHER, 4),
    ]
    .map(|(name, house, x)| Command::Spawn {
        template: rules.symbols.template(name).unwrap(),
        house,
        position: pos(x),
    });
    let mut host = SessionHost::new(
        map,
        rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        setup.into(),
    )
    .unwrap();
    host.enable_presentation();
    host.start_recording().unwrap();
    host.step(&[]).unwrap();
    host
}

fn id(host: &SessionHost, name: &str) -> EntityId {
    let sim = host.sim();
    sim.entities()
        .find(|&e| sim.template(e) == host.symbols().template(name))
        .unwrap()
}

fn cast(host: &mut SessionHost, actor: EntityId, name: &str) {
    host.step(&[Command::RequestAbility {
        house: OTHER,
        caster: actor.into(),
        ability: host.symbols().ability(name).unwrap(),
    }])
    .unwrap();
}

fn borrow(name: &str, injure: &str) -> (SessionHost, RenderFramePacket, EntityId) {
    let mut host = scene(name);
    let actor = id(&host, name);
    let source = id(&host, "Scout");
    assert_eq!(
        host.sim().context_cast(OTHER, actor, source),
        host.symbols().ability("Borrow")
    );
    cast(&mut host, actor, "Borrow");
    let cast_id = host.sim().cast_sessions(actor)[0].id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: OTHER,
        caster: actor.into(),
        cast: cast_id,
        target: AbilityTarget::Entity(source),
    }])
    .unwrap();
    let before = host.snapshot_for(LOCAL, None);
    cast(&mut host, actor, injure);
    let digest = host.sim().state_hash();
    let packet = host.snapshot_for(LOCAL, Some(&before));
    assert_eq!(host.sim().state_hash(), digest);
    (host, packet, actor)
}

#[test]
fn copied_uniform_uses_borrowed_camera_identity_not_control_or_private_cues() {
    let (mut world, packet, actor) = borrow("First", "InjureA");
    let (_, second, _) = borrow("Second", "InjureB");
    assert_eq!(packet, second);
    let handle = Handle(actor.to_wire());
    let observed = packet.entities.iter().find(|e| e.handle == handle).unwrap();
    assert_eq!(
        observed.identity,
        Identity::Appearance {
            house: Some(LOCAL.0),
            manual_attack: true
        }
    );
    assert_eq!(
        observed.template_id,
        world.symbols().template("Scout").unwrap().0
    );
    assert_eq!(
        observed.health,
        Some(Gauge {
            current: 50,
            maximum: 101
        })
    );
    assert!(observed.turret_facing.is_none());
    assert!(packet.meters.is_empty() && packet.transient_fx.cues.is_empty());
    let real = world.snapshot_for(OTHER, None);
    assert!(
        real.entities
            .iter()
            .any(|e| e.handle == handle && e.identity.controlled_by(OTHER.0))
    );
    assert!(real.meters.iter().any(|m| m.entity == handle));
    assert!(
        real.transient_fx
            .cues
            .iter()
            .any(|c| matches!(c.kind,CueKind::DamageApplied{entity,..} if entity==handle))
    );
    let input = world.input_frame(&packet, LOCAL).unwrap();
    assert_eq!(input.relation(handle), Some(InputRelation::Enemy));
    assert!(
        input
            .selected(&BTreeSet::from([handle]), InputCapability::Any)
            .is_empty()
    );
    let source = id(&world, "Scout");
    assert_eq!(
        input.attackers(&BTreeSet::from([Handle(source.to_wire()), handle]), actor),
        [source]
    );
    assert!(world.input_frame(&real, LOCAL).is_none());
    assert!(world.input_frame(&world.snapshot(), LOCAL).is_none());
    cast(&mut world, actor, "Remove");
    assert!(!world.sim().is_alive(actor));
    // Switching to an observer who saw only the uniform must not transfer
    // authenticated history from the previous viewer.
    assert!(
        world
            .snapshot_for(LOCAL, Some(&real))
            .transient_fx
            .cues
            .is_empty()
    );
    let replay = world.finish_recording().unwrap();
    assert_eq!(
        world.verify(&replay).unwrap().last(),
        Some(&world.sim().state_hash())
    );
    assert!(
        world
            .snapshot_for(LOCAL, Some(&packet))
            .transient_fx
            .cues
            .is_empty()
    );
}

#[test]
fn local_inspection_only_authorizes_its_shooter_and_does_not_rewrite_the_tree() {
    let mut host = scene("Hidden");
    let actor = id(&host, "Hidden");
    let handle = Handle(actor.to_wire());
    let scout = id(&host, "Scout");
    let inspector = id(&host, "Inspector");
    let packet = host.snapshot_for(LOCAL, None);
    let tree = packet.entities.iter().find(|e| e.handle == handle).unwrap();
    assert_eq!(
        tree.identity,
        Identity::Appearance {
            house: None,
            manual_attack: false
        }
    );
    assert_eq!(tree.template_id, host.symbols().template("Tree").unwrap().0);
    assert_eq!(
        (tree.health, tree.facing, tree.turret_facing),
        (None, 0, None)
    );
    let input = host.input_frame(&packet, LOCAL).unwrap();
    let mut selected = BTreeSet::from([Handle(scout.to_wire())]);
    assert_eq!(input.relation(handle), Some(InputRelation::Apparent));
    assert!(!input.selection_summary(&selected, Some(handle)).force_fire);
    assert!(input.attackers(&selected, actor).is_empty());
    selected.insert(Handle(inspector.to_wire()));
    let mixed = input.selection_summary(&selected, Some(handle));
    assert_eq!(mixed.hovered, Some(InputRelation::Enemy));
    assert!(mixed.force_fire);
    assert_eq!(input.attackers(&selected, actor), [inspector]);
    assert_eq!(packet, host.snapshot_for(LOCAL, None));
    host.step(&[Command::Spawn {
        template: host.symbols().template("Beacon").unwrap(),
        house: LOCAL,
        position: pos(6),
    }])
    .unwrap();
    let revealed = host.snapshot_for(LOCAL, Some(&packet));
    let known = revealed
        .entities
        .iter()
        .find(|e| e.handle == handle)
        .unwrap();
    assert_eq!(known.identity.known_house(), Some(OTHER.0));
    assert_eq!(
        known.template_id,
        host.symbols().template("Hidden").unwrap().0
    );
    assert!(!crate::presentation::can_interpolate(tree, known));
    assert_eq!(
        host.input_frame(&revealed, LOCAL)
            .unwrap()
            .attackers(&selected, actor)
            .len(),
        2
    );
    host.step(&[Command::Despawn {
        entity: id(&host, "Beacon"),
    }])
    .unwrap();
    let hidden = host.snapshot_for(LOCAL, Some(&revealed));
    assert!(hidden.entities.contains(tree));
    assert!(host.input_frame(&packet, LOCAL).is_none());
}

#[test]
fn masked_units_never_publish_actual_production_or_death_even_for_global_audio() {
    use crate::presentation::audio::AudioConfig;
    use engine_render_proto::fx::{Point, Pose};

    let (host, view, actor) = borrow("First", "InjureA");
    let cfg = AudioConfig::compile(
        "audio.ini",
        r#"
[Sound:Announcement]
Asset=notice.wav
Duration=1
Source=Global
[Cue:UnitProduced:First]
Sound=Announcement
[Cue:EntityDestroyed:First]
Sound=Announcement
[Cue:Weapon:Shoot]
Sound=Announcement
"#,
        host.symbols(),
    )
    .unwrap();
    let entity = Handle(actor.to_wire());
    let factory = Handle(id(&host, "Scout").to_wire());
    let template = host.symbols().template("First").unwrap().0;
    let pose = Pose {
        position: Point {
            x: pos(4).x.to_bits(),
            y: pos(4).y.to_bits(),
            z: 0,
        },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let mut cues = [
        CueKind::UnitProduced {
            entity,
            template,
            pose,
            factory,
        },
        CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: entity,
            source_template: template,
            ability: host.symbols().ability("Shoot").unwrap().0,
            source_pose: pose,
            facing: 0,
            target: None,
            aim: pose,
        },
        CueKind::EntityDestroyed {
            contact_source: None,
            entity,
            template,
            pose: Some(pose),
            ability: None,
            warhead: None,
        },
    ]
    .into_iter()
    .enumerate()
    .map(|(sequence, kind)| Cue {
        frame: view.frame,
        sequence: sequence as u32,
        kind,
    })
    .collect::<Vec<_>>();
    assert_eq!(cfg.triggers(&cues).len(), 3);
    fog::retain_feedback(
        &mut cues,
        &mut Vec::new(),
        &view.entities,
        Some(&view),
        view.fog.as_ref(),
        |_| true,
    );
    assert!(cues.is_empty());
    assert!(cfg.triggers(&cues).is_empty());
}
