// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
use super::*;
const INPUT: &str = "[Settings]\nScenario=spawnmap.ini\nSide=0\nColor=2\nAIPlayers=2\nSeed=-2147483648\n[HouseHandicaps]\nMulti2=0\nMulti3=2\n[HouseCountries]\nMulti2=8\nMulti3=9\n[HouseColors]\nMulti2=1\nMulti3=5\n[SpawnLocations]\nMulti1=3\nMulti2=0\n[Multi1_Alliances]\nHouseAllyOne=1\n[Multi2_Alliances]\nHouseAllyOne=0\n";
#[test]
fn asset_root_is_explicit_and_defaults_to_launch_directory() {
    let launch = std::env::current_dir().unwrap().join("launch");
    let assets = std::env::current_dir().unwrap().join("assets");
    assert_eq!(asset_root(&launch, None).unwrap(), launch);
    assert_eq!(
        asset_root(&launch, Some(assets.clone().into_os_string())).unwrap(),
        assets
    );
    assert!(asset_root(&launch, Some(OsString::new())).is_err());
    assert!(asset_root(&launch, Some(OsString::from("relative"))).is_err());
}
#[test]
fn session_reads_launch_from_client_and_assets_from_configured_root() {
    let launch = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cncnet-l1");
    let missing = launch.join("missing-asset-root");
    let error = match load_session_with_asset_root(&launch, Some(missing.into_os_string()), None) {
        Ok(_) => panic!("missing asset root was accepted"),
        Err(error) => error,
    };
    assert!(
        error.to_string().starts_with("asset directory [source]"),
        "{error}"
    );
    let error = match load_session_with_asset_root(&launch, None, None) {
        Ok(_) => panic!("fixture has no retail archives"),
        Err(error) => error,
    };
    assert!(
        error.to_string().starts_with("ra2md.mix [source]"),
        "{error}"
    );
}
#[test]
fn parses_client_slots_and_reciprocal_teams() {
    let config = parse(
        INPUT,
        "[Video]\nScreenWidth=1024\nScreenHeight=768\n[Audio]\nSoundVolume=0.5\n",
    )
    .unwrap();
    assert_eq!(config.players.len(), 3);
    assert_eq!(config.seed, 0x80000000);
    assert_eq!(config.players[0].start, Some(3));
    assert_eq!(config.players[1].start, Some(0));
    assert_eq!(config.players[0].team, config.players[1].team);
    assert_eq!(config.players[2].team, None);
    assert_eq!(config.video, [1024, 768]);
    assert_eq!(config.audio[0], 0.5);
}
#[test]
fn launcher_defaults_duplicates_and_stale_slots_are_tolerated() {
    let config = parse("\u{feff}[Settings]\nPlayerCount=1\nGameSpeed=6\nIsSinglePlayer=Yes\n[Settings]\nGameSpeed=1\n[HouseColors]\nMulti32=garbage\nNote=kept\n[SpawnLocations]\nMulti30=garbage\n[Unknown]\nX=1\n", "[Audio]\nSoundVolume=0.2\n[Audio]\nSoundVolume=0.7\n").unwrap();
    assert_eq!(config.scenario, PathBuf::from("spawnmap.ini"));
    assert_eq!(config.speed, 1);
    assert_eq!(config.audio[0], 0.7);
    assert!(config.unconsumed.contains(&"[housecolors] note".to_owned()));
    assert!(config.unconsumed.contains(&"[unknown]".to_owned()));
    for flag in ["LoadSaveGame", "Ra2Mode", "ForceMultiplayer", "IsSpectator"] {
        assert!(parse(&format!("[Settings]\n{flag}=Yes\n"), "").is_err());
    }
}

#[test]
fn rejects_authored_campaign_markers_but_allows_solo_skirmish() {
    assert!(parse("[Settings]\nIsSinglePlayer=Yes\n", "").is_ok());
    for campaign in [
        "IsSinglePlayer=Yes\nCampaignID=1\nDifficultyModeHuman=2\nDifficultyModeComputer=0\n",
        "IsSinglePlayer=Yes\nCampaignID=-1\n",
        "IsSinglePlayer=Yes\nCampaignID=0\n",
        "IsSinglePlayer=Yes\nDifficultyModeHuman=2\nDifficultyModeComputer=0\n",
    ] {
        assert!(parse(&format!("[Settings]\n{campaign}"), "").is_err());
    }
}
#[test]
fn m11_spectators_do_not_occupy_a_house_or_start() {
    let room = "[Settings]\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti4=0\n[SpawnLocations]\nMulti1=0\nMulti2=1\nMulti4=0\n";
    for launch in [
        format!("{room}[IsSpectator]\nMulti1=yes"),
        room.replace("AIPlayers", "IsSpectator=yes\nAIPlayers"),
    ] {
        let c = parse(&launch, "").unwrap();
        assert!(c.spectator);
        assert_eq!(
            c.players
                .iter()
                .map(|p| (p.slot, p.ai, p.start))
                .collect::<Vec<_>>(),
            [(1, Some(1), Some(1)), (3, Some(0), Some(0))]
        );
    }
    assert!(parse(&format!("{room}[IsSpectator]\nMulti4=yes"), "").is_err());
}

#[test]
fn spectator_requires_valid_opponents_and_canonical_slots() {
    let base = "[Settings]\nScenario=spawnmap.ini\n";
    for section in [
        "[IsSpectator]\nMulti1=True\n",
        "[IsSpectator]\nMulti32=Yes\n",
        "[IsSpectator]\nMulti1=maybe\n",
        "[IsSpectator]\nMulti01=False\n",
        "[IsSpectator]\nMulti33=False\n",
    ] {
        assert!(
            parse(&(base.to_owned() + section), "").is_err(),
            "accepted {section}"
        );
    }
    let config = parse(&(base.to_owned() + "[IsSpectator]\nMulti1=False\n"), "").unwrap();
    assert!(!config.unconsumed.iter().any(|v| v == "[isspectator]"));
}
#[test]
fn rejects_stale_out_of_bounds_and_invalid() {
    for input in [
        INPUT.replace("AIPlayers=2", "AIPlayers=3"),
        INPUT.replace("Multi3=2", "Multi33=2"),
        INPUT.replace("Scenario=spawnmap.ini", "Scenario=../spawnmap.ini"),
        INPUT.replace("Scenario=spawnmap.ini", "Scenario=spawnmap.ini:stream"),
        INPUT.replace("Multi2=0\n[Multi1", "Multi2=3\n[Multi1"),
        INPUT.replace("PlayerCount=1", "PlayerCount=2") + "\n[Other1]\nName=x\n",
        INPUT.replace("HouseAllyOne=0", "HouseAllyOne=2"),
        INPUT.replace("AIPlayers=2", "AIPlayers=bogus"),
    ] {
        assert!(parse(&input, "").is_err(), "accepted: {input}");
    }
    assert!(parse(INPUT, "[Audio]\nSoundVolume=NaN\n").is_err());
    assert_eq!(
        parse(&(INPUT.to_owned() + "\n[Settings]\nName=指挥官\n"), "")
            .unwrap()
            .local_name
            .as_deref(),
        Some("指挥官")
    );
    assert!(parse(INPUT, "").unwrap().local_name.is_none());
}
#[test]
fn captures_only_map_beside_launch_and_keeps_its_bytes() {
    let root = std::env::temp_dir().join(format!("vera-cncnet-test-{}", std::process::id()));
    let client = root.join("client");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&client).unwrap();
    std::fs::write(root.join("spawnmap.ini"), b"stale").unwrap();
    std::fs::write(
        client.join("spawn.ini"),
        b"\xef\xbb\xbf[Settings]\n; \xff comment\nName=\xff\nScenario=spawnmap.ini\n",
    )
    .unwrap();
    assert!(read(&client).is_err());
    std::fs::write(client.join("spawnmap.ini"), b"fresh").unwrap();
    let (_, captured) = read(&client).unwrap();
    std::fs::write(client.join("spawnmap.ini"), b"changed").unwrap();
    assert_eq!(captured, b"fresh");
    #[cfg(any(windows, unix))]
    {
        let link = client.join("linked.ini");
        #[cfg(windows)]
        let result = std::os::windows::fs::symlink_file(root.join("spawnmap.ini"), &link);
        #[cfg(unix)]
        let result = std::os::unix::fs::symlink(root.join("spawnmap.ini"), &link);
        if result.is_ok() {
            std::fs::write(
                client.join("spawn.ini"),
                b"[Settings]\nScenario=linked.ini\n",
            )
            .unwrap();
            assert!(read(&client).is_err());
            std::fs::remove_file(link).unwrap();
        }
    }
    std::fs::remove_file(client.join("spawn.ini")).unwrap();
    std::fs::remove_file(client.join("spawnmap.ini")).unwrap();
    std::fs::remove_file(root.join("spawnmap.ini")).unwrap();
    std::fs::remove_dir(client).unwrap();
    std::fs::remove_dir(root).unwrap();
}
#[test]
fn supports_32_and_refuses_33_slots() {
    let mut input = String::from("[Settings]\nScenario=map.ini\nAIPlayers=31\n[HouseHandicaps]\n");
    for i in 2..=32 {
        input.push_str(&format!("Multi{i}=1\n"));
    }
    assert_eq!(parse(&input, "").unwrap().players.len(), 32);
    input.push_str("Multi33=1\n");
    assert!(parse(&input, "").is_err());
}

#[test]
fn standard_map_category_and_room_policy_are_independent() {
    let battle = parse(INPUT, "").unwrap();
    assert_eq!(battle.mode, MatchMode::Battle);
    for flag in ["GameMode=2", "GameMode=FreeForAll", "AlliesAllowed=No"] {
        let single = parse(&format!("[Settings]\n{flag}"), "").unwrap();
        assert_eq!(single.mode, MatchMode::FreeForAll);
        for filter in ["", "standard", "naval, STANDARD,foo"] {
            let map = map::extract(format!("[Basic]\nGameMode={filter}").as_bytes()).unwrap();
            map.validate_room(&single).unwrap();
            map.validate_room(&battle).unwrap();
        }
        let map = map::extract(b"[Basic]\nGameMode=teamgame,naval").unwrap();
        assert!(map.validate_room(&single).is_err());
        assert!(map.validate_room(&battle).is_err());
        assert!(parse(&format!("{INPUT}\n[Settings]\n{flag}"), "").is_err());
        assert!(parse(&format!("[Settings]\n{flag}\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n[HouseTeams]\nMulti1=2\nMulti2=2"),"").is_err());
    }
    assert!(map::extract(b"[Basic]\nGameMode=standard\nGameMode=teamgame").is_err());
    for invalid in ["TeamGame", "9", "FreeForAll\nAlliesAllowed=true"] {
        assert!(parse(&format!("[Settings]\nGameMode={invalid}"), "").is_err());
    }
}

#[test]
fn captured_rooms_reject_aliased_slots_and_reserved_alliance_ids() {
    let map = map::extract(b"[Basic]\nGameMode=standard").unwrap();
    let mut captured = parse(INPUT, "").unwrap();
    captured.mode = MatchMode::FreeForAll;
    assert!(map.validate_room(&captured).is_err());
    captured.players[0].team = None;
    map.validate_room(&captured).unwrap();
    captured.players[1].team = Some(32);
    assert!(map.validate_room(&captured).is_err());
    captured.players[1].team = None;
    captured.players[1].slot = 0;
    assert!(map.validate_room(&captured).is_err());
    captured.players[1].slot = usize::MAX;
    assert!(map.validate_room(&captured).is_err());
}

#[test]
fn automatic_starts_use_seed_then_maximum_total_distance_and_skip_duplicate_cells() {
    let map =
        map::extract(b"[Waypoints]\n0=3003\n1=4004\n2=16016\n3=16016\n4=3016\n5=16003").unwrap();
    let room = "[Settings]\nAIPlayers=2\n[HouseHandicaps]\nMulti2=1\nMulti3=1";
    let first = parse(&format!("{room}\n[SpawnLocations]\nMulti3=0"), "").unwrap();
    let assigned = map.starting_cells(&first, |_| true).unwrap();
    assert_eq!(assigned, [map.starts[&2], map.starts[&4], map.starts[&0]]);
    let mut randomized = parse(room, "").unwrap();
    let mut first_cells = BTreeSet::new();
    for seed in 0..32 {
        randomized.seed = seed;
        let points = map.starting_cells(&randomized, |_| true).unwrap();
        assert_eq!(points, map.starting_cells(&randomized, |_| true).unwrap());
        assert_eq!(points.iter().collect::<BTreeSet<_>>().len(), 3);
        first_cells.insert(points[0]);
    }
    assert!(first_cells.len() > 1);
    let overlap = parse(&format!("{room}\n[SpawnLocations]\nMulti2=2\nMulti3=3"), "").unwrap();
    assert!(map.starting_cells(&overlap, |_| true).is_err());
}

#[test]
fn health_numbers_and_selection_flash_are_independent_opt_ins() {
    assert_eq!(parse(INPUT, "").unwrap().selection, Default::default());
    let active = parse(
        INPUT,
        "[Phobos]\nDigitalDisplay.Enable=true\nShowFlashOnSelecting=false",
    )
    .unwrap();
    assert!(active.selection.health_numbers && !active.selection.show_flash);
    let flash = parse(INPUT, "[Phobos]\nShowFlashOnSelecting=yes").unwrap();
    assert!(flash.selection.show_flash && !flash.selection.health_numbers);
    assert!(parse(INPUT, "[Phobos]\nDigitalDisplay.Enable=maybe").is_err());
}
