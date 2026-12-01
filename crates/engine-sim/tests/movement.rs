use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{
    AllianceId, Command, HouseId, HouseSetup, MAX_ENTITIES, MAX_PLAYERS, MAX_WAYPOINTS,
    MovementDiagnosticKind, Position, ScopeTarget, SideId, Sim,
};
use std::sync::Arc;

fn coord(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            coord(x, y),
                            TerrainCell {
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn rules() -> engine_schema::Rules {
    compile_ini("move.ini", "[Locomotor:T]\nMode=GroundTrack\nSpeed=0.5\n[Entity:Tank]\nLocomotor=T\nComponents=Transform,Locomotor_Track,CommandQueue\n").unwrap().rules
}
fn spawn(x: i32, y: i32, house: u32) -> Command {
    Command::Spawn {
        template: TemplateId(0),
        house: HouseId(house),
        position: position(x, y),
    }
}
fn sim() -> Sim {
    Sim::try_new_on_map(
        rules(),
        vec![
            HouseSetup {
                side: 1,
                alliance: 2,
            },
            HouseSetup {
                side: 1,
                alliance: 2,
            },
        ],
        map(),
    )
    .unwrap()
}

#[test]
fn runtime_accepts_compiler_default_speed() {
    let setup = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let default = compile_ini("move.ini", "[Locomotor:T]\nMode=GroundTrack\n[Entity:Tank]\nLocomotor=T\nComponents=Transform,Locomotor_Track,CommandQueue\n").unwrap().rules;
    assert_eq!(default.locomotors[0].speed, Some(1i64 << 32));
    assert!(Sim::try_new_on_map(default, setup, map()).is_ok());
}

#[test]
fn fixed_speed_patrol_and_handle_reuse() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(entity).unwrap().x.to_bits(), 1 << 32);
    assert_eq!(sim.facing(entity), Some(0));
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(2, 0)));
    assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entity],
        points: vec![coord(1, 0), coord(2, 0)],
        append: false,
    }])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.movement_status(entity).unwrap().cycles >= 2);
    sim.step(&[Command::Despawn { entity }, spawn(0, 0, 0)])
        .unwrap();
    let replacement = sim.entities().next().unwrap();
    assert_ne!(replacement, entity);
    assert!(sim.movement_status(entity).is_none());
    assert_eq!(sim.movement_status(replacement).unwrap().cycles, 0);
}

#[test]
fn competing_motion_commits_the_lower_handle_first() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(2, 0, 0)]).unwrap();
    let handles: Vec<_> = sim.entities().collect();
    let [first, second] = handles[..] else {
        panic!("two units")
    };
    let order = |entity| Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(1, 0),
        append: false,
    };
    sim.step(&[order(second), order(first)]).unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 2);
    assert_eq!(sim.position(first).unwrap().x.to_bits(), 1 << 32);
    assert_eq!(sim.position(second), Some(position(2, 0)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(first), Some(position(1, 0)));
    assert_eq!(sim.position(second), Some(position(2, 0)));
}

#[test]
fn stale_external_id_rejects_the_whole_selection_after_slot_reuse() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let stale = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: stale }, spawn(0, 0, 0)])
        .unwrap();
    let current = sim.entities().next().unwrap();
    assert_ne!(stale, current);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![stale, current],
        target: coord(2, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    assert_eq!(sim.movement_work().requests, 0);
    assert_eq!(sim.position(current), Some(position(0, 0)));
}

#[test]
fn half_speed_reserves_both_cells_and_despawn_releases_them_for_reuse() {
    fn moving() -> (Sim, engine_sim::EntityId) {
        let mut sim = sim();
        sim.step(&[spawn(0, 0, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(1, 0),
            append: false,
        }])
        .unwrap();
        assert_eq!(sim.position(entity).unwrap().x.to_bits(), 1 << 32);
        (sim, entity)
    }
    for cell in [coord(0, 0), coord(1, 0)] {
        let (mut sim, _) = moving();
        assert_eq!(
            sim.step(&[spawn(cell.x, cell.y, 1)]),
            Err(engine_sim::StepError::InvalidPosition)
        );
    }
    let (mut sim, entity) = moving();
    sim.step(&[Command::Despawn { entity }, spawn(0, 0, 0), spawn(1, 0, 1)])
        .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    assert_eq!(entities.len(), 2);
    assert_ne!(entities[0], entity);
    assert_eq!(sim.position(entities[0]), Some(position(0, 0)));
    assert_eq!(sim.position(entities[1]), Some(position(1, 0)));
}

#[test]
fn position_floor_and_ground_spawn_center_are_distinct() {
    let offset = Position {
        x: SimFixed::from_bits(-(1 << 30)),
        y: SimFixed::from_bits(0),
    };
    assert_eq!(offset.cell_floor(), coord(-1, 0));
    assert_eq!(position(-1, -1).cell_floor(), coord(-1, -1));
    let mut world = sim();
    assert_eq!(
        world.step(&[Command::Spawn {
            template: TemplateId(0),
            house: HouseId(0),
            position: offset
        }]),
        Err(engine_sim::StepError::InvalidPosition)
    );
    let mut sim = sim();
    let within_open_cell = Position {
        x: SimFixed::from_bits(1 << 30),
        y: position(0, 0).y,
    };
    assert_eq!(within_open_cell.cell_floor(), coord(0, 0));
    assert_eq!(
        sim.step(&[Command::Spawn {
            template: TemplateId(0),
            house: HouseId(0),
            position: within_open_cell,
        }]),
        Err(engine_sim::StepError::InvalidPosition)
    );
}

#[test]
fn invalid_orders_are_atomic_and_nonfatal() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(0, 1, 1)]).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(5, 5),
        append: false,
    }])
    .unwrap();
    assert!(
        sim.movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::Rejected)
    );
    assert!(sim.movement_status(entities[0]).unwrap().ready);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entities[0]],
        points: vec![coord(1, 0); MAX_WAYPOINTS + 1],
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    sim.step(&[]).unwrap();
}

#[test]
fn scopes_follow_commit_and_keep_old_alliance_state() {
    let ini = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n[Entity:E]\nEvents=E\n[Event:E]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerAlliance,A,1),Eff_AddCounter(Global,G,1),Eff_SetTag(OwnerSide,T,true),Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(Global,T,true)\n";
    let compiled = compile_ini("scopes.ini", ini).unwrap();
    let a = compiled.symbols.counter("A").unwrap();
    let g = compiled.symbols.counter("G").unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 1,
            alliance: 2,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(2)), a), Some(1));
    assert!(sim.has_tag(ScopeTarget::Side(SideId(1)), tag));
    sim.step(&[
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 3,
        },
        spawn(1, 0, 0),
    ])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(2)), a), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Ally(AllianceId(3)), a), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Global, g), Some(2));
    assert!(sim.has_tag(ScopeTarget::Ally(AllianceId(2)), tag));
    assert!(sim.has_tag(ScopeTarget::Global, tag));
}

#[test]
fn player_limit_rejects_before_allocation_and_entity_capacity_reuses_slot() {
    let r = compile_ini("empty.ini", "[Entity:E]\n").unwrap().rules;
    assert!(
        Sim::try_new(r.clone(), MAX_PLAYERS + 1)
            .err()
            .unwrap()
            .player_limit_exceeded
    );
    assert!(
        Sim::try_new_on_map(
            r.clone(),
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0
                };
                MAX_PLAYERS as usize + 1
            ],
            map()
        )
        .err()
        .unwrap()
        .player_limit_exceeded
    );
    let mut sim = Sim::try_new(r, 1).unwrap();
    let commands = vec![spawn(0, 0, 0); MAX_ENTITIES];
    sim.step(&commands).unwrap();
    let first = sim.entities().next().unwrap();
    sim.step(&[Command::Despawn { entity: first }, spawn(0, 0, 0)])
        .unwrap();
    assert_eq!(sim.entities().count(), MAX_ENTITIES);
    assert!(!sim.is_alive(first));
    assert_eq!(
        sim.step(&[spawn(0, 0, 0)]),
        Err(engine_sim::StepError::EntityCapacity)
    );
}

#[test]
fn path_budget_is_fifo_and_group_destinations_are_distinct() {
    let terrain = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| (0..64).map(move |x| (coord(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        rules(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let commands: Vec<_> = (0..40).map(|x| spawn(x, 0, 0)).collect();
    sim.step(&commands).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(30, 45),
        append: false,
    }])
    .unwrap();
    let advanced: Vec<_> = entities
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, e)| sim.position(*e).unwrap() != position(*index as i32, 0))
        .map(|(_, e)| e)
        .collect();
    assert_eq!(advanced.len(), 32);
    assert_eq!(advanced, entities[..32]);
    for _ in 0..500 {
        sim.step(&[]).unwrap();
    }
    assert!(
        entities
            .iter()
            .all(|e| sim.movement_status(*e).unwrap().ready)
    );
    let positions: std::collections::BTreeSet<_> = entities
        .iter()
        .map(|e| {
            let p = sim.position(*e).unwrap();
            (p.x.to_bits(), p.y.to_bits())
        })
        .collect();
    assert_eq!(positions.len(), entities.len());
    assert!(
        entities
            .iter()
            .all(|e| sim.movement_status(*e).unwrap().arrivals == 1)
    );
}

#[test]
fn congestion_replans_around_stationary_occupant() {
    let rules = compile_ini(
        "move.ini",
        "[Locomotor:T]\nMode=GroundTrack\nSpeed=1\n[Entity:Tank]\nLocomotor=T\n[Entity:Wall]\n",
    )
    .unwrap();
    let tank = rules.symbols.template("Tank").unwrap();
    let wall = rules.symbols.template("Wall").unwrap();
    let mut sim = Sim::try_new_on_map(
        rules.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: tank,
            house: HouseId(0),
            position: position(0, 1),
        },
        Command::Spawn {
            template: wall,
            house: HouseId(0),
            position: position(1, 1),
        },
    ])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 1),
        append: false,
    }])
    .unwrap();
    let mut saw_congestion = false;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        saw_congestion |= sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::Congested);
        if sim.movement_status(entity).unwrap().ready {
            break;
        }
    }
    assert!(saw_congestion);
    assert_eq!(sim.position(entity), Some(position(2, 1)));
}

#[test]
fn queued_orders_and_hash_track_pending_movement() {
    let mut a = sim();
    let mut b = sim();
    for s in [&mut a, &mut b] {
        s.step(&[spawn(0, 0, 0)]).unwrap();
    }
    let entity = a.entities().next().unwrap();
    let first = Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target: coord(2, 0),
        append: false,
    };
    a.step(&[
        first.clone(),
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(4, 0),
            append: true,
        },
    ])
    .unwrap();
    b.step(&[first]).unwrap();
    assert_eq!(a.position(entity), b.position(entity));
    assert_ne!(a.state_hash(), b.state_hash());
    for _ in 0..20 {
        a.step(&[]).unwrap();
    }
    assert_eq!(a.position(entity), Some(position(4, 0)));
    assert_eq!(a.movement_status(entity).unwrap().arrivals, 2);
}

#[test]
fn negative_cell_centers_and_effective_map_change_hash() {
    let terrain = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
    };
    let mkmap = |height| {
        Arc::new(
            StaticMap::from_cells(vec![
                (coord(-2, -1), TerrainCell { height, ..terrain }),
                (coord(-1, -1), terrain),
            ])
            .unwrap(),
        )
    };
    let setup = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut a = Sim::try_new_on_map(rules(), setup.clone(), mkmap(0)).unwrap();
    let mut b = Sim::try_new_on_map(rules(), setup, mkmap(1)).unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    for sim in [&mut a, &mut b] {
        sim.step(&[spawn(-2, -1, 0)]).unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(-1, -1),
            append: false,
        }])
        .unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.position(entity), Some(position(-1, -1)));
        assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    }
}

#[test]
fn queued_capacity_is_atomic_for_the_entire_selection() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0), spawn(0, 1, 0)]).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![entities[0]],
        points: vec![coord(3, 0); MAX_WAYPOINTS],
        append: false,
    }])
    .unwrap();
    let before = sim.movement_status(entities[1]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(4, 0),
        append: true,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_diagnostics()[0].kind,
        MovementDiagnosticKind::Rejected
    );
    assert_eq!(sim.movement_status(entities[1]), Some(before));
}

#[test]
fn unreachable_order_does_not_discard_later_order() {
    let open = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
    };
    let isolated = TerrainCell { edges: 0, ..open };
    let map = Arc::new(
        StaticMap::from_cells(vec![
            (coord(0, 0), open),
            (coord(1, 0), open),
            (coord(5, 0), isolated),
        ])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        rules(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(5, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(1, 0),
            append: true,
        },
    ])
    .unwrap();
    assert!(
        sim.movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::NoPath)
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entity), Some(position(1, 0)));
    assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
}

#[test]
fn congestion_exhaustion_preserves_next_order() {
    let open = TerrainCell {
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map =
        Arc::new(StaticMap::from_cells((0..3).map(|x| (coord(x, 0), open)).collect()).unwrap());
    let r = compile_ini(
        "m.ini",
        "[Locomotor:T]\nMode=GroundTrack\nSpeed=1\n[Entity:Tank]\nLocomotor=T\n[Entity:Wall]\n",
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        r.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: r.symbols.template("Tank").unwrap(),
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: r.symbols.template("Wall").unwrap(),
            house: HouseId(0),
            position: position(1, 0),
        },
    ])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(0, 0),
            append: true,
        },
    ])
    .unwrap();
    for _ in 0..80 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.movement_status(entity).unwrap().ready);
    assert_eq!(sim.movement_status(entity).unwrap().arrivals, 1);
    assert_eq!(sim.position(entity), Some(position(0, 0)));
}

#[test]
fn movement_replay_is_deterministic_and_diverges_on_changed_frame() {
    let mut a = sim();
    let mut b = sim();
    let mut changed = sim();
    for sim in [&mut a, &mut b, &mut changed] {
        sim.step(&[spawn(0, 0, 0)]).unwrap();
    }
    let entity = a.entities().next().unwrap();
    let mut first_divergence = None;
    for frame in 0..20 {
        let commands = if frame == 3 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![entity],
                target: coord(4, 0),
                append: false,
            }]
        } else {
            Vec::new()
        };
        let alternate = if frame == 3 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![entity],
                target: coord(5, 0),
                append: false,
            }]
        } else {
            Vec::new()
        };
        a.step(&commands).unwrap();
        b.step(&commands).unwrap();
        changed.step(&alternate).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
        if first_divergence.is_none() && a.state_hash() != changed.state_hash() {
            first_divergence = Some(frame);
        }
    }
    assert_eq!(first_divergence, Some(3));
}

#[test]
fn empty_alliance_churn_does_not_accumulate_state() {
    let mut a = sim();
    let mut b = sim();
    a.step(&[
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 99,
        },
        Command::SetAlliance {
            house: HouseId(0),
            alliance: 2,
        },
    ])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn direct_group_counter_events_do_not_invent_a_house() {
    let text = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Counter:G]\nScope=Global\nMin=0\nMax=9\nInitial=0\n[Event:GlobalChange]\nEvent=OnCounterChanged(G)\nGlobal=yes\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_SetTag(OwnerSide,T,true),Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(Global,T,true)\n[Event:AllyChange]\nEvent=OnCounterChanged(A)\nGlobal=yes\nEffect=Eff_SetTag(OwnerHouse,T,true),Eff_SetTag(OwnerAlliance,T,true)\n";
    let compiled = compile_ini("groups.ini", text).unwrap();
    let a = compiled.symbols.counter("A").unwrap();
    let g = compiled.symbols.counter("G").unwrap();
    let tag = compiled.symbols.tag("T").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 1,
            alliance: 2,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Global,
            counter: g,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Ally(AllianceId(99)),
            counter: a,
            delta: 1,
        },
    ])
    .unwrap();
    assert!(sim.has_tag(ScopeTarget::Global, tag));
    assert!(sim.has_tag(ScopeTarget::Ally(AllianceId(99)), tag));
    assert!(!sim.has_tag(ScopeTarget::House(HouseId(0)), tag));
    assert!(!sim.has_tag(ScopeTarget::Side(SideId(1)), tag));
    assert!(!sim.has_tag(ScopeTarget::Ally(AllianceId(2)), tag));
}

#[test]
fn unused_alliance_is_pruned_after_counter_and_tag_reset() {
    let text = "[Tag:T]\n[Counter:A]\nScope=Ally\nMin=0\nMax=9\nInitial=0\n[Event:Change]\nEvent=OnCounterChanged(A)\nGlobal=yes\nEffect=Eff_SetTag(OwnerAlliance,T,true),Eff_SetTag(OwnerAlliance,T,false)\n";
    let compiled = compile_ini("groups.ini", text).unwrap();
    let counter = compiled.symbols.counter("A").unwrap();
    let setup = vec![HouseSetup {
        side: 1,
        alliance: 2,
    }];
    let mut a = Sim::try_new_on_map(compiled.rules.clone(), setup.clone(), map()).unwrap();
    let mut b = Sim::try_new_on_map(compiled.rules, setup, map()).unwrap();
    let target = ScopeTarget::Ally(AllianceId(99));
    a.step(&[
        Command::AddCounter {
            target,
            counter,
            delta: 1,
        },
        Command::AddCounter {
            target,
            counter,
            delta: -1,
        },
    ])
    .unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.counter(target, counter), Some(0));
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn appended_order_runs_after_patrol_cycle_and_patrol_resumes() {
    let mut sim = sim();
    sim.step(&[spawn(0, 0, 0)]).unwrap();
    let entity = sim.entities().next().unwrap();
    sim.step(&[
        Command::Patrol {
            house: HouseId(0),
            entities: vec![entity],
            points: vec![coord(1, 0), coord(0, 0)],
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: coord(2, 0),
            append: true,
        },
    ])
    .unwrap();
    let mut reached_move = false;
    for _ in 0..30 {
        sim.step(&[]).unwrap();
        reached_move |= sim.position(entity) == Some(position(2, 0));
        if reached_move && sim.movement_status(entity).unwrap().cycles >= 2 {
            break;
        }
    }
    let status = sim.movement_status(entity).unwrap();
    assert!(reached_move);
    assert!(status.cycles >= 2);
    assert!(!status.ready);
}

#[test]
fn mapped_track_component_requires_a_locomotor_definition() {
    let compiled = compile_ini("bad.ini", "[Entity:Tank]\nComponents=Locomotor_Track\n").unwrap();
    let err = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .err()
    .unwrap();
    assert_eq!(
        err.unsupported_operations,
        vec![engine_sim::RuntimeUnsupported::Entity(TemplateId(0))]
    );
    let compiled = compile_ini("ok.ini", "[Entity:Tank]\nComponents=CommandQueue\n").unwrap();
    assert!(
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0
            }],
            map()
        )
        .is_ok()
    );
}
