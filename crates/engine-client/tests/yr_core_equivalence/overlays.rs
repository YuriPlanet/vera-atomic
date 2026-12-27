// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) fn compile_scenario(extra: IniLayer<'static>) -> [Compilation; 3] {
    let from_source = || -> Compilation {
        let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
        let layers: Vec<_> = source.layers().chain([extra]).collect();
        compile_layers(&layers).unwrap()
    };
    let plain = from_source();
    let out = Exports::new();
    let file = out.export(
        "preset",
        &pack().join("yr-core/library.ini"),
        "yr-core.vrules",
        None,
    );
    let library = read_preset_pack(&fs::read(file).unwrap()).unwrap();
    let host = RuleSources::read(&pack().join("rules/rules.ini")).unwrap();
    let layers: Vec<_> = host.layers().chain([extra]).collect();
    let mounted = compile_with_preset_packs(&[library], &layers).unwrap();
    // Re-read and compile the original INI for the runtime export. Do not
    // recycle either of the two Compilation values being compared.
    let bytes = export_runtime_rules(&from_source(), StripMode::Bindings).unwrap();
    let direct = read_runtime_rules(&bytes).unwrap();
    for c in [&plain, &mounted] {
        assert_eq!(c.rules.fingerprint(), direct.rules.fingerprint());
        assert!(c.rules.to_bytes() == direct.rules.to_bytes());
        assert!(export_runtime_rules(c, StripMode::Bindings).unwrap() == bytes);
    }
    [plain, mounted, direct]
}
