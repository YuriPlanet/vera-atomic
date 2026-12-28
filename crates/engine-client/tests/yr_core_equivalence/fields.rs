// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::CellFieldId;
fn unit(sim: &Sim, s: &Symbols, name: &str) -> EntityId {
    sim.entities()
        .find(|&id| sim.template(id) == s.template(name))
        .unwrap()
}
fn request(s: &Symbols, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: HouseId(1),
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    }
}
#[test]
fn yr_core_fields_deploy_and_fallout_on_three_paths() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let field = CellFieldId(
        s.iter()
            .find(|i| i.kind == RuleKind::CellField && i.name == "Field_Radiation")
            .unwrap()
            .id,
    );
    let mut game = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    let center = CellCoord { x: 14, y: 14 };
    game.step(&[
        spawn(&s, HouseId(1), "DESO", 14, 14),
        spawn(&s, HouseId(1), "HARV", 14, 15),
        spawn(&s, HouseId(1), "E2", 15, 14),
    ]);
    let soldier = unit(&game.sims[0], &s, "DESO");
    let worker = unit(&game.sims[0], &s, "HARV");
    let hp = game.sims[0].health(worker);
    let victim = unit(&game.sims[0], &s, "E2");
    let xp = s.counter("Rank_Experience").unwrap();
    game.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(soldier),
        counter: xp,
        delta: 3600,
    }]);
    game.step(&[request(&s, soldier, "DESO_Deploy")]);
    let deployed = unit(&game.sims[0], &s, "DESO_FormDeployed");
    assert_eq!(game.sims[0].site_level(center, field), 500);
    assert!(game.sims[0].has_tag(ScopeTarget::Entity(deployed), s.tag("Rank_Elite").unwrap()));
    game.until(16);
    assert_eq!(game.sims[0].health(worker), hp);
    assert_eq!(game.sims[0].health(victim), Some((35, 125)));
    game.until(362);
    assert_eq!(game.sims[0].field_level(center, field), 200);
    game.until(363);
    assert_eq!(game.sims[0].site_level(center, field), 640);
    game.step(&[request(&s, deployed, "DESO_Undeploy")]);
    let mobile = unit(&game.sims[0], &s, "DESO");
    assert_eq!(
        game.sims[0].counter(ScopeTarget::Entity(mobile), xp),
        Some(3600)
    );
    game.until(1003);
    assert_eq!(game.sims[0].active_field_sites(), 0);
}

#[test]
fn field_replay_roundtrips_an_active_site_without_recording_grid_samples() {
    let [plain, _, runtime] = inputs();
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let terrain = Arc::new(
        StaticMap::from_cells(
            (0..24)
                .flat_map(|y| (0..24).map(move |x| (CellCoord { x, y }, ground)))
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 6,
            alliance: 1,
        },
    ];
    let setup = vec![
        spawn(&plain.symbols, HouseId(1), "DESO", 12, 12),
        spawn(&plain.symbols, HouseId(1), "E2", 13, 12),
    ];
    let mut sim = Sim::try_start_on_map(
        plain.rules.clone(),
        houses.clone(),
        terrain.clone(),
        &InitialScene::default(),
        &setup,
    )
    .unwrap();
    let mut recorder =
        engine_net::Recorder::new(&plain.rules, terrain.clone(), houses, setup).unwrap();
    let mut expected = Vec::new();
    for i in 0..510 {
        let action = match i {
            0 => Some(request(
                &plain.symbols,
                unit(&sim, &plain.symbols, "DESO"),
                "DESO_Deploy",
            )),
            45 => Some(request(
                &plain.symbols,
                unit(&sim, &plain.symbols, "DESO_FormDeployed"),
                "DESO_Undeploy",
            )),
            _ => None,
        };
        recorder.step(&mut sim, action.as_slice()).unwrap();
        if i == 46 {
            assert_eq!(sim.active_field_sites(), 1);
        }
        expected.push(sim.state_hash());
    }
    assert_eq!(sim.active_field_sites(), 0);
    let file = std::env::temp_dir().join(format!(
        "fields-{}-{}.vareplay",
        std::process::id(),
        sim.state_hash()
    ));
    recorder.finish().unwrap().write_file(&file).unwrap();
    let replay = engine_net::Replay::read_file(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    assert_eq!(
        replay.verify_on_map(runtime.rules, terrain).unwrap(),
        expected
    );
}
