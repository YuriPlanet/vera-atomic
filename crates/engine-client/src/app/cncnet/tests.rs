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
fn spectator_section_is_parsed_independently_and_rejected() {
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
    assert!(parse(&(INPUT.to_owned() + "\n[Settings]\nName=duplicate\n"), "").is_ok());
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
