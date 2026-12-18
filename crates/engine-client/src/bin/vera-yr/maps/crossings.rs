// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Convert legacy cross sections or native rectangles into the same map graph.
//! VERA reference: map/bridge_facts.rs, sim/bridge_state/ordinary.rs,
//! map/tubes.rs and sim/movement/tube_movement.rs (2b49b6823).
use super::{tiles::*, *};
use engine_client::ini::Section;
use engine_map::{
    CellCoord as C, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode as Node, SurfaceSection,
    TerrainCell,
    retail::{LoadedMap, OverlayRecord},
};

#[derive(Default)]
pub(super) struct Routes {
    pub links: Vec<SurfaceLink>,
    rows: Vec<Row>,
    controls: Vec<(C, SurfaceId)>,
    legacy: bool,
    approaches: BTreeMap<C, (Node, C)>,
}

struct Row {
    middle: C,
    horizontal: bool,
    radius: i32,
    height: i16,
    enabled: bool,
    image: Option<(String, u8)>,
    surface: SurfaceId,
}

fn shift(c: C, horizontal: bool, n: i32) -> C {
    if horizontal {
        C { x: c.x + n, ..c }
    } else {
        C { y: c.y + n, ..c }
    }
}
fn base(cell: C) -> Node {
    Node {
        cell,
        surface: SurfaceId(0),
    }
}
fn coord(raw: &str) -> Result<C> {
    let (x, y) = pair(raw)?;
    if !(0..512).contains(&x) || !(0..512).contains(&y) {
        return Err("coordinate outside map bounds".into());
    }
    Ok(C { x, y })
}

// Explicit paths retain the entrance heading. Diagonals cost sqrt(2) grid
// lengths, rounded once at the end. Native maps can set exact timing.
pub(super) fn tube(f: &[i32]) -> Result<SurfaceLink> {
    let mut pos = C { x: f[0], y: f[1] };
    let from = base(pos);
    let to = base(C { x: f[3], y: f[4] });
    let mut distance = 0;
    const STEPS: [(i32, i32); 8] = [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];
    for &heading in &f[5..] {
        let (dx, dy) = STEPS[heading as usize];
        pos.x += dx;
        pos.y += dy;
        distance += if dx * dy == 0 { 256 } else { 362 };
    }
    if pos != to.cell {
        // Some maps terminate the run at the last interior cell.
        let dx = to.cell.x - pos.x;
        let dy = to.cell.y - pos.y;
        if (dx, dy) != STEPS[*f.last().unwrap() as usize] {
            return Err("tube path does not reach exit".into());
        }
        distance += if dx * dy == 0 { 256 } else { 362 };
    }
    Ok(SurfaceLink {
        from,
        to,
        entry_mask: 1 << [3, 7, 0, 4, 1, 5, 2, 6][f[2] as usize],
        transit_ticks: u16::try_from((distance + 31) / 32)?,
    })
}

pub(super) fn native(sections: Vec<Section>) -> Result<(Vec<Section>, Routes)> {
    let mut routes = Routes::default();
    let mut rest = vec![];
    let mut id = 0u16;
    for section in sections {
        let Some((kind, name)) = section.name.split_once(':') else {
            rest.push(section);
            continue;
        };
        if !matches!(kind, "Deck" | "Passage") {
            rest.push(section);
            continue;
        }
        if name.is_empty() {
            return Err("empty crossing name".into());
        }
        let mut f = section.fields;
        let from = coord(&need(&mut f, "From")?)?;
        let to = coord(&need(&mut f, "To")?)?;
        if kind == "Passage" {
            let transit_ticks = need(&mut f, "Ticks")?.parse()?;
            if transit_ticks == 0 {
                return Err("passage Ticks must be positive".into());
            }
            let entry_mask = match take(&mut f, "Entry") {
                None => 255,
                Some(v) => {
                    1 << ["E", "S", "W", "N", "SE", "SW", "NW", "NE"]
                        .iter()
                        .position(|&h| h == v)
                        .ok_or("invalid Entry")?
                }
            };
            let from = routes.endpoint(
                &mut id,
                from,
                take(&mut f, "FromInset")
                    .as_deref()
                    .map(coord)
                    .transpose()?,
                true,
                entry_mask,
            )?;
            let to = routes.endpoint(
                &mut id,
                to,
                take(&mut f, "ToInset").as_deref().map(coord).transpose()?,
                false,
                entry_mask,
            )?;
            routes.links.push(SurfaceLink {
                from,
                to,
                entry_mask,
                transit_ticks,
            });
        } else {
            id = id.checked_add(1).ok_or("too many decks")?;
            let surface = SurfaceId(id);
            let horizontal = from.y == to.y;
            if from == to || from.x > to.x || from.y > to.y || (!horizontal && from.x != to.x) {
                return Err("Deck requires an increasing orthogonal axis".into());
            }
            let count = (to.x - from.x) + (to.y - from.y) + 1;
            let width = need(&mut f, "Width")?.parse::<i32>()?;
            if !matches!(width, 1 | 3 | 5) {
                return Err("Deck Width must be 1, 3 or 5".into());
            }
            let height = need(&mut f, "Height")?.parse()?;
            let broken = take(&mut f, "Broken")
                .map(|s| s.parse::<i32>())
                .transpose()?;
            if broken.is_some_and(|i| !(0..count).contains(&i)) {
                return Err("Broken index outside Deck".into());
            }
            let image = take(&mut f, "Image");
            let frame = take(&mut f, "Frame")
                .map(|s| s.parse())
                .transpose()?
                .unwrap_or(0);
            if let Some(value) = take(&mut f, "Controls") {
                for pair in value.split('|') {
                    routes.controls.push((coord(pair)?, surface));
                }
            }
            for i in 0..count {
                routes.rows.push(Row {
                    middle: shift(from, horizontal, i),
                    horizontal,
                    radius: width / 2,
                    height,
                    enabled: broken != Some(i),
                    image: image.clone().map(|v| (v, frame)),
                    surface,
                });
            }
        }
        finish(f)?;
    }
    Ok((rest, routes))
}

impl Routes {
    // A visible approach under raised terrain shares the same node in both directions.
    fn endpoint(
        &mut self,
        id: &mut u16,
        mouth: C,
        inner: Option<C>,
        entering: bool,
        entry_mask: u8,
    ) -> Result<Node> {
        let Some(cell) = inner else {
            return Ok(base(mouth));
        };
        if cell.x.abs_diff(mouth.x) + cell.y.abs_diff(mouth.y) != 1 {
            return Err("Inset must adjoin its mouth".into());
        }
        let n = if let Some(&(n, old)) = self.approaches.get(&cell) {
            if old != mouth {
                return Err("ambiguous passage mouth".into());
            }
            n
        } else {
            *id = id.checked_add(1).ok_or("too many surfaces")?;
            let n = Node {
                cell,
                surface: SurfaceId(*id),
            };
            self.approaches.insert(cell, (n, mouth));
            n
        };
        let (src, dst) = if entering {
            (base(mouth), n)
        } else {
            (n, base(mouth))
        };
        let link = SurfaceLink {
            from: src,
            to: dst,
            entry_mask: if entering { entry_mask } else { 255 },
            transit_ticks: 0,
        };
        if !self.links.contains(&link) {
            self.links.push(link);
        }
        Ok(n)
    }
    fn portals(&mut self, loaded: &mut LoadedMap, mut id: u16, mapping: &Mapping) -> Result<()> {
        if self.links.is_empty() {
            return Ok(());
        }
        let mut ends = BTreeMap::new();
        for l in &self.links {
            for cell in [l.from.cell, l.to.cell] {
                ends.insert(cell, (cell, None, 0u16));
            }
        }
        let mut changed = std::collections::BTreeSet::new();
        let mut mouths = Vec::new();
        for tile in &loaded.visuals.cells {
            let Some(mat) = loaded.visuals.theater.material(tile.tile_index as usize) else {
                continue;
            };
            let Some((stem, _)) = mat.image.split_once('.') else {
                continue;
            };
            let Some(spec) = mapping.portals.get(&stem.to_ascii_lowercase()) else {
                continue;
            };
            let at = tile.coord;
            if tile.subtile == spec.subtile {
                loaded.objects.overlays.push(OverlayRecord {
                    cell: at,
                    id: 255,
                    name: Some(spec.cover.clone()),
                    data: Some(0),
                    wall: false,
                    tiberium: false,
                    crate_type: false,
                    entity_selected: None,
                });
            }
            if !ends.contains_key(&at) {
                continue;
            }
            let mut terrain = loaded.map.cell(at).ok_or("missing portal")?;
            if terrain.land_type == 0 && terrain.blocked && !loaded.map.fixture_anchor(at) {
                terrain.blocked = false;
                terrain.land_type = 1;
                loaded.map.replace_base(at, terrain)?;
                changed.insert(at);
            }
            mouths.push((at, terrain, spec));
        }
        // Restoring a blocked floor also changes both directions of its edges.
        paint::refresh_edges(&mut loaded.map, &changed)?;
        for (at, terrain, spec) in mouths {
            // A partial portal TMP may leave ordinary road between the tube
            // record and the cliff. Only shift the seam if we actually find
            // raised cover across a continuous, level approach.
            let [dx, dy] = spec.inward;
            let mut mouth = at;
            for steps in 0..=spec.max_approach {
                let inner = C {
                    x: mouth.x + dx,
                    y: mouth.y + dy,
                };
                let Some(next) = loaded.map.cell(inner) else {
                    break;
                };
                if next.height > terrain.height {
                    ends.insert(at, (mouth, Some(inner), u16::from(steps) + 1));
                    break;
                }
                if next.height != terrain.height
                    || next.blocked
                    || next.ramp != 0
                    || next.land_type != terrain.land_type
                    || loaded.map.fixture_anchor(inner)
                    || !loaded.map.can_cross(mouth, inner)
                {
                    break;
                }
                mouth = inner;
            }
        }
        for l in std::mem::take(&mut self.links) {
            let (entry, src, a) = ends[&l.from.cell];
            let (exit, dst, b) = ends[&l.to.cell];
            let visible = a + b;
            if visible * 8 >= l.transit_ticks {
                self.links.push(l);
                continue;
            }
            let from = self.endpoint(&mut id, entry, src, true, l.entry_mask)?;
            let to = self.endpoint(&mut id, exit, dst, false, l.entry_mask)?;
            self.links.push(SurfaceLink {
                from,
                to,
                transit_ticks: l.transit_ticks - visible * 8,
                ..l
            });
        }
        Ok(())
    }

    pub fn project(&mut self, loaded: &mut LoadedMap, mapping: &Mapping) -> Result<()> {
        self.legacy = true;
        let mut rows = vec![];
        for o in &mut loaded.objects.overlays {
            let d = o.data.unwrap_or(0);
            let (horizontal, high, enabled) = match o.id {
                24 | 237 => (true, true, d % 9 < 6),
                25 | 238 => (false, true, d % 9 < 6),
                74..=101 | 205..=232 if d == 1 => (
                    matches!(o.id,74..=82|92..=95|100|205..=213|223..=226|231),
                    false,
                    !matches!(o.id, 100 | 101 | 231 | 232),
                ),
                _ => continue,
            };
            // The overlay marks the centre lane, in line with both TMP abutments.
            let middle = o.cell;
            if [-1, 0, 1]
                .iter()
                .any(|&n| loaded.map.cell(shift(middle, !horizontal, n)).is_none())
            {
                continue;
            }
            let height = loaded.map.cell(o.cell).unwrap().height + if high { 4 } else { 0 };
            // Store the body at the deck centre. Keep the raw record in the audit.
            if high {
                let phase = if horizontal { 0 } else { 9 };
                let variant = if d % 9 == 0 || !enabled {
                    [[0, 1, 2, 3], [3, 2, 1, 0], [2, 3, 0, 1], [1, 0, 3, 2]]
                        [(o.cell.y & 3) as usize][(o.cell.x & 3) as usize]
                } else {
                    d % 9
                };
                o.data = Some(phase + variant);
            } else if !enabled {
                o.name = Some(
                    match o.id {
                        100 => "LOBRDG01",
                        101 => "LOBRDG10",
                        231 => "LOBRDB01",
                        _ => "LOBRDB10",
                    }
                    .into(),
                );
            }
            rows.push((horizontal, high, middle, height, enabled));
        }
        rows.sort_by_key(|&(x, high, c, ..)| (x, high, if x { (c.y, c.x) } else { (c.x, c.y) }));
        let mut id = 0u16;
        let mut next = None;
        for (horizontal, high, middle, height, enabled) in rows {
            if next != Some((horizontal, high, middle)) {
                id = id.checked_add(1).ok_or("surface overflow")?;
            }
            next = Some((horizontal, high, shift(middle, horizontal, 1)));
            self.rows.push(Row {
                middle,
                horizontal,
                radius: 1,
                height,
                enabled,
                surface: SurfaceId(id),
                image: None,
            });
        }
        self.portals(loaded, id, mapping)
    }

    pub fn install(
        self,
        loaded: &mut LoadedMap,
        report: &mut audit::Report,
        receipt: &mut Receipt,
    ) -> Result<()> {
        if self.rows.is_empty() && self.links.is_empty() {
            return Ok(());
        }
        let mut cells = vec![];
        for (_, (node, mouth)) in self.approaches {
            let terrain = loaded.map.cell(mouth).ok_or("missing approach")?;
            if loaded
                .map
                .cell(node.cell)
                .is_none_or(|t| t.height <= terrain.height)
            {
                return Err("Inset requires higher terrain".into());
            }
            cells.push(SurfaceCell {
                node,
                terrain: TerrainCell {
                    edges: 0,
                    ramp: 0,
                    ..terrain
                },
            });
        }
        let mut links = self.links;
        let mut controls = self.controls;
        let mut sections = vec![];
        let mut ends = BTreeMap::new();
        let mut projected = BTreeMap::new();
        for row in &self.rows {
            let Row {
                middle,
                horizontal,
                radius,
                height,
                enabled,
                surface,
                ..
            } = *row;
            let first = shift(middle, !horizontal, -radius);
            let last = shift(middle, !horizontal, radius);
            let section = SurfaceSection {
                surface,
                first,
                last,
                enabled,
            };
            for node in section.nodes() {
                if projected.insert(node.cell, surface).is_some() {
                    return Err(format!("overlapping deck at {:?}", node.cell).into());
                }
                cells.push(SurfaceCell {
                    node,
                    terrain: TerrainCell {
                        height,
                        ramp: 0,
                        land_type: 1,
                        blocked: false,
                        edges: 15,
                    },
                });
            }
            sections.push(section);
            if let Some((name, data)) = &row.image {
                loaded.objects.overlays.push(OverlayRecord {
                    cell: middle,
                    id: 255,
                    name: Some(name.clone()),
                    data: Some(*data),
                    wall: false,
                    tiberium: false,
                    crate_type: false,
                    entity_selected: None,
                });
            }
        }
        for (row, section) in self.rows.iter().zip(&sections) {
            for step in [-1, 1] {
                let end = shift(row.middle, row.horizontal, step);
                if projected.contains_key(&end) {
                    continue;
                }
                ends.insert(end, row.surface);
                for node in section.nodes() {
                    let c = shift(node.cell, row.horizontal, step);
                    if loaded.map.cell(c).is_none_or(|t| {
                        t.blocked || t.land_type == 3 || t.height.abs_diff(row.height) > 1
                    }) {
                        continue;
                    }
                    for (from, to) in [(base(c), node), (node, base(c))] {
                        links.push(SurfaceLink {
                            from,
                            to,
                            entry_mask: 255,
                            transit_ticks: 0,
                        });
                    }
                }
            }
        }
        if self.legacy {
            for hut in loaded
                .objects
                .structures
                .iter()
                .filter(|s| s.type_id.eq_ignore_ascii_case("CABHUT"))
            {
                let cell = hut.cell;
                if projected.contains_key(&cell) || loaded.map.cell(cell).is_none() {
                    continue;
                }
                let nearest = (-5..=5)
                    .flat_map(|x| (-5..=5).map(move |y| (x, y)))
                    .filter_map(|(x, y)| {
                        ends.get(&C {
                            x: cell.x + x,
                            y: cell.y + y,
                        })
                        .map(|&s| (x * x + y * y, s))
                    })
                    .min();
                if let Some((_, surface)) = nearest {
                    controls.push((cell, surface));
                } else {
                    *receipt
                        .warnings
                        .entry("no adjacent section for surface control".into())
                        .or_default() += 1;
                }
            }
        }
        let stats = report.stats.entry("topology".into()).or_default();
        for (key, count) in [
            ("sections", sections.len()),
            ("closed", sections.iter().filter(|s| !s.enabled).count()),
            ("controls", controls.len()),
            ("links", links.len()),
        ] {
            stats.insert(key.into(), count);
        }
        loaded.map = std::mem::take(&mut loaded.map)
            .with_topology(cells, links)?
            .with_sections(sections, controls)?;
        Ok(())
    }
}
