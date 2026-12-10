// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only ordinary map lighting; no simulation state is changed.
use crate::native::{self, Sections};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapLighting {
    pub ambient: f32,
    pub rgb: [f32; 3],
    pub ground: f32,
    pub level: f32,
}

pub(super) fn parse(sections: &Sections) -> Option<MapLighting> {
    sections.get("lighting")?;
    let read = |key, default| {
        native::value(sections, "lighting", key)
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(-2.0, 2.0))
            .unwrap_or(default)
    };
    Some(MapLighting {
        ambient: read("ambient", 1.0),
        rgb: [read("red", 1.0), read("green", 1.0), read("blue", 1.0)],
        ground: read("ground", 0.05),
        level: read("level", 0.008),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_section_stays_absent_and_present_uses_native_defaults() {
        assert_eq!(parse(&native::ini(b"[Map]", "map").unwrap()), None);
        let profile = parse(
            &native::ini(
                b"[Lighting]\nRed=.7\nBlue=NaN\nAmbient=3e38\nGreen=-3e38\n",
                "map",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            profile,
            MapLighting {
                ambient: 2.0,
                rgb: [0.7, -2.0, 1.0],
                ground: 0.05,
                level: 0.008
            }
        );
    }
    #[test]
    fn lighting_does_not_change_projected_static_map() {
        use engine_assets::{ArchiveSource, AssetError, SharedBytes};
        struct Source;
        impl ArchiveSource for Source {
            fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
                if name == "tile02.tem" || name == "second01.tem" {
                    let mut bytes = vec![0; 80];
                    bytes[0..4].copy_from_slice(&3_u32.to_le_bytes());
                    bytes[4..8].copy_from_slice(&1_u32.to_le_bytes());
                    bytes[8..12].copy_from_slice(&60_u32.to_le_bytes());
                    bytes[12..16].copy_from_slice(&30_u32.to_le_bytes());
                    bytes[16..20].copy_from_slice(&28_u32.to_le_bytes());
                    return Ok(Some(SharedBytes::from(std::sync::Arc::<[u8]>::from(bytes))));
                }
                let bytes: &[u8] = match name {
                    "temperatmd.ini" => b"[General]\nClearTile=1\n[TileSet0000]\nTilesInSet=3\nLastTilesInSet=2\nFileName=tile\n[TileSet0001]\nTilesInSet=2\nFileName=second\n",
                    "rulesmd.ini" => b"[Clear]\nTrack=1\n",
                    _ => return Ok(None),
                };
                Ok(Some(SharedBytes::from(std::sync::Arc::<[u8]>::from(bytes))))
            }
        }
        const MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,20,20\nLocalSize=0,0,20,20\n[IsoMapPack5]\n1=MAAsAD0OAA4A/////wcAAA0ADgACAAAAAQAADAAOAAIAAAACAAABAAEADycAAAAAABEAAA==\n";
        let plain = super::super::project_map("plain", MAP.as_bytes(), &Source).unwrap();
        let text = format!(
            "{MAP}[Lighting]\nAmbient=.8\nRed=.7\nGreen=.6\nBlue=.5\nGround=.2\nLevel=.04\n"
        );
        let lit = super::super::project_map("lit", text.as_bytes(), &Source).unwrap();
        assert_eq!(plain.lighting, None);
        assert_eq!(
            lit.lighting,
            Some(MapLighting {
                ambient: 0.8,
                rgb: [0.7, 0.6, 0.5],
                ground: 0.2,
                level: 0.04
            })
        );
        assert_eq!(plain.map.fingerprint(), lit.map.fingerprint());
        assert_eq!(plain.visuals.cells, lit.visuals.cells);
    }
}
