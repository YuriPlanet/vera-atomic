// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Self-contained, application-owned snapshot of a projected simulation map.

use crate::app::session::{RuleLayerFile, compile_demo_rules};
use engine_map::{
    CellCoord, NodeIndex, StaticMap, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode, TerrainCell,
};
use engine_net::Replay;
use std::{
    fs,
    io::{self, Cursor, Read},
    path::Path,
    sync::Arc,
};

const MAGIC: &[u8; 8] = b"VAMAP\0\x02\0";
const LIMIT: usize = 64 * 1024 * 1024;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn put_u32(out: &mut Vec<u8>, n: usize) -> io::Result<()> {
    out.extend_from_slice(
        &u32::try_from(n)
            .map_err(|_| invalid("map snapshot count overflow"))?
            .to_le_bytes(),
    );
    Ok(())
}
fn put_coord(out: &mut Vec<u8>, c: CellCoord) {
    out.extend_from_slice(&c.x.to_le_bytes());
    out.extend_from_slice(&c.y.to_le_bytes());
}
fn put_node(out: &mut Vec<u8>, n: SurfaceNode) {
    out.extend_from_slice(&n.surface.0.to_le_bytes());
    put_coord(out, n.cell);
}
fn put_terrain(out: &mut Vec<u8>, c: TerrainCell) {
    out.extend_from_slice(&c.height.to_le_bytes());
    out.extend_from_slice(&[u8::from(c.blocked), c.edges, c.land_type, c.ramp]);
}

/// Write all simulation-relevant static map fields without requiring retail assets.
pub fn write_map(path: &Path, map: &StaticMap) -> io::Result<()> {
    fs::write(path, encode_map(map)?)
}

pub(crate) fn encode_map(map: &StaticMap) -> io::Result<Vec<u8>> {
    let cells: Vec<_> = map.cells().collect();
    let nodes: Vec<_> = (0..map.node_slots())
        .filter_map(|i| map.node_at(NodeIndex::from_usize(i)))
        .collect();
    let surfaces: Vec<_> = nodes.iter().copied().filter(|n| n.surface.0 != 0).collect();
    let links: Vec<_> = nodes
        .iter()
        .flat_map(|&n| map.surface_links(n).iter().copied())
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&map.fingerprint().to_le_bytes());
    out.push(u8::from(map.retains_outside_playable()));
    put_u32(&mut out, cells.len())?;
    put_u32(&mut out, surfaces.len())?;
    put_u32(&mut out, links.len())?;
    put_u32(&mut out, map.sections().len())?;
    put_u32(&mut out, map.controls().len())?;
    for section in map.sections() {
        out.extend_from_slice(&section.surface.0.to_le_bytes());
        put_coord(&mut out, section.first);
        put_coord(&mut out, section.last);
        out.push(u8::from(section.enabled));
    }
    for (cell, surface) in map.controls() {
        put_coord(&mut out, *cell);
        out.extend_from_slice(&surface.0.to_le_bytes());
    }
    for (coord, terrain) in cells {
        put_coord(&mut out, coord);
        put_terrain(&mut out, terrain);
        out.push(
            u8::from(map.is_playable(coord) == Some(true))
                | (u8::from(map.clipped_structure_only(coord)) << 1)
                | (u8::from(map.fixture_anchor(coord)) << 2),
        );
    }
    for node in surfaces {
        put_node(&mut out, node);
        put_terrain(&mut out, map.surface_cell(node).expect("existing node"));
    }
    for link in links {
        put_node(&mut out, link.from);
        put_node(&mut out, link.to);
        out.push(link.entry_mask);
        out.extend_from_slice(&link.transit_ticks.to_le_bytes());
    }
    if out.len() > LIMIT {
        return Err(invalid("map snapshot exceeds size limit"));
    }
    Ok(out)
}

fn read_array<const N: usize>(r: &mut Cursor<&[u8]>) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn u8_value(r: &mut Cursor<&[u8]>) -> io::Result<u8> {
    Ok(read_array::<1>(r)?[0])
}
fn u16_value(r: &mut Cursor<&[u8]>) -> io::Result<u16> {
    Ok(u16::from_le_bytes(read_array(r)?))
}
fn u32_value(r: &mut Cursor<&[u8]>) -> io::Result<u32> {
    Ok(u32::from_le_bytes(read_array(r)?))
}
fn coord(r: &mut Cursor<&[u8]>) -> io::Result<CellCoord> {
    Ok(CellCoord {
        x: i32::from_le_bytes(read_array(r)?),
        y: i32::from_le_bytes(read_array(r)?),
    })
}
fn node(r: &mut Cursor<&[u8]>) -> io::Result<SurfaceNode> {
    Ok(SurfaceNode {
        surface: SurfaceId(u16_value(r)?),
        cell: coord(r)?,
    })
}
fn terrain(r: &mut Cursor<&[u8]>) -> io::Result<TerrainCell> {
    let height = i16::from_le_bytes(read_array(r)?);
    let blocked = match u8_value(r)? {
        0 => false,
        1 => true,
        _ => return Err(invalid("invalid blocked flag")),
    };
    Ok(TerrainCell {
        height,
        blocked,
        edges: u8_value(r)?,
        land_type: u8_value(r)?,
        ramp: u8_value(r)?,
    })
}

pub(crate) fn decode_map(bytes: &[u8]) -> io::Result<StaticMap> {
    if bytes.len() > LIMIT {
        return Err(invalid("map snapshot exceeds size limit"));
    }
    let mut r = Cursor::new(bytes);
    if &read_array::<8>(&mut r)? != MAGIC {
        return Err(invalid("invalid map snapshot magic"));
    }
    let fingerprint = u64::from_le_bytes(read_array(&mut r)?);
    let retained = match u8_value(&mut r)? {
        0 => false,
        1 => true,
        _ => return Err(invalid("invalid retained flag")),
    };
    let count = u32_value(&mut r)? as usize;
    let surface_count = u32_value(&mut r)? as usize;
    let link_count = u32_value(&mut r)? as usize;
    let section_count = u32_value(&mut r)? as usize;
    let control_count = u32_value(&mut r)? as usize;
    let expected = count
        .checked_mul(15)
        .and_then(|n| n.checked_add(section_count.checked_mul(19)?))
        .and_then(|n| n.checked_add(control_count.checked_mul(10)?))
        .and_then(|n| n.checked_add(surface_count.checked_mul(16)?))
        .and_then(|n| n.checked_add(link_count.checked_mul(23)?))
        .ok_or_else(|| invalid("map snapshot size overflow"))?;
    if expected != bytes.len().saturating_sub(r.position() as usize)
        || count > 512 * 512
        || surface_count > 512 * 512
        || section_count > surface_count
        || control_count > count
    {
        return Err(invalid("invalid map snapshot length or count"));
    }
    let mut sections = Vec::with_capacity(section_count);
    for _ in 0..section_count {
        sections.push(engine_map::SurfaceSection {
            surface: SurfaceId(u16_value(&mut r)?),
            first: coord(&mut r)?,
            last: coord(&mut r)?,
            enabled: match u8_value(&mut r)? {
                0 => false,
                1 => true,
                _ => return Err(invalid("invalid section state")),
            },
        });
    }
    let mut controls = Vec::with_capacity(control_count);
    for _ in 0..control_count {
        controls.push((coord(&mut r)?, SurfaceId(u16_value(&mut r)?)));
    }
    let mut cells = Vec::with_capacity(count);
    let mut clipped = Vec::new();
    let mut fixtures = Vec::new();
    for _ in 0..count {
        let c = coord(&mut r)?;
        let t = terrain(&mut r)?;
        let flags = u8_value(&mut r)?;
        if flags & !7 != 0 || (!retained && flags & 3 != 1) || (flags & 2 != 0 && !t.blocked) {
            return Err(invalid("invalid cell flags"));
        }
        if flags & 4 != 0 {
            fixtures.push(c);
        }
        if flags & 2 != 0 {
            clipped.push(c);
        }
        cells.push((c, t, flags & 1 != 0));
    }
    let mut surfaces = Vec::with_capacity(surface_count);
    for _ in 0..surface_count {
        surfaces.push(SurfaceCell {
            node: node(&mut r)?,
            terrain: terrain(&mut r)?,
        });
    }
    let mut links = Vec::with_capacity(link_count);
    for _ in 0..link_count {
        links.push(SurfaceLink {
            from: node(&mut r)?,
            to: node(&mut r)?,
            entry_mask: u8_value(&mut r)?,
            transit_ticks: u16_value(&mut r)?,
        });
    }
    let map = if retained {
        StaticMap::from_cells_with_playability(cells)
    } else {
        StaticMap::from_cells(cells.into_iter().map(|(c, t, _)| (c, t)).collect())
    }
    .map_err(io::Error::other)?;
    let map = map
        .with_clipped_structure_only(&clipped)
        .with_fixture_anchors(&fixtures)
        .map_err(io::Error::other)?
        .with_topology(surfaces, links)
        .map_err(io::Error::other)?
        .with_sections(sections, controls)
        .map_err(io::Error::other)?;
    if map.fingerprint() != fingerprint {
        return Err(invalid("map snapshot fingerprint mismatch"));
    }
    Ok(map)
}

/// Verify rules, initial scene, map identity and every recorded frame without assets.
pub fn verify(directory: &Path) -> io::Result<Vec<u64>> {
    let layer = RuleLayerFile::read(&directory.join("runtime.vrules"))?;
    let rules = compile_demo_rules(Some(&layer))?.rules;
    let replay = Replay::read_file(directory.join("session.vareplay"))?;
    let file = fs::File::open(directory.join("map.vamap"))?;
    if file.metadata()?.len() > LIMIT as u64 {
        return Err(invalid("map snapshot exceeds size limit"));
    }
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    let map = decode_map(&bytes)?;
    replay
        .verify_on_map(rules, Arc::new(map))
        .map_err(|e| io::Error::other(format!("replay verification failed: {e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionHost;
    use engine_schema::{
        compile_ini,
        vrules::{StripMode, export_runtime_rules},
    };
    use engine_sim::HouseSetup;

    fn sample_map() -> StaticMap {
        let terrain = TerrainCell {
            ramp: 3,
            height: 2,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let a = CellCoord { x: -1, y: 0 };
        let b = CellCoord { x: 0, y: 0 };
        let c = CellCoord { x: 1, y: 0 };
        let extra = SurfaceNode {
            surface: SurfaceId(3),
            cell: a,
        };
        let ground = SurfaceNode {
            surface: SurfaceId(0),
            cell: b,
        };
        StaticMap::from_cells_with_playability(vec![
            (a, terrain, true),
            (b, terrain, true),
            (
                c,
                TerrainCell {
                    blocked: true,
                    ..terrain
                },
                false,
            ),
        ])
        .unwrap()
        .with_clipped_structure_only(&[c])
        .with_topology(
            vec![SurfaceCell {
                node: extra,
                terrain,
            }],
            vec![SurfaceLink {
                from: extra,
                to: ground,
                entry_mask: 255,
                transit_ticks: 12,
            }],
        )
        .unwrap()
    }

    #[test]
    fn bundle_verifies_recorded_frames_and_rejects_damaged_map() {
        let dir = std::env::temp_dir().join(format!(
            "vera-bundle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let map = sample_map();
        write_map(&dir.join("map.vamap"), &map).unwrap();
        let decoded = decode_map(&fs::read(dir.join("map.vamap")).unwrap()).unwrap();
        assert_eq!(decoded.fingerprint(), map.fingerprint());
        assert_eq!(decoded.cell(CellCoord { x: -1, y: 0 }).unwrap().ramp, 3);
        assert_eq!(
            decoded
                .surface_cell(SurfaceNode {
                    surface: SurfaceId(3),
                    cell: CellCoord { x: -1, y: 0 }
                })
                .unwrap()
                .ramp,
            3
        );
        assert!(decoded.retains_outside_playable());
        assert!(decoded.clipped_structure_only(CellCoord { x: 1, y: 0 }));
        assert_eq!(
            decoded
                .surface_links(SurfaceNode {
                    surface: SurfaceId(3),
                    cell: CellCoord { x: -1, y: 0 }
                })
                .len(),
            1
        );
        let compilation = compile_ini("test.ini", "[Entity:Unit]\n").unwrap();
        fs::write(
            dir.join("runtime.vrules"),
            export_runtime_rules(&compilation, StripMode::Bindings).unwrap(),
        )
        .unwrap();
        let mut host = SessionHost::new(
            map,
            compilation,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            vec![],
        )
        .unwrap();
        host.start_recording().unwrap();
        host.step(&[]).unwrap();
        let snapshot = host.snapshot_recording().unwrap();
        snapshot.write_file(dir.join("session.vareplay")).unwrap();
        assert_eq!(verify(&dir).unwrap(), host.verify(&snapshot).unwrap());
        host.step(&[]).unwrap();
        assert_eq!(host.snapshot_recording().unwrap().frame_count(), 2);
        let mut bytes = fs::read(dir.join("map.vamap")).unwrap();
        bytes[8] ^= 1;
        fs::write(dir.join("map.vamap"), bytes).unwrap();
        assert!(verify(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plain_map_and_malformed_snapshots() {
        let cell = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
        };
        let map = StaticMap::from_cells(vec![(CellCoord { x: 0, y: 0 }, cell)]).unwrap();
        let path = std::env::temp_dir().join(format!(
            "vera-map-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_map(&path, &map).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"VAMAP\0\x02\0");
        let mut previous_version = bytes.clone();
        previous_version[6] = 1;
        assert!(decode_map(&previous_version).is_err());
        let decoded = decode_map(&bytes).unwrap();
        assert!(!decoded.retains_outside_playable());
        assert_eq!(decoded.fingerprint(), map.fingerprint());
        assert!(decode_map(&bytes[..bytes.len() - 1]).is_err());
        let mut trailing = bytes;
        trailing.push(0);
        assert!(decode_map(&trailing).is_err());
        fs::remove_file(path).unwrap();
    }
}
