// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, native::parse_native_map};

const MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,2,1\nLocalSize=0,0,2,1\n\
[IsoMapPack5]\n1=DwALABwBAAIA/////wAAABEAAA==\n";

#[test]
fn structures_keep_authored_fields_and_legacy_packed_coordinates() {
    let modern = format!(
        "{MAP}[Basic]\nNewINIFormat=4\n[Structures]\n\
         7=Neutral,CAOILD,128,4,81,96,None,1,0,1\n\
         2=Americans,GAPOWR,256,5,82,255,None\n"
    );
    let records = parse_native_map("modern", modern.as_bytes())
        .unwrap()
        .structures;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].key, "7");
    assert_eq!(records[0].owner, "Neutral");
    assert_eq!(records[0].type_id, "CAOILD");
    assert_eq!(records[0].health, 128);
    assert_eq!(records[0].cell, CellCoord { x: 4, y: 81 });
    assert_eq!(records[0].facing, 96);
    assert_eq!(records[1].key, "2");
    assert_eq!(records[1].facing, 255);

    let old = format!(
        "{MAP}[Basic]\nNewINIFormat=3\n[Structures]\n\
         0=Neutral,CAOILD,-1,10372,96,None,1,0,1\n"
    );
    let records = parse_native_map("legacy", old.as_bytes())
        .unwrap()
        .structures;
    assert_eq!(records[0].cell, CellCoord { x: 4, y: 81 });
    assert_eq!(records[0].health, -1);
    assert_eq!(records[0].facing, 96);
}

#[test]
fn malformed_structure_reports_its_source_and_key() {
    for row in [
        "Neutral,CAOILD,256,1,2",
        "Neutral,,256,1,2,3",
        "Neutral,CAOILD,bad,1,2,3",
        "Neutral,CAOILD,256,512,2,3",
        "Neutral,CAOILD,256,1,2,256",
    ] {
        let text = format!("{MAP}[Basic]\nNewINIFormat=4\n[Structures]\n42={row}\n");
        let error = parse_native_map("bad.map", text.as_bytes()).unwrap_err();
        assert_eq!(error.source, "bad.map");
        assert_eq!(error.section, "Structures");
        assert!(error.reason.contains("42"), "{error:?}");
    }
    let old = format!("{MAP}[Structures]\n1=Neutral,CAOILD,256,65536,0\n");
    assert!(parse_native_map("old", old.as_bytes()).is_err());
}
