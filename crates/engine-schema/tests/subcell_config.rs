// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{SubCellSlots, compile_ini};

#[test]
fn entity_overrides_and_locomotor_defaults_are_preserved() {
    let input = "[Locomotor:Default]\nMode=GroundTrack\n\
                 [Locomotor:Shared]\nMode=GroundTrack\nSubCellSlots=5\n\
                 [Entity:Inherited]\nLocomotor=Shared\n\
                 [Entity:One]\nLocomotor=Shared\nSubCellSlots=1\n\
                 [Entity:Three]\nLocomotor=Shared\nSubCellSlots=3\n\
                 [Entity:Five]\nSubCellSlots=5\n";
    let compiled = compile_ini("subcell.ini", input).unwrap();
    let entity =
        |name| &compiled.rules.entities[compiled.symbols.template(name).unwrap().0 as usize];
    assert_eq!(entity("Inherited").sub_cell_slots, None);
    assert_eq!(entity("One").sub_cell_slots, Some(SubCellSlots::One));
    assert_eq!(entity("Three").sub_cell_slots, Some(SubCellSlots::Three));
    assert_eq!(entity("Five").sub_cell_slots, Some(SubCellSlots::Five));
    assert!(
        compiled
            .rules
            .locomotors
            .iter()
            .any(|l| l.sub_cell_slots == SubCellSlots::One)
    );
    assert!(
        compiled
            .rules
            .locomotors
            .iter()
            .any(|l| l.sub_cell_slots == SubCellSlots::Five)
    );
    assert_eq!(&compiled.rules.to_bytes()[..4], &[0x56, 0x41, 0, 33]);
}

#[test]
fn invalid_values_are_rejected_at_both_ini_entry_points() {
    for section in ["Entity:Unit", "Locomotor:Drive"] {
        for value in ["0", "2", "4", "6", "-1", "0.5", "no", ""] {
            let input = format!("[{section}]\nSubCellSlots={value}\n");
            let errors = compile_ini("subcell-invalid.ini", &input).unwrap_err();
            assert!(
                errors
                    .iter()
                    .any(|e| e.source == "subcell-invalid.ini" && e.line == 2),
                "{section}={value}: {errors:?}"
            );
        }
    }
}

#[test]
fn authored_override_and_locomotor_values_change_rule_fingerprint() {
    let base = "[Locomotor:Drive]\nMode=GroundTrack\n[Entity:Unit]\nLocomotor=Drive\n";
    let entity = format!("{base}SubCellSlots=1\n");
    let loco =
        "[Locomotor:Drive]\nMode=GroundTrack\nSubCellSlots=3\n[Entity:Unit]\nLocomotor=Drive\n";
    let base = compile_ini("base.ini", base).unwrap().rules.fingerprint();
    assert_ne!(
        base,
        compile_ini("entity.ini", &entity)
            .unwrap()
            .rules
            .fingerprint()
    );
    assert_ne!(
        base,
        compile_ini("loco.ini", loco).unwrap().rules.fingerprint()
    );
}
