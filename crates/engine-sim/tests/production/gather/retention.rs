// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

fn fixture() -> String {
    linked_depot::rules()
        .replace("OnSourceLost=Keep", "OnSourceLost=FollowTransform\nRetainQueue=Workers\nReuseDelay=20")
        .replace("Capacity=1\nExitOffsets=Offset(-1,0)", "Capacity=5\nExitOffsets=Offset(-1,0),Offset(-1,1),Offset(0,-1),Offset(1,-1),Offset(2,0)")
        .replace("TriggerMode=Active", "TriggerMode=Active,Auto")
        .replace("Abilities=Hire", "Abilities=Hire,Pack")
        + "\n[Entity:Transit]\nAbilities=Resume\n[Ability:Pack]\nTriggerMode=Active\nEffects=Eff_TransformEntity(Self,Transit)\n[Ability:Resume]\nTriggerMode=Active\nEffects=Eff_TransformEntity(Self,Depot)\n"
}

#[test]
fn retained_queues_validate_the_place_and_roundtrip() {
    let ini = fixture();
    let c = compile_ini("roles.ini", &ini).unwrap();
    let bytes = export_runtime_rules(&c, StripMode::All).unwrap();
    let new = read_runtime_rules(&bytes).unwrap();
    assert_eq!(new.rules.data_links, c.rules.data_links);
    for bad in [
        ini.replace("RetainQueue=Workers\n", ""),
        ini.replace("Capacity=5", "Scope=House\nCapacity=5"),
        ini.replace("DataLink=Home", "DataLink=Home,Home"),
        ini.replace(
            "TriggerMode=Active,Auto",
            "TriggerMode=Active,Auto\nBurst=2\nBurstDelay=2",
        ),
        ini.replace("ReuseDelay=20", "ReuseDelay=-1"),
        ini.replace("FollowTransform", "Transfer"),
        ini.replace("RetainQueue=Workers", "RetainQueue=Other")
            + "\n[QueueManager:Other]\nCapacity=1\n",
    ] {
        assert!(compile_ini("bad.ini", &bad).is_err(), "{bad}");
    }
}

#[test]
fn retained_places_survive_packing_and_reopen_individually() {
    let (mut sim, symbols) = setup(&fixture());
    let house = HouseId(0);
    let ids: Vec<_> = sim.entities().collect();
    let workers = |sim: &Sim| {
        sim.entities()
            .filter(|&e| {
                sim.owner(e) == Some(house) && sim.template(e) == symbols.template("Worker")
            })
            .collect::<Vec<_>>()
    };
    let source = |sim: &Sim, name: &str| {
        sim.entities()
            .find(|&e| sim.owner(e) == Some(house) && sim.template(e) == symbols.template(name))
            .unwrap()
    };
    let hire = symbols.ability("Hire").unwrap();
    sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
    for _ in 0..32 {
        sim.step(&[]).unwrap();
    }
    let crew = workers(&sim);
    assert_eq!(crew.len(), 5);
    let home = source(&sim, "Depot");
    assert_eq!(
        sim.observe_production_batch_capacity(house, home, hire)
            .unwrap(),
        0
    );
    sim.step(&[Command::RequestAbility {
        house,
        caster: home.into(),
        ability: hire,
    }])
    .unwrap();
    assert!(sim.production_queue(home).is_empty());
    sim.step(&[Command::Despawn { entity: crew[0] }]).unwrap();
    let lost = sim.frame();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::Despawn { entity: crew[1] }]).unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: home.into(),
        ability: symbols.ability("Pack").unwrap(),
    }])
    .unwrap();
    let mobile = source(&sim, "Transit");
    sim.step(&[Command::RequestAbility {
        house,
        caster: mobile.into(),
        ability: symbols.ability("Resume").unwrap(),
    }])
    .unwrap();
    let home = source(&sim, "Depot");
    while sim.frame() < lost + 19 {
        sim.step(&[]).unwrap();
        assert!(sim.production_queue(home).is_empty());
        assert_eq!(workers(&sim).len(), 3);
    }
    sim.step(&[]).unwrap();
    assert_eq!(sim.production_queue(home).len(), 1);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_eq!(workers(&sim).len(), 4);
    }
    sim.step(&[]).unwrap();
    assert_eq!(sim.production_queue(home).len(), 1);
    for _ in 0..50 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(workers(&sim).len(), 5);
    assert!(sim.production_queue(home).is_empty());
}

#[test]
fn retained_places_follow_three_consecutive_pack_cycles() {
    let (mut sim, symbols) = setup(&fixture());
    let house = HouseId(0);
    let ids: Vec<_> = sim.entities().collect();
    let workers = |sim: &Sim| {
        sim.entities()
            .filter(|&e| {
                sim.owner(e) == Some(house) && sim.template(e) == symbols.template("Worker")
            })
            .collect::<Vec<_>>()
    };
    let source = |sim: &Sim, name: &str| {
        sim.entities()
            .find(|&e| sim.owner(e) == Some(house) && sim.template(e) == symbols.template(name))
            .unwrap()
    };
    let hire = symbols.ability("Hire").unwrap();
    let pack = symbols.ability("Pack").unwrap();
    let resume = symbols.ability("Resume").unwrap();
    sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
    for _ in 0..32 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(workers(&sim).len(), 5);
    for cycle in 0..3 {
        let crew = workers(&sim);
        sim.step(&[Command::Despawn { entity: crew[0] }]).unwrap();
        let lost = sim.frame();
        assert_eq!(workers(&sim).len(), 4, "cycle {cycle}");
        let home = source(&sim, "Depot");
        sim.step(&[Command::RequestAbility {
            house,
            caster: home.into(),
            ability: pack,
        }])
        .unwrap();
        let mobile = source(&sim, "Transit");
        for _ in 0..10 {
            sim.step(&[]).unwrap();
            assert_eq!(workers(&sim).len(), 4, "cycle {cycle} packing");
        }
        sim.step(&[Command::RequestAbility {
            house,
            caster: mobile.into(),
            ability: resume,
        }])
        .unwrap();
        let home = source(&sim, "Depot");
        while sim.frame() < lost + 19 {
            sim.step(&[]).unwrap();
            assert!(sim.production_queue(home).is_empty(), "cycle {cycle}");
            assert_eq!(workers(&sim).len(), 4, "cycle {cycle}");
        }
        sim.step(&[]).unwrap();
        assert_eq!(sim.production_queue(home).len(), 1, "cycle {cycle}");
        for _ in 0..80 {
            sim.step(&[]).unwrap();
            assert!(workers(&sim).len() <= 5, "cycle {cycle}");
            if workers(&sim).len() == 5 {
                break;
            }
        }
        assert_eq!(workers(&sim).len(), 5, "cycle {cycle}");
        for _ in 0..20 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(workers(&sim).len(), 5, "cycle {cycle}");
        assert_eq!(
            sim.observe_production_batch_capacity(house, home, hire)
                .unwrap(),
            0
        );
    }
}

#[test]
fn placement_wakes_a_waiting_auto_queue() {
    let ini = fixture()
        .replace(
            "[Entity:Depot]",
            "[Entity:Depot]\nBlueprint=yes\nProductionRequiresPlacement=yes",
        )
        .replace("Abilities=Hire,Pack", "Abilities=Hire,Pack,Place")
        + "\n[Ability:Place]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)\n";
    let (mut sim, symbols) = setup(&ini);
    let ids = sim.entities().collect::<Vec<_>>();
    sim.step(&[Command::Despawn { entity: ids[0] }]).unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
        assert!(sim.production_queue(ids[2]).is_empty());
        assert_eq!(sim.entities().count(), 2);
    }
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[2].into(),
        ability: symbols.ability("Place").unwrap(),
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 7);
    let child = sim
        .entities()
        .find(|&e| sim.template(e) == symbols.template("Worker"))
        .unwrap();
    sim.step(&[
        Command::Despawn { entity: child },
        Command::Despawn { entity: ids[2] },
    ])
    .unwrap();
    sim.step(&[Command::Spawn {
        house: HouseId(0),
        template: symbols.template("Depot").unwrap(),
        position: pos(9, 2),
    }])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities().count(), 6);
}

#[test]
fn linked_deposit_rests_inside_then_restarts_without_a_second_payment() {
    let ini = fixture()
        .replace("[Entity:Depot]", "[Entity:Depot]\nContainer.Capacity=5")
        .replace(
            "RouteCycle.DockOffset=Offset(-1,0)",
            "RouteCycle.LoadTicks=1",
        )
        .replace(
            "Events=MineOre,MineGem,Deliver",
            "Events=MineOre,MineGem,Deliver,Rest,Awake",
        )
        .replace(
            "OwnerHouse,Crystal,5)",
            "OwnerHouse,Crystal,5),Eff_EnterContainer(Self,Source)",
        )
        .replace("Max=100\nInitial=0", "Max=1000\nInitial=0")
        .replace(
            "Cell(4,2,40)",
            "Cell(5,2,40),Cell(5,1,40),Cell(6,1,40),Cell(6,3,40),Cell(5,4,40)",
        )
        + "\n[Event:Rest]\nEvent=OnEnterContainer\nEffect=Eff_ApplyStatus(Self,Waiting)\n[Status:Waiting]\nPeriod=25\nPulse=Depart\n[Event:Depart]\nEvent=OnCustomSignal(Depart)\nEffect=Eff_ExitContainer(Self)\n[Event:Awake]\nEvent=OnExitContainer\nEffect=Eff_RemoveStatus(Self,Waiting)\n";
    let (mut sim, symbols) = setup(&ini);
    let ids = sim.entities().collect::<Vec<_>>();
    sim.step(&[
        Command::Despawn { entity: ids[0] },
        Command::Despawn { entity: ids[1] },
    ])
    .unwrap();
    let home = ids[2];
    let mut workers = std::collections::BTreeMap::new();
    for _ in 0..145 {
        sim.step(&[]).unwrap();
        assert!(sim.entities().count() <= 6);
        for e in sim
            .entities()
            .filter(|&e| sim.template(e) == symbols.template("Worker"))
        {
            let (inside, visits) = workers.entry(e).or_insert((None, 0));
            match (sim.spatial_pose(e).is_none(), *inside) {
                (true, None) => {
                    *inside = Some(sim.frame());
                    *visits += 1;
                }
                (false, Some(start)) => {
                    assert_eq!(sim.frame() - start, 25);
                    *inside = None;
                }
                _ => {}
            }
        }
        let paid = sim
            .counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("Money").unwrap(),
            )
            .unwrap();
        let visits: i64 = workers.values().map(|&(_, visits)| visits).sum();
        assert_eq!(paid, visits * 40);
        if workers.len() == 5 && workers.values().all(|&(_, n)| n >= 2) {
            break;
        }
    }
    assert_eq!(workers.len(), 5);
    assert!(
        workers.values().all(|&(_, n)| n >= 2),
        "{workers:?} {:?} {:?}",
        sim.diagnostics(),
        sim.container_templates(home).count()
    );
}

#[test]
fn linked_sorties_return_empty_when_local_search_is_exhausted_or_recalled() {
    let home = "\n[Tag:Recall]\n";
    let base = fixture()
        .replace("[Entity:Depot]", "[Entity:Depot]\nContainer.Capacity=5")
        .replace(
            "RouteCycle.DockOffset=Offset(-1,0)",
            "RouteCycle.SearchRadius=1\nRouteCycle.ReturnEmpty=yes\nRouteCycle.RecallTag=Recall\nRouteCycle.LoadTicks=2",
        )
        .replace(
            "OwnerHouse,Crystal,5)",
            "OwnerHouse,Crystal,5),Eff_EnterContainer(Self,Source)",
        )
        + home;
    for invalid in [
        base.replace("DepotLink=Home", "DepotLink=Gone"),
        base.replace("RouteCycle.DepotLink=Home", ""),
        base.replace("SearchRadius=1", "SearchRadius=0"),
        base.replace("RouteCycle.SearchRadius=1", ""),
        base.replace("RouteCycle.ReturnEmpty=yes", ""),
        base.replace(
            "RouteCycle.ReturnEmpty=yes",
            "RouteCycle.ReturnEmpty=yes\nRouteCycle.RescanAfterUnload=yes",
        ),
        base.replace("RouteCycle.SearchRadius=1", "RouteCycle.SortieRadius=1"),
        base.replace("RecallTag=Recall", "RecallTag=Unknown"),
    ] {
        assert!(compile_ini("bad.ini", &invalid).is_err());
    }
    for ini in [
        base.clone(),
        base.replace("SearchRadius=1", "SearchRadius=14")
            .replace("Tags=DepotReady", "Tags=DepotReady,Recall"),
    ] {
        let c = compile_ini("sorties.ini", &ini).unwrap();
        let b = export_runtime_rules(&c, StripMode::All).unwrap();
        assert_eq!(
            read_runtime_rules(&b).unwrap().rules.entities,
            c.rules.entities
        );
        let (mut sim, sym) = setup(&ini);
        let ids = sim.entities().collect::<Vec<_>>();
        sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
        for _ in 0..80 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.container_templates(ids[2]).count(),
            5,
            "{:?}",
            sim.diagnostics()
        );
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                sym.counter("Money").unwrap()
            ),
            Some(0)
        );
    }
}

#[test]
fn visit_links_rebinds_only_the_defeated_sources_live_external_members() {
    let ini = fixture().replace(
        "Abilities=Hire,Pack",
        "Abilities=Hire,Pack,Hit\nEvents=Lost\nVitality.MaxHP=20",
    ) + "
[Event:Lost]
Event=OnDeath
Effect=Eff_VisitLinks(Self,Home,Release)
[Effect:Release]
Op=Eff_TransferOwner(Target,CasterHouse)
[Ability:Hit]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Entity
Effects=Eff_DealDamage(Target,20)
";
    for bad in [
        ini.replace("Self,Home,Release", "Self,Absent,Release"),
        ini.replace(
            "Op=Eff_TransferOwner(Target,CasterHouse)",
            "Op=Eff_VisitLinks(Self,Home,Release)",
        ),
    ] {
        assert!(compile_ini("bad.ini", &bad).is_err());
    }
    let c = compile_ini("graph.ini", &ini).unwrap();
    let b = export_runtime_rules(&c, StripMode::All).unwrap();
    assert_eq!(
        read_runtime_rules(&b).unwrap().rules.effects,
        c.rules.effects
    );
    let (mut sim, sym) = setup(&ini);
    let ids = sim.entities().collect::<Vec<_>>();
    sim.step(&[
        Command::Despawn { entity: ids[0] },
        Command::Spawn {
            house: HouseId(0),
            position: pos(1, 3),
            template: sym.template("Depot").unwrap(),
        },
    ])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    let count = |s: &Sim, h| {
        s.entities()
            .filter(|&e| s.template(e) == sym.template("Worker") && s.owner(e) == Some(HouseId(h)))
            .count()
    };
    assert_eq!((count(&sim, 0), count(&sim, 1)), (10, 5));
    let caster = ids[1];
    let house = HouseId(1);
    sim.step(&[Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: sym.ability("Hit").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: caster.into(),
        cast,
        target: engine_sim::AbilityTarget::Entity(ids[2]),
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.owner(ids[2]), None);
    assert_eq!(
        (count(&sim, 0), count(&sim, 1)),
        (5, 10),
        "{:?}",
        sim.diagnostics()
    );
}

fn mobile_station() -> String {
    RULES
        .replace("[Entity:Depot]", "[Entity:Depot]\nEvents=Survey")
        .replace("RouteCycle.AutoStart=yes", "RouteCycle.AutoStart=no")
        + "
[Entity:Transit]
Locomotor=Ground
Events=Drive,Unfold
[CellQuery:Site]
Radius=12
Shape=Circle
IncludeCenter=yes
LandTypes=Clear
Blocked=No
Occupancy=Any
ResourceFilter=PresentAny
MaxCandidates=625
MaxTargets=1
Order=RowMajor
Seed=0
Site.Template=Depot
Site.Radius=3
Site.KeepWithin=2
Site.MinGain=1
[Event:Survey]
Event=OnPeriodicTick(10)
Effect=Eff_SearchCells(Self,Site,Fold)
[Effect:Fold]
Op=Eff_TransformEntity(Self,Transit,Inherit=TargetCell)
[Event:Drive]
Event=OnSpawn
Effect=Eff_MoveTo(Self,TargetCell)
[Event:Unfold]
Event=OnReachTarget
Effect=Eff_TransformEntity(Self,Depot)
"
}
#[test]
fn sparse_site_query_unfolds_only_after_a_real_drive_and_stops_on_exhaustion() {
    let ini = mobile_station();
    let (mut trial, symbols) = setup(&ini);
    for _ in 0..11 {
        trial.step(&[]).unwrap();
        let active = trial.entities().find(|&id| {
            trial.owner(id) == Some(HouseId(0)) && trial.template(id) == symbols.template("Transit")
        });
        if let Some(id) = active {
            let stop = Command::Stop {
                house: HouseId(0),
                entities: vec![id],
            };
            trial.step(&[stop]).unwrap();
            for _ in 0..30 {
                trial.step(&[]).unwrap();
            }
            assert_eq!(trial.template(id), symbols.template("Transit"));
            break;
        }
    }
    assert!(
        trial
            .entities()
            .any(|id| trial.owner(id) == Some(HouseId(0))
                && trial.template(id) == symbols.template("Transit"))
    );
    for invalid in ["Site.Template=Missing", "Site.Template=Depot\nSite.X=1"] {
        assert!(compile_ini("bad.ini", &ini.replace("Site.Template=Depot", invalid)).is_err());
    }
    for (a, b) in [
        ("Site.Radius=3", "Site.Radius=0"),
        ("PresentAny", "Empty"),
        ("MaxTargets=1", "MaxTargets=2"),
        ("Site.MinGain=1", "Site.MinGain=12"),
    ] {
        assert!(compile_ini("bad.ini", &ini.replace(a, b)).is_err());
    }
    let c = compile_ini("home.ini", &ini).unwrap();
    let b = export_runtime_rules(&c, StripMode::All).unwrap();
    assert_eq!(
        read_runtime_rules(&b).unwrap().rules.cell_queries,
        c.rules.cell_queries
    );
    let (mut sim, s) = setup(&ini);
    let homes = |sim: &Sim| {
        sim.entities()
            .filter(|&e| {
                sim.owner(e) == Some(HouseId(0)) && sim.template(e) != s.template("Worker")
            })
            .collect::<Vec<_>>()
    };
    let first = homes(&sim)[0];
    let mut drove = false;
    let mut last = first;
    for _ in 0..70 {
        sim.step(&[]).unwrap();
        let active = homes(&sim);
        assert_eq!(active.len(), 1);
        last = active[0];
        if sim.template(last) == s.template("Transit")
            && sim.position(last).unwrap().cell_floor().x < 9
        {
            drove = true;
        }
    }
    assert!(
        drove,
        "{:?} {:?} {:?}",
        sim.position(last),
        sim.template(last),
        sim.diagnostics()
    );
    assert_ne!(first, last);
    assert_eq!(
        sim.template(last),
        s.template("Depot"),
        "{:?}",
        sim.diagnostics()
    );
    assert!(sim.position(last).unwrap().cell_floor().x < 7);
    for fixed in [
        ini.replace("Site.KeepWithin=2", "Site.KeepWithin=8"),
        ini.replace("Site.MinGain=1", "Site.MinGain=5"),
        ini.replace("Cells=Cell(4,2,40)\n", "")
            .replace("Cells=Cell(4,3,40)\n", ""),
    ] {
        let (mut sim, _) = setup(&fixed);
        let original = homes(&sim)[0];
        for _ in 0..36 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(homes(&sim), vec![original]);
    }
}
