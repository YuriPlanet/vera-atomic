// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    IniLayer, compile_ini,
    vrules::{
        compile_preset_library, compile_with_preset_packs, export_preset_pack, read_preset_pack,
    },
};
fn library(expr: &str) -> String {
    format!(
        "[Preset:Scale]\nHostKinds=Locomotor\nArguments=Amount\nType.Amount=Fixed\nPositional=Amount\nRequired=Amount\nBindings=G\n[PresetBinding:G]\nSelect=Self\nField=Gravity\nValue=Calc({expr})\n"
    )
}
const HOST: &str = "[Locomotor:L]\nMode=Ballistic\nSpeedPerTick=0.3125\n@Preset=Scale(1)\n";
#[test]
fn checked_math_survives_pack_and_avoids_decimal_roundtrip() {
    let lib = library("Div(Mul(8,${Amount}),Mul(65535,65535))");
    let input = HOST.replace("SpeedPerTick=0.3125", "SpeedPerTick=0.3125\nLifetime=65535");
    let compiled = compile_ini("x", &format!("{lib}{input}")).unwrap();
    let pack = compile_preset_library(&[IniLayer {
        name: "calc",
        text: &lib,
    }])
    .unwrap();
    let pack = read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap();
    assert_eq!(
        compiled.rules,
        compile_with_preset_packs(
            &[pack],
            &[IniLayer {
                name: "x",
                text: &input
            }]
        )
        .unwrap()
        .rules
    );
    assert_eq!(
        compiled.rules.locomotors[0]
            .vector_motion
            .as_ref()
            .unwrap()
            .gravity,
        8
    );
    for (expr, raw) in [
        ("Div(1,3)", 1431655765),
        ("Clamp(Max(Min(Sub(1,50%),1),Neg(2)),0,1)", 1 << 31),
        ("Trunc(Div(1536,100))", 15 << 32),
        (
            "Div(Trunc(Clamp(Div(Mul(Clamp(6,0,100),256),100),0,255)),256)",
            15 << 24,
        ),
    ] {
        let rules = compile_ini("x", &format!("{}{HOST}", library(expr)))
            .unwrap()
            .rules;
        assert_eq!(
            rules.locomotors[0].vector_motion.as_ref().unwrap().gravity,
            raw
        );
    }
}
#[test]
fn invalid_calculations_are_diagnostics() {
    for bad in [
        "Div(1,0)",
        "Mul(2147483647,2147483647)",
        "Clamp(1,2,0)",
        "Add(1)",
        "Trunc()",
        "Trunc(1,2)",
        "Rand(2)",
        "${Section}",
        "Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(Neg(1))))))))))))))))",
    ] {
        assert!(
            compile_ini("x", &format!("{}{HOST}", library(bad))).is_err(),
            "{bad}"
        );
    }
    let mut long = "1".to_owned();
    for _ in 0..7 {
        long = format!("Add({long},{long})");
    }
    assert!(compile_ini("x", &format!("{}{HOST}", library(&long))).is_err());
    assert!(
        compile_ini(
            "x",
            &format!(
                "{}{}",
                library("${Amount}"),
                HOST.replace("Scale(1)", "Scale(Add(1,2))")
            )
        )
        .is_err()
    );
}

#[test]
fn defaults_are_compared_as_the_destination_type_in_either_order() {
    for (kind, key, left, right) in [
        ("Ability", "ChargeTime", "2", "Calc(Add(1,1))"),
        ("Entity", "Vitality.MaxHP", "2", "Calc(Div(4,2))"),
        ("Locomotor", "Gravity", "0.5", "Calc(Div(1,2))"),
        (
            "Locomotor",
            "LaunchVelocity",
            "Vector3(0,0,1)",
            "Vector3(0,0,Calc(Add(0,1)))",
        ),
    ] {
        let lib = format!(
            "[Preset:A]\nHostKinds={kind}\nBindings=X\n[PresetBinding:X]\nSelect=Self\nField={key}\nValue={left}\n\
            [Preset:B]\nHostKinds={kind}\nBindings=Y\n[PresetBinding:Y]\nSelect=Self\nField={key}\nValue={right}\n"
        );
        let mode = if kind == "Locomotor" {
            "Mode=Ballistic\n"
        } else {
            ""
        };
        let native = format!("[{kind}:Host]\n{mode}{key}={left}\n");
        let expected = compile_ini("native", &native).unwrap();
        for order in ["A(),B()", "B(),A()"] {
            let text = format!("{lib}[{kind}:Host]\n{mode}@Preset={order}\n");
            assert_eq!(
                compile_ini("defaults", &text).unwrap().rules,
                expected.rules
            );
            let conflict = text.replace(right, "Calc(Add(2,1))");
            assert!(compile_ini("conflict", &conflict).is_err());
            assert_eq!(
                compile_ini("override", &format!("{conflict}{key}={left}\n"))
                    .unwrap()
                    .rules,
                expected.rules
            );
        }
    }
}

#[test]
fn calculated_negative_timing_is_rejected_at_the_same_boundary_as_a_literal() {
    for key in ["ChargeTime", "Cooldown"] {
        let lib = format!(
            "[Preset:Time]\nHostKinds=Ability\nBindings=T\n[PresetBinding:T]\nSelect=Self\nField={key}\nValue=Calc(Neg(1))\n"
        );
        let host = "[Ability:Host]\n@Preset=Time()\n";
        let pack = compile_preset_library(&[IniLayer {
            name: "pack",
            text: &lib,
        }])
        .unwrap();
        let pack = read_preset_pack(&export_preset_pack(&pack).unwrap()).unwrap();
        for result in [
            compile_ini("negative", &format!("[Ability:Host]\n{key}=-1\n")),
            compile_ini("calc", &format!("{lib}{host}")),
            compile_with_preset_packs(
                &[pack],
                &[IniLayer {
                    name: "x",
                    text: host,
                }],
            ),
        ] {
            assert!(
                result
                    .unwrap_err()
                    .iter()
                    .any(|d| d.message.contains(&format!("{key} cannot be negative")))
            );
        }
    }
}
