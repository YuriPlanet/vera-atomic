// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{SubCellSlots, compile_ini};

#[test]
fn entity_controls_subcells_even_without_a_controller() {
    let input = "[Locomotor:Default]\nMode=Ground\n\
                 [Locomotor:Shared]\nMode=Ground\n\
                 [Entity:Inherited]\nLocomotor=Shared\n\
                 [Entity:One]\nLocomotor=Shared\nSubCellSlots=1\n\
                 [Entity:Three]\nLocomotor=Shared\nSubCellSlots=3\n\
                 [Entity:Five]\nSubCellSlots=5\n";
    let compiled = compile_ini("subcell.ini", input).unwrap();
    let entity =
        |name| &compiled.rules.entities[compiled.symbols.template(name).unwrap().0 as usize];
    assert_eq!(entity("Inherited").sub_cell_slots, SubCellSlots::One);
    assert_eq!(entity("One").sub_cell_slots, SubCellSlots::One);
    assert_eq!(entity("Three").sub_cell_slots, SubCellSlots::Three);
    assert_eq!(entity("Five").sub_cell_slots, SubCellSlots::Five);
    assert_eq!(&compiled.rules.to_bytes()[..4], &[0x56, 0x41, 0, 45]);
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
fn explicit_default_is_canonical_and_conflicts_fail() {
    let base = "[Locomotor:Drive]\nMode=Ground\n[Entity:Unit]\nLocomotor=Drive\n";
    let entity = format!("{base}SubCellSlots=1\n");
    let loco = "[Locomotor:Drive]\nMode=Ground\nSubCellSlots=3\n[Entity:Unit]\nLocomotor=Drive\n";
    let base = compile_ini("base.ini", base).unwrap().rules.fingerprint();
    assert_eq!(
        base,
        compile_ini("entity", &entity).unwrap().rules.fingerprint()
    );
    assert!(compile_ini("old", loco).is_err());
    for conflict in [
        "Footprint=Rect(2,1)",
        "Footprint=Rect(1,1)\nBlueprint=yes",
        "Locomotor=Turn",
    ] {
        let text = format!(
            "[Locomotor:Turn]\nMode=Ground\nCornerArc=CellArc\n[Entity:E]\nSubCellSlots=3\n{conflict}"
        );
        assert!(compile_ini("conflict", &text).is_err());
    }
}

#[test]
fn mounted_override_cannot_switch_shared_units_to_whole_cell_turns() {
    let ini = "[Locomotor:Drive]\nMode=Ground\nCornerArc=CellArc\n[Status:S]\nOverrideLocomotor=Drive\n[Entity:E]\nStatuses=S\nSubCellSlots=3";
    assert!(
        compile_ini("mounted", ini)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("shared SubCellSlots"))
    );
    compile_ini("mounted", &ini.replace("Slots=3", "Slots=1")).unwrap();
}
