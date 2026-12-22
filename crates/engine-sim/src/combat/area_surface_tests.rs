// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{
    CellCoord, StaticMap, SurfaceCell, SurfaceId, SurfaceLink, SurfaceNode, SurfaceSection,
    TerrainCell,
};
use engine_schema::{RuleKind, SearchAreaDef, TemplateId, compile_ini};
use std::sync::Arc;

const WIDTH: i32 = 32;
const HEIGHT: i32 = 40;

fn terrain(height: i16) -> TerrainCell {
    TerrainCell {
        height,
        ramp: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    }
}

fn bridge_surface(surface: u16, cell: CellCoord, height: i16) -> SurfaceCell {
    SurfaceCell {
        node: SurfaceNode {
            surface: SurfaceId(surface),
            cell,
        },
        terrain: terrain(height),
    }
}

fn zero_link(from: SurfaceNode, to: SurfaceNode, entry_mask: u8) -> SurfaceLink {
    SurfaceLink {
        from,
        to,
        entry_mask,
        transit_ticks: 0,
    }
}

fn timed_link(from: SurfaceNode, to: SurfaceNode, transit_ticks: u16) -> SurfaceLink {
    SurfaceLink {
        from,
        to,
        entry_mask: u8::MAX,
        transit_ticks,
    }
}

pub(super) fn node(surface: u16, x: i32, y: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: CellCoord { x, y },
    }
}

pub(super) fn crossings_map(broken_gate: bool, tunnel_ticks: u16) -> Arc<StaticMap> {
    let cells = (0..HEIGHT)
        .flat_map(|y| {
            (0..WIDTH).map(move |x| {
                let height = if (x <= 10 && y <= 18)
                    || (x == 11 && (11..=18).contains(&y))
                    || (x >= 19 && y <= 18)
                    || ((13..=17).contains(&x) && y >= 19)
                {
                    4
                } else {
                    0
                };
                (CellCoord { x, y }, terrain(height))
            })
        })
        .collect();
    let mut extra = Vec::new();
    for y in 11..=13 {
        for x in 12..=18 {
            extra.push(bridge_surface(1, CellCoord { x, y }, 4));
        }
    }
    extra.push(bridge_surface(2, CellCoord { x: 17, y: 12 }, 4));
    extra.push(bridge_surface(3, CellCoord { x: 20, y: 12 }, 4));
    extra.push(bridge_surface(5, CellCoord { x: 21, y: 13 }, 5));
    extra.push(bridge_surface(6, CellCoord { x: 12, y: 28 }, 0));
    let mut links = Vec::new();
    for y in 11..=13 {
        for (deck_x, bank_x) in [(12, 11), (18, 19)] {
            let deck = node(1, deck_x, y);
            let bank = node(0, bank_x, y);
            links.push(zero_link(deck, bank, u8::MAX));
            links.push(zero_link(bank, deck, u8::MAX));
        }
    }
    // Physical continuity ignores the authored movement direction.
    links.push(zero_link(node(0, 19, 12), node(3, 20, 12), 1));
    // A zero-time link whose shared edge differs by one terrain level.
    links.push(zero_link(node(0, 20, 13), node(5, 21, 13), u8::MAX));
    links.push(zero_link(node(5, 21, 13), node(0, 20, 13), u8::MAX));
    // A tunnel link that only joins physically after the authored transit delay.
    links.push(timed_link(node(0, 12, 27), node(6, 12, 28), tunnel_ticks));
    let sections: Vec<_> = if broken_gate {
        vec![
            SurfaceSection {
                surface: SurfaceId(1),
                first: CellCoord { x: 12, y: 11 },
                last: CellCoord { x: 15, y: 13 },
                enabled: true,
            },
            SurfaceSection {
                surface: SurfaceId(1),
                first: CellCoord { x: 16, y: 11 },
                last: CellCoord { x: 16, y: 13 },
                enabled: false,
            },
            SurfaceSection {
                surface: SurfaceId(1),
                first: CellCoord { x: 17, y: 11 },
                last: CellCoord { x: 18, y: 13 },
                enabled: true,
            },
        ]
    } else {
        vec![SurfaceSection {
            surface: SurfaceId(1),
            first: CellCoord { x: 12, y: 11 },
            last: CellCoord { x: 18, y: 13 },
            enabled: true,
        }]
    };
    Arc::new(
        StaticMap::from_cells(cells)
            .unwrap()
            .with_topology(extra, links)
            .unwrap()
            .with_sections(sections, Vec::new())
            .unwrap(),
    )
}

fn flat_map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn detour_map(wall: bool) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..11).map(move |x| {
                        let height = if wall && x == 4 && (1..=5).contains(&y) {
                            4
                        } else {
                            0
                        };
                        (CellCoord { x, y }, terrain(height))
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

struct Scene {
    sim: Sim,
    target: TemplateId,
    dummy: EntityId,
    areas: Vec<SearchAreaDef>,
    map: Arc<StaticMap>,
    symbols: engine_schema::Symbols,
}

impl Scene {
    fn area_index(&self, name: &str) -> usize {
        self.symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::SearchArea && symbol.name == name)
            .map(|symbol| symbol.id as usize)
            .expect("search area symbol")
    }

    fn area(&self, name: &str) -> SearchAreaDef {
        self.areas[self.area_index(name)]
    }

    fn set_radius(&mut self, name: &str, radius: i64) {
        let index = self.area_index(name);
        self.areas[index].radius = radius;
    }

    fn spawn(&mut self, template: TemplateId, cell: CellCoord, surface: u16) -> EntityId {
        spawn_on(&mut self.sim, template, cell, surface)
    }

    fn target_at(&mut self, cell: CellCoord, surface: u16) -> EntityId {
        let template = self.target;
        self.spawn(template, cell, surface)
    }

    fn pose(&self, surface: u16, cell: CellCoord) -> SpatialPose {
        pose_on(&self.map, surface, cell)
    }

    fn query(
        &self,
        area: &str,
        surface: u16,
        cell: CellCoord,
        target_surface: Option<SurfaceTarget>,
    ) -> Result<Vec<EntityId>, ()> {
        self.query_with_budget(
            area,
            surface,
            cell,
            target_surface,
            crate::MAX_FRAME_AREA_WORK,
        )
        .1
    }

    fn query_with_budget(
        &self,
        area: &str,
        surface: u16,
        cell: CellCoord,
        target_surface: Option<SurfaceTarget>,
        mut budget: usize,
    ) -> (usize, Result<Vec<EntityId>, ()>) {
        let origin = self.sim.registry.get(self.dummy).unwrap();
        let pose = self.pose(surface, cell);
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(origin),
            source: None,
            caster_house: None,
            target: None,
            target_cell: Some(cell),
            target_surface,
            depth: 0,
            sequence_parent: None,
        };
        let target_area = self.area(area);
        let result = self
            .sim
            .search_area_targets_at_filtered(
                origin,
                pose,
                event,
                target_area,
                &mut budget,
                |target, _| Ok(target != origin),
            )
            .map(|handles| {
                let mut ids: Vec<_> = handles
                    .into_iter()
                    .map(|handle| self.sim.registry.id(handle).unwrap())
                    .collect();
                ids.sort_unstable();
                ids
            });
        (budget, result)
    }
}

pub(super) fn pose_on(map: &StaticMap, surface: u16, cell: CellCoord) -> SpatialPose {
    let node = SurfaceNode {
        surface: SurfaceId(surface),
        cell,
    };
    let terrain = map.surface_cell(node).unwrap();
    SpatialPose {
        position: Position::at_cell_center(cell),
        z: engine_math::terrain_level_z(terrain.height),
        layer: Layer::Ground,
        surface_id: surface,
    }
}

pub(super) fn spawn_on(
    sim: &mut Sim,
    template: TemplateId,
    cell: CellCoord,
    surface: u16,
) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    let position = Position::at_cell_center(cell);
    let command = if surface == 0 {
        Command::Spawn {
            template,
            house: HouseId(0),
            position,
        }
    } else {
        Command::SpawnOnSurface {
            template,
            house: HouseId(0),
            position,
            surface_id: surface,
        }
    };
    sim.step(&[command]).unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn scene(areas: &str, extra: &str, map: Arc<StaticMap>) -> Scene {
    let ini = format!(
        "[Entity:Caster]\nVitality.MaxHP=100\n[Entity:Target]\nVitality.MaxHP=100\n{extra}{areas}"
    );
    let compiled = compile_ini("b4-area.ini", &ini).unwrap();
    let symbols = compiled.symbols;
    let target = symbols.template("Target").unwrap();
    let caster = symbols.template("Caster").unwrap();
    let areas = compiled.rules.search_areas.clone();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    let dummy = spawn_on(&mut sim, caster, CellCoord { x: 0, y: 0 }, 0);
    Scene {
        sim,
        target,
        dummy,
        areas,
        map,
        symbols,
    }
}

const CONTACT_2: &str =
    "[SearchArea:Contact]\nRadius=2\nSurfaceSource=Contact\nMaxTargets=64\nSampleFootprints=yes\n";

fn contact_scene(map: Arc<StaticMap>) -> Scene {
    scene(CONTACT_2, "", map)
}

#[test]
fn fixed_layer_cylinder_and_sphere_cannot_isolate_seam_like_contact_source() {
    let areas = "\
[SearchArea:Contact]\nRadius=2.5\nSurfaceSource=Contact\nMaxTargets=64\nSampleFootprints=yes\n\
[SearchArea:FixedDeck]\nRadius=2.5\nLayer=Ground\nSurfaceId=1\nMaxTargets=64\nSampleFootprints=yes\n\
[SearchArea:FixedBase]\nRadius=2.5\nLayer=Ground\nSurfaceId=0\nMaxTargets=64\nSampleFootprints=yes\n\
[SearchArea:Cylinder]\nRadius=2.5\nShape=Cylinder\nLayer=Ground\nMaxTargets=64\nSampleFootprints=yes\n\
[SearchArea:Sphere]\nRadius=2.5\nShape=Sphere\nLayer=Ground\nMaxTargets=64\nSampleFootprints=yes\n";
    let mut scene = scene(areas, "", crossings_map(false, 30));
    let deck = scene.target_at(CellCoord { x: 17, y: 12 }, 1);
    let shore = scene.target_at(CellCoord { x: 19, y: 12 }, 0);
    let under = scene.target_at(CellCoord { x: 18, y: 12 }, 0);
    let parallel = scene.target_at(CellCoord { x: 17, y: 12 }, 2);
    let origin = CellCoord { x: 18, y: 12 };

    let fixed_deck = scene.query("FixedDeck", 1, origin, None).unwrap();
    assert!(fixed_deck.contains(&deck));
    assert!(!fixed_deck.contains(&shore), "fixed deck misses the seam");
    let fixed_base = scene.query("FixedBase", 1, origin, None).unwrap();
    assert!(
        fixed_base.contains(&under),
        "base surface leaks under the deck"
    );
    assert!(!fixed_base.contains(&deck));
    let cylinder = scene.query("Cylinder", 1, origin, None).unwrap();
    assert!(
        cylinder.contains(&under),
        "cylinder ignores vertical layering"
    );
    let sphere = scene.query("Sphere", 1, origin, None).unwrap();
    assert!(
        sphere.contains(&parallel),
        "a sphere includes a same-height disconnected bridge"
    );

    let contact = scene.query("Contact", 1, origin, None).unwrap();
    assert!(contact.contains(&deck));
    assert!(
        contact.contains(&shore),
        "deck blast reaches connected shore"
    );
    assert!(!contact.contains(&under), "underbridge target is isolated");
    assert!(!contact.contains(&parallel), "parallel bridge is isolated");
    let reverse = scene
        .query("Contact", 0, CellCoord { x: 19, y: 12 }, None)
        .unwrap();
    assert!(
        reverse.contains(&deck),
        "shore blast reaches connected deck"
    );
    assert!(
        !reverse.contains(&under),
        "shore blast stays off lower underpass"
    );
    assert!(
        !reverse.contains(&parallel),
        "parallel bridge remains isolated"
    );
}

#[test]
fn contact_domain_requires_enabled_equal_adjacent_zero_delay_connections() {
    let mut broken = contact_scene(crossings_map(true, 30));
    let origin = CellCoord { x: 18, y: 12 };
    let far = broken.target_at(CellCoord { x: 14, y: 12 }, 1);
    let shore = broken.target_at(CellCoord { x: 19, y: 12 }, 0);
    broken.set_radius("Contact", 6_i64 << 32);
    let hits = broken.query("Contact", 1, origin, None).unwrap();
    assert!(hits.contains(&shore));
    assert!(
        !hits.contains(&far),
        "disabled gate section blocks continuity"
    );

    let mut open = contact_scene(crossings_map(false, 30));
    let far = open.target_at(CellCoord { x: 14, y: 12 }, 1);
    open.set_radius("Contact", 6_i64 << 32);
    assert!(
        open.query("Contact", 1, origin, None)
            .unwrap()
            .contains(&far)
    );

    let mut open = contact_scene(crossings_map(false, 30));
    let far = open.target_at(CellCoord { x: 14, y: 12 }, 1);
    let blocker = open.target_at(CellCoord { x: 16, y: 12 }, 1);
    open.set_radius("Contact", 6_i64 << 32);
    let hits = open.query("Contact", 1, origin, None).unwrap();
    assert!(hits.contains(&far), "standing occupant never cuts the face");
    assert!(hits.contains(&blocker));

    let mut timed = contact_scene(crossings_map(false, 30));
    let tunnel = timed.target_at(CellCoord { x: 12, y: 28 }, 6);
    let hits = timed
        .query("Contact", 0, CellCoord { x: 12, y: 27 }, None)
        .unwrap();
    assert!(
        !hits.contains(&tunnel),
        "nonzero link delay isolates tunnel"
    );

    let mut immediate = contact_scene(crossings_map(false, 0));
    let tunnel = immediate.target_at(CellCoord { x: 12, y: 28 }, 6);
    let hits = immediate
        .query("Contact", 0, CellCoord { x: 12, y: 27 }, None)
        .unwrap();
    assert!(hits.contains(&tunnel));

    let mut one_way = contact_scene(crossings_map(false, 30));
    let shore = one_way.target_at(CellCoord { x: 19, y: 12 }, 0);
    let hits = one_way
        .query("Contact", 3, CellCoord { x: 20, y: 12 }, None)
        .unwrap();
    assert!(
        hits.contains(&shore),
        "a one-way movement link stays physically continuous backwards"
    );

    let mut step = contact_scene(crossings_map(false, 30));
    let raised = step.target_at(CellCoord { x: 21, y: 13 }, 5);
    let hits = step
        .query("Contact", 0, CellCoord { x: 20, y: 13 }, None)
        .unwrap();
    assert!(!hits.contains(&raised), "one-level mismatch is not a seam");

    let mut under = contact_scene(crossings_map(false, 30));
    let lower = under.target_at(CellCoord { x: 18, y: 12 }, 0);
    let hits = under.query("Contact", 1, origin, None).unwrap();
    assert!(!hits.contains(&lower));
    let hits = under
        .query("Contact", 0, CellCoord { x: 19, y: 12 }, None)
        .unwrap();
    assert!(!hits.contains(&lower), "adjacent underbridge cell is lower");
}

#[test]
fn local_domain_excludes_detour_outside_radius_and_remains_occupant_independent() {
    let mut walled = contact_scene(detour_map(true));
    let target = walled.target_at(CellCoord { x: 5, y: 3 }, 0);
    let hits = walled
        .query("Contact", 0, CellCoord { x: 3, y: 3 }, None)
        .unwrap();
    assert!(
        !hits.contains(&target),
        "distant route around the wall lies outside the clipped local area"
    );
    let mut unwalled = contact_scene(detour_map(false));
    let target = unwalled.target_at(CellCoord { x: 5, y: 3 }, 0);
    let hits = unwalled
        .query("Contact", 0, CellCoord { x: 3, y: 3 }, None)
        .unwrap();
    assert!(hits.contains(&target));
}

#[test]
fn contact_area_filters_before_max_targets_and_samples_footprint_once() {
    let area = "[SearchArea:NearestOne]\nRadius=2\nSurfaceSource=Contact\nMaxTargets=1\nSampleFootprints=yes\n";
    let mut nearest_scene = scene(
        area,
        "[Entity:Building]\nVitality.MaxHP=200\nFootprint=Rect(3,1)\n",
        crossings_map(false, 30),
    );
    let lower = nearest_scene.target_at(CellCoord { x: 18, y: 12 }, 0);
    let shore = nearest_scene.target_at(CellCoord { x: 19, y: 12 }, 0);
    let hits = nearest_scene
        .query("NearestOne", 1, CellCoord { x: 18, y: 12 }, None)
        .unwrap();
    assert_eq!(
        hits,
        vec![shore],
        "illegal closer face never takes the limit"
    );
    assert!(!hits.contains(&lower));

    let mut footprint_scene = scene(
        CONTACT_2,
        "[Entity:Building]\nVitality.MaxHP=200\nFootprint=Rect(3,1)\n",
        flat_map(32, 32),
    );
    let building = footprint_scene.spawn(
        footprint_scene.symbols.template("Building").unwrap(),
        CellCoord { x: 16, y: 16 },
        0,
    );
    let hits = footprint_scene
        .query("Contact", 0, CellCoord { x: 19, y: 16 }, None)
        .unwrap();
    assert_eq!(hits.iter().filter(|&&id| id == building).count(), 1);
}

#[test]
fn contact_area_budget_and_radius_are_bounded() {
    let mut flat = contact_scene(flat_map(128, 128));
    let far = flat.target_at(CellCoord { x: 102, y: 64 }, 0);
    let (left, result) =
        flat.query_with_budget("Contact", 0, CellCoord { x: 100, y: 64 }, None, 512);
    assert!(result.unwrap().contains(&far));
    assert!(left > 0, "a local radius query does not walk the whole map");

    let before = flat.sim.state_hash();
    let (_, result) = flat.query_with_budget("Contact", 0, CellCoord { x: 100, y: 64 }, None, 0);
    assert!(result.is_err());
    let (_, result) = flat.query_with_budget("Contact", 0, CellCoord { x: 100, y: 64 }, None, 8);
    assert!(result.is_err());
    assert_eq!(flat.sim.state_hash(), before);

    flat.set_radius("Contact", 64_i64 << 32);
    let (_, result) = flat.query_with_budget("Contact", 0, CellCoord { x: 64, y: 64 }, None, 256);
    assert!(result.is_err(), "large radii are still budget-limited");
}

#[test]
fn contact_ground_area_skips_air_targets_while_fixed_air_area_keeps_them() {
    let areas = "\
[SearchArea:Contact]\nRadius=2\nSurfaceSource=Contact\nMaxTargets=64\nSampleFootprints=yes\n\
[SearchArea:AirFixed]\nRadius=2\nLayer=Air\nMaxTargets=64\n";
    let mut scene = scene(areas, "", crossings_map(false, 30));
    let ground = scene.target_at(CellCoord { x: 18, y: 12 }, 1);
    let air = scene.target_at(CellCoord { x: 18, y: 12 }, 0);
    let handle = scene.sim.registry.get(air).unwrap();
    let mut pose = scene.sim.spatial_pose_slot(handle).unwrap();
    pose.layer = Layer::Air;
    pose.surface_id = 0;
    pose.z = engine_math::terrain_level_z(8);
    scene.sim.commit_spatial_pose(handle, pose);

    let hits = scene
        .query("Contact", 0, CellCoord { x: 19, y: 12 }, None)
        .unwrap();
    assert!(hits.contains(&ground));
    assert!(
        !hits.contains(&air),
        "contact ground blast ignores air target"
    );

    let hits = scene
        .query("AirFixed", 0, CellCoord { x: 19, y: 12 }, None)
        .unwrap();
    assert!(
        hits.contains(&air),
        "fixed air area is not rewritten globally"
    );
    assert!(!hits.contains(&ground));
}

#[test]
fn target_surface_snapshot_centers_area_after_target_moves() {
    let mut scene = contact_scene(crossings_map(false, 30));
    let under = scene.target_at(CellCoord { x: 18, y: 12 }, 0);
    let shore = scene.target_at(CellCoord { x: 19, y: 12 }, 0);
    let moved = scene.target_at(CellCoord { x: 10, y: 2 }, 0);
    let snapshot = SurfaceTarget {
        node: node(1, 18, 12),
        position: Position::at_cell_center(CellCoord { x: 18, y: 12 }),
    };
    let hits = scene
        .query("Contact", 1, CellCoord { x: 18, y: 12 }, Some(snapshot))
        .unwrap();
    assert!(hits.contains(&shore));
    assert!(!hits.contains(&under));
    assert!(!hits.contains(&moved));
}
