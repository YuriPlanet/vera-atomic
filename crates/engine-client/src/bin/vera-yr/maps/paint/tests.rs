// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

struct Files;
impl ArchiveSource for Files {
    fn read(&self, name: &str, _: usize) -> std::result::Result<Option<SharedBytes>, AssetError> {
        let count = match name {
            "base.tem" | "other.sno" | "edge.sno" | "slope.sno" => 1,
            "pair.tem" => 2,
            _ => return Ok(None),
        };
        let mut bytes = vec![0; 16 + 4 * count];
        bytes[0] = count as u8;
        bytes[4] = 1;
        bytes[8] = 60;
        bytes[12] = 30;
        for i in 0..count {
            let start = bytes.len();
            bytes[16 + 4 * i..20 + 4 * i].copy_from_slice(&(start as u32).to_le_bytes());
            bytes.resize(start + 52 + 900, 0);
            bytes[start + 42] = u8::from(name == "slope.sno");
        }
        Ok(Some(SharedBytes::from(std::sync::Arc::<[u8]>::from(bytes))))
    }
}
const SET: &str = "[TileSet:A]
Palette=isotem.pal
Profile=Plain
Tile.Pair=pair.tem
Tile.Missing=missing.tem
[Tile:A.Grass]
Image=base.tem
Number=0
Group=Grass
Connect=Cold
Transition.2=B.Edge
[TileSet:B]
Palette=isosno.pal
Profile=Frost
Tile.Edge=edge.sno
[Tile:B.Snow]
Image=other.sno
Number=0
Group=Cold
Connect=Grass
";
fn draw(set: &str, layer: &str) -> Result<(LoadedMap, Receipt)> {
    let text = format!("; license\n[AtomicMap]\nSize=4,3\nDefault=A.Grass\nStart.0=0,0\n{layer}");
    assert!(is_native(text.as_bytes()));
    let catalog = registry(set)?;
    let mut parts = cncnet::map::extract(&[])?;
    let (mut map, layer, default) = native(&text, &mut parts, &catalog)?;
    let mut receipt = Receipt::default();
    apply(
        &mut map,
        catalog,
        layer,
        "",
        Some(&default),
        &Files,
        &mut receipt,
    )?;
    Ok((map, receipt))
}
fn image(map: &LoadedMap, x: i32, y: i32) -> String {
    let cell = map
        .visuals
        .cells
        .iter()
        .find(|v| v.coord == C { x, y })
        .unwrap();
    map.visuals
        .theater
        .filename(cell.tile_index as usize)
        .unwrap()
}
#[test]
fn cross_family_lat_manual_seams_and_logical_terrain() {
    let (base, _) = draw(SET, "").unwrap();
    let (snow, r) = draw(
        SET,
        "[Paint:1,1]\nTile=B.Snow\n[Biome:all]\nRect=0,0,4,3\nTileSet=A\n[Appearance]\n1,1=B",
    )
    .unwrap();
    assert!(r.warnings.is_empty());
    assert_eq!(snow.visuals.theater.biomes[&C { x: 1, y: 1 }], "FROST");
    assert_eq!(snow.map.fingerprint(), base.map.fingerprint());
    assert_eq!(snow.visuals.theater.len(), 2);
    let (auto, r) = draw(SET, "[Paint:2,1]\nTile=A.Pair").unwrap();
    assert!(!r.warnings.is_empty());
    assert_eq!(image(&auto, 1, 1), "edge.sno");
    assert_eq!(image(&auto, 2, 0), "base.tem");
    assert_eq!(image(&auto, 3, 1), "pair.tem");
    assert_eq!(auto.map.fingerprint(), base.map.fingerprint());
    let (manual, _) = draw(
        SET,
        "[Paint:2,1]\nTile=A.Pair\n[Paint:1,1]\nTile=A.Grass\nTransition=Manual\nLandType=Water",
    )
    .unwrap();
    assert_eq!(image(&manual, 1, 1), "base.tem");
    assert_ne!(manual.map.fingerprint(), base.map.fingerprint());
    let water = manual.map.cell(C { x: 1, y: 1 }).unwrap();
    assert!(!water.allows_surface(1) && water.allows_surface(2));
    let (rise, _) = draw(SET, "[Paint:1,1]\nTile=B.Snow\nHeight=1").unwrap();
    let (a, b) = (C { x: 1, y: 1 }, C { x: 2, y: 1 });
    assert!(base.map.can_cross(a, b));
    assert!(!rise.map.can_cross(a, b) && !rise.map.can_cross(b, a));
}
#[test]
fn invalid_catalog_and_placement_are_diagnosed() {
    for suffix in [
        "[Tile:A.Other]\nImage=base.tem\nNumber=0",
        "[Tile:A.Pair]\nImage=base.tem",
        "[Tile:B.Oops]\nImage=../outside.tem",
        "[Tile:A.Test]\nImage=test.tem\nGroup=G\nTransition.3=B.Missing",
    ] {
        assert!(registry(&format!("{SET}{suffix}")).is_err(), "{suffix}");
    }
    for layer in [
        "[Paint:3,1]\nTile=A.Pair",
        "[Paint:0,0]\nTile=A.Pair\n[Paint:1,0]\nTile=B.Snow",
        "[Paint:1,1]\nTile=A.Grass\nSubtile=4",
        "[Paint:1,2]\nTile=A.Grass\nLandType=Mud",
        "[Biome:x]\nRect=0,1,4,3\nTileSet=A",
        "[Paint:2,1]\nTile=B.Snow\nBogus=1",
    ] {
        assert!(draw(SET, layer).is_err(), "{layer}");
    }
    let err = draw(SET, "[Paint:2,1]\nTile=A.Missing")
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("A.Missing") && err.contains("x: 2"), "{err}");
    assert!(
        draw(
            &SET.replace("edge.sno", "slope.sno"),
            "[Paint:2,1]\nTile=A.Pair"
        )
        .is_err()
    );
}

#[test]
fn legacy_visual_fill_preserves_elevation_and_uses_local_numbers() {
    let (mut map, mut receipt) = draw(SET, "[Paint:1,1]\nTile=A.Pair\nHeight=2").unwrap();
    let before = map.map.fingerprint();
    let change = |map: &mut LoadedMap, receipt: &mut Receipt, key: &str| {
        apply(
            map,
            registry(SET).unwrap(),
            vec![],
            &format!("[Fill:strip]\nRect=0,1,3,1\nTile={key}\nVisualOnly=yes"),
            None,
            &Files,
            receipt,
        )
    };
    change(&mut map, &mut receipt, "B.Snow").unwrap();
    assert_eq!(map.map.fingerprint(), before);
    assert_eq!(image(&map, 1, 1), "other.sno");
    assert_eq!(image(&map, 1, 2), "base.tem");
    assert!(registry(&format!("{SET}[Tile:A.Bad]\nImage=base.tem\nShadow=65535")).is_err());
    assert!(draw(SET, "[Fill:strip]\nRect=0,1,3,1\nTile=A.Pair").is_err());
    assert!(draw(SET, "[Fill:strip]\nRect=0,1,3,1\nTile=A.Pair\nSubtile=1").is_ok());
}
