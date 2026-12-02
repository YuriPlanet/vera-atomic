// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{ConditionOp, EffectOp, EventOp, compile_ini};

fn compile(text: &str) -> engine_schema::RuleCompilation {
    compile_ini("foundation.ini", text).expect("valid foundation rules")
}

#[test]
fn rectangle_footprint_expands_to_the_same_offsets_and_encoding() {
    let rectangle = compile("[Entity:Factory]\nFootprint=Rect(3,2)\n");
    let offsets = compile(
        "[Entity:Factory]\nFootprint=Offset(0,0),Offset(1,0),Offset(2,0),Offset(0,1),Offset(1,1),Offset(2,1)\n",
    );
    assert_eq!(
        rectangle.rules.entities[0].footprint,
        offsets.rules.entities[0].footprint
    );
    assert_eq!(rectangle.rules.to_bytes(), offsets.rules.to_bytes());
    for text in [
        "Rect(0,1)",
        "Rect(65,5)",
        "Rect(66,1)",
        "Rect(-1,1)",
        "Rect(2,2),Offset(1,1)",
    ] {
        assert!(
            compile_ini("bad.ini", &format!("[Entity:E]\nFootprint={text}\n")).is_err(),
            "{text}"
        );
    }
}

#[test]
fn burst_status_and_chance_compile_with_checked_parameters() {
    let compiled = compile(
        "[WeaponSlot:Gun]\nBurst=3\nBurstDelay=2\n\
         [Status:Timed]\nDuration=42\n\
         [Event:Expire]\nEvent=OnStatusExpired(Timed)\n\
         Condition=Cond_Chance(50%,123)\n\
         [Event:Fire]\nEvent=OnFire\n",
    );
    assert_eq!(
        (
            compiled.rules.weapon_slots[0].burst,
            compiled.rules.weapon_slots[0].burst_delay
        ),
        (3, 2)
    );
    assert_eq!(compiled.rules.statuses[0].duration, Some(42));
    assert!(matches!(
        compiled.rules.events[0].event,
        EventOp::StatusExpired(_)
    ));
    assert_eq!(
        compiled.rules.events[0].conditions,
        [ConditionOp::Chance {
            pct: 50_i64 << 32,
            salt: 123
        }]
    );
    assert_eq!(compiled.rules.events[1].event, EventOp::Fire);
    for text in [
        "[WeaponSlot:Gun]\nBurst=0\n",
        "[WeaponSlot:Gun]\nBurst=257\n",
        "[WeaponSlot:Gun]\nBurst=2\n",
        "[Status:S]\nDuration=0\n",
        "[Event:E]\nEvent=OnStatusExpired(Missing)\n",
        "[Condition:C]\nOp=Cond_Chance(100.01)\n",
        "[Condition:C]\nOp=Cond_Chance(-1)\n",
    ] {
        assert!(compile_ini("bad.ini", text).is_err(), "{text}");
    }
}

#[test]
fn elevation_entries_are_sorted_and_bounded() {
    let compiled = compile(
        "[ElevationModel]\nDamageByDelta=Delta(1,1.25),Delta(-1,0.75)\nRangeByDelta=Delta(1,2)\n",
    );
    assert_eq!(
        compiled.rules.elevation_model.damage_by_delta,
        [(-1, 3_i64 << 30), (1, 5_i64 << 30)]
    );
    assert_eq!(
        compiled.rules.elevation_model.range_by_delta,
        [(1, 2_i64 << 32)]
    );
    for text in [
        "[ElevationModel]\nRangeByDelta=Delta(1,1),Delta(1,2)\n",
        "[ElevationModel]\nDamageByDelta=Delta(1,-0.5)\n",
        "[ElevationModel]\nDamageByDelta=Delta(1025,1)\n",
        "[ElevationModel:Named]\n",
    ] {
        assert!(compile_ini("bad.ini", text).is_err(), "{text}");
    }
}

#[test]
fn tile_resource_compiles_sorted_cells_and_validates_transfer() {
    let compiled = compile(
        "[Counter:Ore]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
         [TileResource:Ore]\nCapacity=20\nInterval=5\nGrowth=1\nSpread=2\nCells=Cell(3,2,10),Cell(1,1,20)\n\
         [Event:Harvest]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Self,Ore,2,5)\n",
    );
    assert_eq!(
        compiled.rules.tile_resources[0].cells,
        [(1, 1, 20), (3, 2, 10)]
    );
    assert!(matches!(
        compiled.rules.events[0].effects[0],
        EffectOp::TransferTileCounter(_, _, _, 2, Some(5))
    ));
    for field in [
        "Capacity=0\nInterval=5",
        "Capacity=20\nInterval=0",
        "Capacity=20\nInterval=5\nGrowth=-1",
        "Capacity=20\nInterval=5\nCells=Cell(0,0,21)",
        "Capacity=20\nInterval=5\nCells=Cell(0,0,1),Cell(0,0,2)",
    ] {
        assert!(
            compile_ini("bad.ini", &format!("[TileResource:Ore]\n{field}\n")).is_err(),
            "{field}"
        );
    }
}

#[test]
fn prototype_only_spellings_are_rejected() {
    for text in [
        "[Entity:E]\nComponents=UiGrants\n",
        "[Event:E]\nEvent=OnEntityEnterArea\n",
        "[UiButton:B]\nOnClickEffect=Eff_DestroyEntity(Self)\n",
    ] {
        assert!(compile_ini("bad.ini", text).is_err(), "{text}");
    }
}
