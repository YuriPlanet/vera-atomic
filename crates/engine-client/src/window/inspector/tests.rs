// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    geometry::{self, CacheStats, StaticGeometry},
    terrain::TerrainIndex,
};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position};
use std::{collections::BTreeSet, io::Write};

#[test]
fn symbol_index_follows_new_source_locations_after_reload() {
    let old = engine_schema::compile_ini("before.ini", "[Status:Active]\n").unwrap();
    let next = engine_schema::compile_ini("after.ini", "\n[Status:Active]\n").unwrap();
    let mut inspector = Inspector::new(&old.symbols);
    assert_eq!(
        label(inspector.lookup(&old.symbols), RuleKind::Status, 0),
        "[Status:Active] before.ini:1"
    );
    inspector.update_symbols(&next.symbols);
    assert_eq!(
        label(inspector.lookup(&next.symbols), RuleKind::Status, 0),
        "[Status:Active] after.ini:2"
    );
}

#[test]
fn stripped_runtime_symbols_show_public_labels_without_false_source_locations() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

    let input = "[Entity:PublicScout]\n@PublicBinding=yes\nCounters=PrivateCounter\n\
[Counter:PrivateCounter]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n";
    let compiled = engine_schema::compile_ini("private.ini", input).unwrap();
    let entity = compiled.symbols.template("PublicScout").unwrap().0;
    let counter = compiled.symbols.counter("PrivateCounter").unwrap().0;
    let bytes = export_runtime_rules(&compiled, StripMode::Bindings).unwrap();
    let loaded = read_runtime_rules(&bytes).unwrap();
    let inspector = Inspector::new(&loaded.symbols);
    let symbols = inspector.lookup(&loaded.symbols);
    assert_eq!(
        label(symbols, RuleKind::Entity, entity),
        format!("Entity:PublicScout#{entity}")
    );
    assert_eq!(
        label(symbols, RuleKind::Counter, counter),
        format!("Counter#{counter}")
    );
    assert!(!name(symbols, RuleKind::Counter, counter).contains("PrivateCounter"));
}

#[test]
fn mounted_preset_private_symbols_are_hidden_from_inspector() {
    use engine_schema::vrules::{compile_preset_library, compile_with_preset_packs};

    let library = include_str!("../../../tests/fixtures/vrules-equivalence/library.ini");
    let rules = include_str!("../../../tests/fixtures/vrules-equivalence/rules.ini");
    let pack = compile_preset_library(&[IniLayer {
        name: "private.ini",
        text: library,
    }])
    .unwrap();
    let compiled = compile_with_preset_packs(
        &[pack],
        &[IniLayer {
            name: "mod.ini",
            text: rules,
        }],
    )
    .unwrap();
    let private = compiled
        .symbols
        .iter()
        .find(|symbol| symbol.private_to_preset_pack)
        .expect("private preset symbol");
    let inspector = Inspector::new(&compiled.symbols);
    let lookup = inspector.lookup(&compiled.symbols);
    let expected = format!("{:?}#{}", private.kind, private.id);
    assert_eq!(name(lookup, private.kind, private.id), expected);
    assert_eq!(label(lookup, private.kind, private.id), expected);

    let dynamic = "[Preset:MakeTag]\nArguments=Name\nRequired=Name\nTemplates=HiddenTemplate\n\
[PresetSection:HiddenTemplate]\nKind=Tag\nName=${Name}\nEnsure=yes\n";
    let pack = compile_preset_library(&[IniLayer {
        name: "private.ini",
        text: dynamic,
    }])
    .unwrap();
    let compiled = compile_with_preset_packs(
        &[pack],
        &[IniLayer {
            name: "mod.ini",
            text: "[Entity:Owner]\n@Preset=MakeTag(Name=ChosenByAuthor)\n",
        }],
    )
    .unwrap();
    let private = compiled
        .symbols
        .iter()
        .find(|symbol| symbol.name == "ChosenByAuthor")
        .unwrap();
    assert!(private.private_to_preset_pack);
    let inspector = Inspector::new(&compiled.symbols);
    let lookup = inspector.lookup(&compiled.symbols);
    let expected = format!("Tag#{}", private.id);
    assert_eq!(name(lookup, private.kind, private.id), expected);
    assert_eq!(label(lookup, private.kind, private.id), expected);
}

#[test]
fn inspector_resolves_live_values_and_a_real_shield_order() {
    let combat_ini = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/combat.ini"
    ));
    let mut shield_sections = combat_ini
        .lines()
        .enumerate()
        .filter(|(_, line)| line.trim() == "[Event:ShieldAbsorb]");
    let shield_line = shield_sections.next().expect("ShieldAbsorb section").0 + 1;
    assert!(
        shield_sections.next().is_none(),
        "ShieldAbsorb section must be unique"
    );
    let expected_source = format!("[Event:ShieldAbsorb] combat.ini:{shield_line} ");
    let compiled = compile_layers(&[
        IniLayer {
            name: "combat.ini",
            text: combat_ini,
        },
        IniLayer {
            name: "inspector.ini",
            text: "[Entity:Defender]\nStatuses=Slow\n[Status:Slow]\nModifiers=MoveSpeed(75%)\n",
        },
    ])
    .unwrap();
    let defender = compiled.symbols.template("Defender").unwrap();
    let shield = compiled.symbols.counter("Shield").unwrap().0;
    let map = StaticMap::from_cells(
        (-4..=4)
            .flat_map(|x| {
                (-4..=4).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            blocked: false,
                            height: 0,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            alliance: 0,
            side: 0,
        }],
        Vec::new(),
    )
    .unwrap();
    host.set_inspection_enabled(true);
    host.step(&[Command::Spawn {
        template: defender,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = Handle(host.sim().entities().next().unwrap().to_wire());
    let view = host.inspect_entity(entity).unwrap();
    assert_eq!(view.template, defender.0);
    assert!(view.counters.contains(&(shield, 0)));
    let mut inspector = Inspector::new(host.symbols());
    assert_eq!(
        label(
            inspector.lookup(host.symbols()),
            RuleKind::Status,
            view.statuses[0]
        ),
        "[Status:Slow] inspector.ini:3"
    );
    inspector.observe(&host);
    let order = inspector
        .history
        .iter()
        .find(|record| {
            matches!(
                record.event,
                Event::DamageStage {
                    order: 0,
                    before: 350,
                    after: 50,
                    absorbed: 300
                }
            )
        })
        .unwrap();
    assert_eq!(order.subject, Some(TraceSubject::Entity(entity)));
    assert!(inspector.history.iter().any(|record| {
        record.bucket == order.bucket
            && describe(inspector.lookup(host.symbols()), record).contains(&expected_source)
    }));

    let camera = Camera {
        center: [-360.0, 0.0],
        zoom: 1.0,
        size: [1160.0, 620.0],
    };
    let terrain = StaticGeometry::new(host.terrain(), &CacheStats::default());
    let index = TerrainIndex::new(host.terrain());
    let mut geometry = geometry::build(
        &camera,
        &index,
        &terrain,
        (&host.snapshot(), &[]),
        &BTreeSet::from([entity]),
        None,
        &[],
    );
    let before = geometry.vertices.len();
    inspector.append(&mut geometry, &camera, &host, Some(entity));
    assert!(geometry.vertices.len() > before);
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("inspector.ppm");
        let pixels =
            pollster::block_on(crate::gpu::render_offscreen(&camera, &terrain, &geometry)).unwrap();
        let mut file = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
        write!(file, "P6\n1160 620\n255\n").unwrap();
        for rgba in pixels.as_chunks::<4>().0 {
            file.write_all(&rgba[..3]).unwrap();
        }
        file.flush().unwrap();
    }
}
