// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::cell::RefCell;

struct Counted {
    data: Source,
    reads: RefCell<BTreeMap<String, usize>>,
}

impl ArchiveSource for Counted {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        *self
            .reads
            .borrow_mut()
            .entry(name.to_ascii_lowercase())
            .or_default() += 1;
        self.data.read(name, max)
    }
}

#[test]
fn grid_materials_share_one_bounded_read_and_skip_missing_parts() {
    let compiled = compile_ini(
        "rules",
        "[Entity:Tank]\n[Entity:Truck]\n[TileResource:Ore]\nCapacity=2\nInterval=1\n",
    )
    .unwrap();
    let config = VisualConfig::compile("visual", "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n[Layer:Tank:Turret]\nKind=SHP\nImage=missing.shp\nPalette=unit.pal\n[Visual:Truck]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n[ResourceVisual:Ore]\nImage=missing.shp\nPalette=unit.pal\nFrames=1\n", &compiled.rules, &compiled.symbols).unwrap();
    let source = Counted {
        data: Source(BTreeMap::from([
            ("unit.shp".into(), shp()),
            ("unit.pal".into(), vec![0; 768]),
        ])),
        reads: RefCell::new(BTreeMap::new()),
    };
    let tank = compiled.symbols.template("Tank").unwrap().0;
    let truck = compiled.symbols.template("Truck").unwrap().0;
    let mut assets =
        VisualAssets::load_allow_missing(&config, &source, AssetLimits::default()).unwrap();
    assert!(assets.has_template(tank) && assets.has_template(truck));
    assert!(!assets.has_layer(tank, 0));
    assert!(
        assets
            .resolve_layer(
                &config,
                &entity(tank, false),
                0,
                VisualPose::Idle { elapsed_frames: 0 }
            )
            .is_err()
    );
    assert!(assets.resolve_resource(&config, 0, 1, 2).unwrap().is_none());
    assert_eq!(
        *source.reads.borrow(),
        BTreeMap::from([
            ("missing.shp".into(), 1),
            ("unit.pal".into(), 1),
            ("unit.shp".into(), 1)
        ])
    );
    let limits = AssetLimits {
        max_source_bytes: shp().len() + 767,
        ..Default::default()
    };
    assert!(VisualAssets::load_allow_missing(&config, &source, limits).is_err());
    assert!(VisualAssets::load(&config, &source, AssetLimits::default()).is_err());
}

#[test]
fn shared_source_cache_still_enforces_each_dependency_limit() {
    let compiled = compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let config = VisualConfig::compile(
        "visual",
        "[Visual:Tank]\nKind=SHP\nImage=shared.dat\nPalette=shared.dat\n",
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let source = Counted {
        data: Source(BTreeMap::from([("shared.dat".into(), vec![0; 769])])),
        reads: RefCell::new(BTreeMap::new()),
    };
    assert!(VisualAssets::load_allow_missing(&config, &source, AssetLimits::default()).is_err());
    assert_eq!(
        *source.reads.borrow(),
        BTreeMap::from([("shared.dat".into(), 1)])
    );
}
