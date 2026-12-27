// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::fog::FogCell;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseSetup, Position, ScopeTarget};

fn center(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup(enabled: bool) -> SessionHost {
    let rules = format!(
        "[FogOfWar]\nEnabled={}\nShareAllianceVision=no\nRadarCondition=Radar\n[Condition:Radar]\nOp=Cond_ValueGTE(Counter(OwnerHouse,Power),1)\n[Counter:Power]\nScope=House\nMin=0\nMax=10\nInitial=0\n[Counter:Ammo]\nScope=Entity\nMin=0\nMax=10\nInitial=3\n[UiSlot:Bar]\n[UiBinding:Meter]\nSource=EntityCounter(Ammo)\nVisualSlot=Bar\n[Entity:Scout]\nVision.Radius=1\n[CellField:Marker]\nMaxLevel=10\nDecayInterval=10\nLifetimePerLevel=10\nPulseInterval=5\nPulseSignal=P\n[Event:P]\nEvent=OnCustomSignal(P)\nGlobal=yes\n[Event:Mark]\nEvent=OnSpawn\nEffect=Eff_AddField(Self,Marker,5)\n[Entity:Enemy]\nEvents=Mark\nVitality.MaxHP=10\nCounters=Ammo\nUiBindings=Meter\nAbilities=Remove\n[Ability:Remove]\nTriggerMode=Active\nEffects=Eff_DestroyEntity(Self)\n[Entity:Ally]\n[TileResource:Ore]\nCapacity=10\nInterval=1000\nCells=Cell(2,1,3),Cell(7,1,6)\n",
        if enabled { "yes" } else { "no" }
    );
    let c = compile_ini("rules.ini", &rules).unwrap();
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
    let mut spawn = Vec::new();
    for (name, house, x) in [
        ("Scout", 0, 1),
        ("Enemy", 1, 2),
        ("Enemy", 1, 7),
        ("Ally", 2, 8),
    ] {
        spawn.push(Command::Spawn {
            template: c.symbols.template(name).unwrap(),
            house: HouseId(house),
            position: center(x, 1),
        });
    }
    SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
            HouseSetup {
                side: 2,
                alliance: 0,
            },
        ],
        spawn,
    )
    .unwrap()
}

#[test]
fn reused_packet_matches_fresh_and_clears_prior_observer_data() {
    let host = setup(true);
    let mut reused = host.snapshot();
    assert!(reused.entities.len() > host.snapshot_for(HouseId(0), None).entities.len());
    assert!(reused.meters.len() >= 2);
    assert_eq!(reused.fields.len(), 2);
    let entities_ptr = reused.entities.as_ptr();
    let meters_ptr = reused.meters.as_ptr();
    reused.meter_errors.push(MeterError {
        entity: Handle(123),
        binding: None,
    });
    reused.meter_budget_exhausted = true;
    host.snapshot_for_into(HouseId(0), None, &mut reused);
    assert_eq!(reused, host.snapshot_for(HouseId(0), None));
    assert_eq!(reused.entities.as_ptr(), entities_ptr);
    assert_eq!(reused.meters.as_ptr(), meters_ptr);
    assert_eq!(reused.fields.len(), 1);
    assert_eq!((reused.fields[0].x, reused.fields[0].level), (2, 5));
    assert_eq!(reused.meters.len(), 1);

    for observer in [HouseId(1), HouseId(31), HouseId(0)] {
        host.snapshot_for_into(observer, None, &mut reused);
        assert_eq!(reused, host.snapshot_for(observer, None));
    }
    let no_fog = setup(false);
    no_fog.snapshot_for_into(HouseId(0), None, &mut reused);
    assert_eq!(reused, no_fog.snapshot_for(HouseId(0), None));
    assert!(reused.fog.is_none());
    for budget in [0, 1, 65_536] {
        host.snapshot_observed_into(&[], budget, None, &mut reused);
        assert_eq!(reused, host.snapshot_with_budget(&[], budget));
    }
}

#[test]
fn observer_snapshot_filters_unseen_actors_resources_and_dynamic_alliances() {
    let mut host = setup(true);
    let observed = host.snapshot_for(HouseId(0), None);
    let fog = observed.fog.as_ref().unwrap();
    assert_eq!(observed.observer, Some(0));
    assert_eq!(fog.allied_houses, 0b101);
    assert_eq!(fog.get(2, 1), FogCell::Visible);
    assert_eq!(fog.get(7, 1), FogCell::Unexplored);
    assert_eq!(fog.get(-1, 1), FogCell::Unexplored);
    assert!(
        observed
            .entities
            .iter()
            .any(|e| e.identity.known_house() == Some(1) && e.x >> 32 == 2)
    );
    assert!(
        !observed
            .entities
            .iter()
            .any(|e| e.identity.known_house() == Some(1) && e.x >> 32 == 7)
    );
    assert_eq!(observed.meters.len(), 1);
    assert!(
        observed
            .entities
            .iter()
            .any(|e| e.handle == observed.meters[0].entity && e.x >> 32 == 2)
    );
    assert!(
        observed
            .entities
            .iter()
            .any(|e| e.identity.known_house() == Some(2) && e.x >> 32 == 8)
    );
    assert_eq!(
        observed
            .resources
            .iter()
            .map(|r| (r.x, r.amount))
            .collect::<Vec<_>>(),
        [(2, 3)]
    );
    assert!(!observed.radar_enabled);
    let power = host.symbols().counter("Power").unwrap();
    host.step(&[
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: power,
            delta: 1,
        },
        Command::SetAlliance {
            house: HouseId(2),
            alliance: 2,
        },
    ])
    .unwrap();
    let separated = host.snapshot_for(HouseId(0), Some(&observed));
    assert!(separated.radar_enabled);
    assert_eq!(separated.fog.as_ref().unwrap().allied_houses, 1);
    assert!(
        !separated
            .entities
            .iter()
            .any(|e| e.identity.known_house() == Some(2))
    );
    let scout_template = host.symbols().template("Scout").unwrap();
    let scout = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(scout_template))
        .unwrap();
    host.step(&[Command::Despawn { entity: scout }]).unwrap();
    let lost = host.snapshot_for(HouseId(0), Some(&separated));
    assert_eq!(lost.fog.as_ref().unwrap().get(2, 1), FogCell::Fog);
    assert!(
        !lost
            .entities
            .iter()
            .any(|e| e.identity.known_house() == Some(1))
    );
    assert!(lost.meters.is_empty());
    assert!(lost.resources.is_empty());
    let invalid = host.snapshot_for(HouseId(31), Some(&lost));
    assert!(!invalid.radar_enabled && invalid.entities.is_empty() && invalid.resources.is_empty());
    assert_eq!(invalid.fog.as_ref().unwrap().get(2, 1), FogCell::Unexplored);
}

#[test]
fn destroyed_cues_require_current_cell_visibility_and_same_observer_previous_frame() {
    use engine_render_proto::fx::CueKind;
    let mut host = setup(true);
    host.enable_presentation();
    let own_previous = host.snapshot_for(HouseId(0), None);
    let other_previous = host.snapshot_for(HouseId(1), None);
    let raw_previous = host.snapshot();
    let template = host.symbols().template("Enemy").unwrap();
    let ids = host
        .sim()
        .entities()
        .filter(|&id| host.sim().template(id) == Some(template))
        .collect::<Vec<_>>();
    let visible = *ids
        .iter()
        .find(|&&id| host.sim().position(id).unwrap().cell_floor().x == 2)
        .unwrap();
    let hidden = *ids
        .iter()
        .find(|&&id| host.sim().position(id).unwrap().cell_floor().x == 7)
        .unwrap();
    let ability = host.symbols().ability("Remove").unwrap();
    host.step(&[
        Command::RequestAbility {
            house: HouseId(1),
            caster: visible.into(),
            ability,
        },
        Command::RequestAbility {
            house: HouseId(1),
            caster: hidden.into(),
            ability,
        },
    ])
    .unwrap();
    let raw = host.snapshot();
    assert_eq!(
        raw.transient_fx
            .cues
            .iter()
            .filter(|cue| matches!(cue.kind, CueKind::EntityDestroyed { .. }))
            .count(),
        2
    );
    let after = host.snapshot_for(HouseId(0), Some(&own_previous));
    let mut reused = raw.clone();
    host.snapshot_for_into(HouseId(0), Some(&own_previous), &mut reused);
    assert_eq!(reused, after);
    let destroyed: Vec<_> = after
        .transient_fx
        .cues
        .iter()
        .filter_map(|cue| match cue.kind {
            CueKind::EntityDestroyed { entity, .. } => Some(entity),
            _ => None,
        })
        .collect();
    assert_eq!(destroyed, [Handle(visible.to_wire())]);
    assert!(after.transient_fx.audio_triggers.is_empty());
    assert_eq!(after.transient_fx.dropped, 0);
    let wrong_observer = host.snapshot_for(HouseId(0), Some(&other_previous));
    host.snapshot_for_into(HouseId(0), Some(&other_previous), &mut reused);
    assert_eq!(reused, wrong_observer);
    let unrestricted_previous = host.snapshot_for(HouseId(0), Some(&raw_previous));
    let mut stale = own_previous.clone();
    stale.frame = stale.frame.saturating_sub(1);
    let stale_previous = host.snapshot_for(HouseId(0), Some(&stale));
    host.snapshot_for_into(HouseId(0), Some(&stale), &mut reused);
    assert_eq!(reused, stale_previous);
    assert!(wrong_observer.transient_fx.cues.is_empty());
    assert!(unrestricted_previous.transient_fx.cues.is_empty());
    assert!(stale_previous.transient_fx.cues.is_empty());
}

#[test]
fn same_frame_lost_sight_hides_even_previously_observed_death() {
    let mut host = setup(true);
    host.enable_presentation();
    let previous = host.snapshot_for(HouseId(0), None);
    let scout = host.symbols().template("Scout").unwrap();
    let enemy = host.symbols().template("Enemy").unwrap();
    let sight = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(scout))
        .unwrap();
    let target = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(enemy)
                && host.sim().position(id).unwrap().cell_floor().x == 2
        })
        .unwrap();
    let ability = host.symbols().ability("Remove").unwrap();
    host.step(&[
        Command::RequestAbility {
            house: HouseId(1),
            caster: target.into(),
            ability,
        },
        Command::Despawn { entity: sight },
    ])
    .unwrap();
    assert!(host.snapshot().transient_fx.cues.iter().any(|cue| matches!(cue.kind, engine_render_proto::fx::CueKind::EntityDestroyed { entity, .. } if entity == Handle(target.to_wire()))));
    let after = host.snapshot_for(HouseId(0), Some(&previous));
    assert_eq!(after.fog.as_ref().unwrap().get(2, 1), FogCell::Fog);
    assert!(after.transient_fx.cues.iter().all(|cue| !matches!(cue.kind, engine_render_proto::fx::CueKind::EntityDestroyed { entity, .. } if entity == Handle(target.to_wire()))));
}

#[test]
fn no_fog_keeps_unrestricted_snapshot_and_observer_visibility_defaults() {
    let host = setup(false);
    let raw = host.snapshot();
    assert!(raw.fog.is_none() && raw.observer.is_none() && raw.radar_enabled);
    let observed = host.snapshot_for(HouseId(0), None);
    assert!(observed.fog.is_none());
    assert_eq!(observed.entities.len(), raw.entities.len());
    assert_eq!(observed.resources, raw.resources);
    assert!(
        !observed.radar_enabled,
        "radar condition is independent of fog"
    );
    let invalid = host.snapshot_for(HouseId(31), None);
    assert!(!invalid.radar_enabled && invalid.entities.is_empty() && invalid.resources.is_empty());
    assert_eq!(invalid.fog.as_ref().unwrap().get(2, 1), FogCell::Unexplored);
}

#[test]
fn cloak_capable_enemy_death_is_not_inferred_from_stale_observation() {
    for (enabled, allied_before) in [(true, false), (true, true), (false, false)] {
        let text = format!(
            "[FogOfWar]\nEnabled={}\n[Tag:Cloaked]\n[Tag:Detector]\n[Entity:Scout]\nVision.Radius=2\n[Entity:Enemy]\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\nAbilities=Vanish\n[Ability:Vanish]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Cloaked,true),Eff_DestroyEntity(Self)\n",
            if enabled { "yes" } else { "no" }
        );
        let c = compile_ini("rules.ini", &text).unwrap();
        let map = StaticMap::from_cells(
            (0..5)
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
        let scout = c.symbols.template("Scout").unwrap();
        let enemy = c.symbols.template("Enemy").unwrap();
        let ability = c.symbols.ability("Vanish").unwrap();
        let mut host = SessionHost::new(
            map,
            c,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 1,
                    alliance: u32::from(!allied_before),
                },
            ],
            vec![
                Command::Spawn {
                    template: scout,
                    house: HouseId(0),
                    position: center(1, 1),
                },
                Command::Spawn {
                    template: enemy,
                    house: HouseId(1),
                    position: center(2, 1),
                },
            ],
        )
        .unwrap();
        host.enable_presentation();
        let id = host
            .sim()
            .entities()
            .find(|&id| host.sim().template(id) == Some(enemy))
            .unwrap();
        let before = host.snapshot_for(HouseId(0), None);
        assert!(
            before
                .entities
                .iter()
                .any(|entity| entity.handle == Handle(id.to_wire()))
        );
        let mut commands = Vec::new();
        if allied_before {
            commands.push(Command::SetAlliance {
                house: HouseId(1),
                alliance: 1,
            });
        }
        commands.push(Command::RequestAbility {
            house: HouseId(1),
            caster: id.into(),
            ability,
        });
        host.step(&commands).unwrap();
        assert!(host.snapshot().transient_fx.cues.iter().any(|cue| matches!(cue.kind, engine_render_proto::fx::CueKind::EntityDestroyed { entity, .. } if entity == Handle(id.to_wire()))));
        let after = host.snapshot_for(HouseId(0), Some(&before));
        let exposed = after.transient_fx.cues.iter().any(|cue| matches!(cue.kind, engine_render_proto::fx::CueKind::EntityDestroyed { entity, .. } if entity == Handle(id.to_wire())));
        assert!(
            !exposed,
            "a previous sighting cannot prove current visibility, even without fog"
        );
    }
}

#[test]
fn enemy_observer_does_not_receive_pending_blueprints() {
    let rules =
        "[Entity:Scout]\nVision.Radius=8\n[Entity:Yard]\nBlueprint=yes\nFootprint=Offset(0,0)\n";
    let c = compile_ini("rules.ini", rules).unwrap();
    let map = StaticMap::from_cells(
        (0..6)
            .flat_map(|x| {
                (0..6).map(move |y| {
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
    let scout = c.symbols.template("Scout").unwrap();
    let yard = c.symbols.template("Yard").unwrap();
    let host = SessionHost::new(
        map,
        c,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        vec![
            Command::Spawn {
                template: yard,
                house: HouseId(0),
                position: center(2, 2),
            },
            Command::Spawn {
                template: scout,
                house: HouseId(1),
                position: center(2, 2),
            },
        ],
    )
    .unwrap();

    let pending_id = host
        .sim()
        .entities()
        .find(|&id| host.sim().is_blueprint_pending(id) == Some(true))
        .expect("spawned pending blueprint");
    let pending_handle = Handle(pending_id.to_wire());

    let owner_frame = host.snapshot_for(HouseId(0), None);
    assert!(
        owner_frame
            .entities
            .iter()
            .any(|entity| entity.handle == pending_handle && entity.blueprint_pending),
        "owner keeps pending blueprint handle so sidebar READY detection still works"
    );

    let enemy_frame = host.snapshot_for(HouseId(1), None);
    assert!(
        enemy_frame
            .entities
            .iter()
            .all(|entity| entity.handle != pending_handle),
        "enemy observer must not receive another house's unplaced pending blueprint"
    );
}

#[test]
fn disclosure_exposes_a_visible_shot_and_not_a_hidden_actors_identity_or_sound() {
    use crate::presentation::AudioKey;
    for fog in [false, true] {
        for hidden in [false, true] {
            let ini = format!(
                "[FogOfWar]\nEnabled={}\nShareAllianceVision=no\n\
                [Tag:Hidden]\n[Tag:Detector]\n[Entity:Emitter]\n{}\
                Visibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
                Vision.Radius=7\nAbilities=ACT\nEvents=Expose\n\
                [Event:Expose]\nEvent=OnFire\nEffect=Eff_RevealArea(Self,3,1,Beneficiary=Target,IfHidden=yes)\n\
                [Entity:Recipient]\nVitality.MaxHP=200\nVision.Radius=1\n\
                [Ability:ACT]\nSearchArea=Range\nTriggerMode=Auto\nChargeTime=2\nCooldown=5\nEffects=Eff_DealDamage(Target,1)\n\
                [SearchArea:Range]\nRadius=7\n",
                if fog { "yes" } else { "no" },
                if hidden { "Tags=Hidden\n" } else { "" }
            );
            let compiled = compile_ini("observed.ini", &ini).unwrap();
            let emitter = compiled.symbols.template("Emitter").unwrap();
            let recipient = compiled.symbols.template("Recipient").unwrap();
            let ability = compiled.symbols.ability("ACT").unwrap().0;
            let sounds = [
                AudioRule {
                    key: AudioKey::Weapon(ability),
                    sound: 7,
                },
                AudioRule {
                    key: AudioKey::Charge(ability),
                    sound: 6,
                },
            ];
            let cell = TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map =
                StaticMap::from_cells((0..10).map(|x| (CellCoord { x, y: 0 }, cell)).collect())
                    .unwrap();
            let mut host = SessionHost::new(
                map,
                compiled,
                (0..3)
                    .map(|side| HouseSetup {
                        side,
                        alliance: side,
                    })
                    .collect(),
                Vec::new(),
            )
            .unwrap();
            host.enable_presentation();
            host.step(&[
                Command::Spawn {
                    template: emitter,
                    house: HouseId(0),
                    position: center(1, 0),
                },
                Command::Spawn {
                    template: recipient,
                    house: HouseId(1),
                    position: center(7, 0),
                },
            ])
            .unwrap();
            let started = host.snapshot_for(HouseId(1), None);
            assert_eq!(
                audio_triggers(&started.transient_fx.cues, &sounds).len(),
                usize::from(!fog && !hidden)
            );
            host.step(&[]).unwrap();
            let previous = host.snapshot_for(HouseId(1), Some(&started));
            host.step(&[]).unwrap();
            let hash = host.sim().state_hash();
            assert_eq!(
                audio_triggers(&host.snapshot().transient_fx.cues, &sounds).len(),
                1
            );
            let mut frame = host.snapshot_for(HouseId(1), Some(&previous));
            let has_emitter = |frame: &RenderFramePacket| {
                frame.entities.iter().any(|e| e.template_id == emitter.0)
            };
            assert_eq!(has_emitter(&frame), !hidden);
            assert_eq!(
                audio_triggers(&frame.transient_fx.cues, &sounds).len(),
                usize::from(!hidden)
            );
            assert!(
                frame
                    .transient_fx
                    .cues
                    .iter()
                    .any(|c| matches!(c.kind, CueKind::DamageApplied { .. }))
            );
            if hidden {
                assert!(frame.aim_intents.is_empty());
            }
            host.snapshot_for_into(HouseId(2), Some(&previous), &mut frame);
            if fog || hidden {
                assert!(!has_emitter(&frame));
                assert!(audio_triggers(&frame.transient_fx.cues, &sounds).is_empty());
                assert!(frame.aim_intents.is_empty());
            }
            assert_eq!(host.sim().state_hash(), hash);
            host.step(&[]).unwrap();
            if fog {
                let next = host.snapshot_for(HouseId(1), Some(&frame));
                assert!(!has_emitter(&next));
                assert!(next.aim_intents.is_empty());
            }
        }
    }
}

#[test]
fn shared_vision_discloses_positions_and_committed_shots_but_not_another_houses_orders() {
    for mask in [false, true] {
        let input = format!(
            "[FogOfWar]\nEnabled={}\nShareAllianceVision=yes\n\
            [Entity:Observer]\nVision.Radius=5\n\
            [Entity:Actor]\nVision.Radius=5\nAbilities=Cast\n\
            [Entity:Mark]\nVitality.MaxHP=100\nVision.Radius=5\n\
            [SearchArea:Range]\nRadius=5\n[SearchArea:Spot]\nRadius=0.5\nMaxTargets=1\n\
            [Effect:Direct]\nOp=Eff_DealDamage(Target,1)\n\
            [Ability:Cast]\nSearchArea=Range\nChargeTime=5\nCooldown=5\nTriggerMode=Auto\n\
            Effects=Direct,Eff_SearchArea(TargetCell,Spot,Direct)\n",
            if mask { "yes" } else { "no" }
        );
        let c = compile_ini("intent.ini", &input).unwrap();
        let cell = TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map =
            StaticMap::from_cells((0..6).map(|x| (CellCoord { x, y: 0 }, cell)).collect()).unwrap();
        let actors = ["Actor", "Observer", "Mark"]
            .into_iter()
            .enumerate()
            .map(|(house, name)| Command::Spawn {
                template: c.symbols.template(name).unwrap(),
                house: HouseId(house as u32),
                position: center(1 + house as i32, 0),
            })
            .collect();
        let mut host = SessionHost::new(
            map,
            c,
            [0, 0, 1]
                .map(|alliance| HouseSetup { side: 0, alliance })
                .to_vec(),
            actors,
        )
        .unwrap();
        host.enable_presentation();
        let owner = HouseId(0);
        let first = |house| {
            host.sim()
                .entities()
                .find(|&id| host.sim().owner(id) == Some(house))
                .unwrap()
        };
        let caster = first(owner);
        let victim = first(HouseId(2));
        for target in [
            engine_sim::AbilityTarget::Entity(victim),
            engine_sim::AbilityTarget::Cell(CellCoord { x: 3, y: 0 }),
        ] {
            host.step(&[Command::ForceAttack {
                house: owner,
                entities: vec![caster],
                target,
            }])
            .unwrap();
            assert_eq!(host.snapshot_for(owner, None).aim_intents.len(), 1);
            assert_eq!(host.snapshot().aim_intents.len(), 1);
            for viewer in [HouseId(1), HouseId(2)] {
                let observed = host.snapshot_for(viewer, None);
                assert_eq!(observed.entities.len(), 3);
                assert!(
                    observed.aim_intents.is_empty(),
                    "uncommitted intent for {viewer:?}, mask={mask}"
                );
            }
        }
        for _ in 0..5 {
            host.step(&[]).unwrap();
        }
        for viewer in [HouseId(1), HouseId(2)] {
            let frame = host.snapshot_for(viewer, None);
            assert!(frame.transient_fx.cues.iter().any(|e|matches!(e.kind, CueKind::WeaponFired{source,..} if source==Handle(caster.to_wire()))));
        }
    }
}

#[test]
fn visible_shooter_and_victim_do_not_disclose_a_concealed_projectile() {
    for fog in [false, true] {
        for secret in [false, true] {
            let ini = format!(
                "[FogOfWar]\nEnabled={}\nShareAllianceVision=no\n\
                [Tag:Mask]\n[Tag:Sight]\n\
                [Entity:Sender]\nAbilities=Send\nVision.Radius=6\n\
                [Entity:Receiver]\nVitality.MaxHP=100\nVision.Radius=6\n\
                [Ability:Send]\nTriggerMode=Auto\nSearchArea=Range\nCooldown=50\nEffects=Eff_SpawnEntity(Packet)\n\
                [SearchArea:Range]\nRadius=6\n\
                [Entity:Packet]\nLocomotor=Path\nEvents=Deliver\n{}\
                [Event:Deliver]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,1),Eff_DestroyEntity(Self)\n\
                [Locomotor:Path]\nMode=Ballistic\nLinear.Speed=32\n",
                if fog { "yes" } else { "no" },
                if secret {
                    "Tags=Mask\nVisibility.HiddenTag=Mask\nVisibility.DetectorTag=Sight\n"
                } else {
                    ""
                }
            );
            let c = compile_ini("feedback.ini", &ini).unwrap();
            let packet = c.symbols.template("Packet").unwrap().0;
            let cell = TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map =
                StaticMap::from_cells((0..8).map(|x| (CellCoord { x, y: 0 }, cell)).collect())
                    .unwrap();
            let spawns = ["Sender", "Receiver"].map(|id| Command::Spawn {
                template: c.symbols.template(id).unwrap(),
                house: HouseId(u32::from(id == "Receiver")),
                position: center(if id == "Receiver" { 5 } else { 1 }, 0),
            });
            let mut host = SessionHost::new(
                map,
                c,
                (0..2)
                    .map(|side| HouseSetup {
                        side,
                        alliance: side,
                    })
                    .collect(),
                Vec::new(),
            )
            .unwrap();
            host.enable_presentation();
            let mut last = None;
            let mut observed = [0; 3];
            let mut actual = [0; 3];
            for tick in 0..12 {
                host.step(if tick == 0 { &spawns } else { &[] }).unwrap();
                let pov = host.snapshot_for(HouseId(1), last.as_ref());
                if tick == 0 {
                    assert_eq!(
                        pov.entities.iter().any(|e| e.template_id == packet),
                        !secret
                    );
                }
                for (frame, counts) in [(&pov, &mut observed), (&host.snapshot(), &mut actual)] {
                    for cue in &frame.transient_fx.cues {
                        match cue.kind {
                            CueKind::ProjectileLaunched { .. } => counts[0] += 1,
                            CueKind::ProjectileArrived { .. } => counts[1] += 1,
                            CueKind::DamageApplied { .. } => counts[2] += 1,
                            _ => {}
                        }
                    }
                }
                last = Some(pov);
            }
            assert_eq!(actual, [1, 1, 1]);
            assert_eq!(
                observed,
                if secret { [0, 0, 1] } else { actual },
                "fog={fog}, hidden={secret}"
            );
        }
    }
}
