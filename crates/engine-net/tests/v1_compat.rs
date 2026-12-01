use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_net::{Replay, ReplayError};
use engine_schema::compile_ini;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Arc;

const INI: &str = "[Counter:C]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Drone]\n";

#[test]
fn historical_v1_same_frame_slot_reuse() {
    let compiled = compile_ini("v1-mini.ini", INI).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );

    // This v1 fixture despawns, reuses the slot, and increments the replacement
    // counter in the same frame. The reference is resolved at command commit.
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/v1-mini.replay");
    let mut replay = Replay::read_file(source).unwrap();
    assert!(replay.frame_commands_mut(0).is_none());
    assert_eq!(
        replay
            .verify_on_map(compiled.rules.clone(), Arc::clone(&map))
            .unwrap()
            .len(),
        2
    );

    let mut bytes = fs::read(source).unwrap();
    let first_delta = &mut bytes[121..129];
    assert_eq!(first_delta, &2i64.to_le_bytes());
    first_delta.copy_from_slice(&3i64.to_le_bytes());
    let path = std::env::temp_dir().join(format!("vera-v1-mutation-{}.replay", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    file.write_all(&bytes).unwrap();
    drop(file);
    let edited = Replay::read_file(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(matches!(
        edited.verify_on_map(compiled.rules, map),
        Err(ReplayError::Diverged { frame: 1, .. })
    ));
}
