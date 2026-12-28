// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub(super) const SKIRMISH_UNITS_AND_BUILDINGS: &[&str] = &[
    "SQD",
    "DLPH",
    "DRON",
    "GACSPH",
    "CASLAB",
    "NACLON",
    "CAOS",
    "CLEG",
    "TELE",
    "CCOMAND",
    "CIVAN",
    "PTROOP",
    "SPY",
    "YAGNTC",
    "GAOREP",
    "GASPYSAT",
    "NAINDP",
    "NAIRON",
    "GAWEAT",
    "YAPPET",
    "NAMISL",
    "YURI",
    "YURIPR",
    "MIND",
    "YAPSYT",
    "CAAIRP",
    "CAOUTP",
    "SPYP",
    "PDPLANE",
    "NABNKR",
    "NATBNK",
    "ORCA",
    "BEAG",
    "BPLN",
    "Mig_Projectile",
    "Maverick_Projectile",
    "Maverick2_Projectile",
    "AMCV",
    "SMCV",
    "CMIN",
    "HARV",
    "E1",
    "E1_FormDeployed",
    "E2",
    "ENGINEER",
    "SENGINEER",
    "YENGINEER",
    "MTNK",
    "HTNK",
    "FV",
    "HTK",
    "GACNST",
    "NACNST",
    "GAPOWR",
    "NAPOWR",
    "GAREFN",
    "NAREFN",
    "GAPILE",
    "NAHAND",
    "GAWEAP",
    "NAWEAP",
    "GAAIRC",
    "AMRADR",
    "GADEPT",
    "NADEPT",
    "NATECH",
    "NANRCT",
    "NARADR",
    "GAPILL",
    "NALASR",
    "GAWALL",
    "NAWALL",
    "CAOILD",
    "CAHOSP",
    "CATHOSP",
    "CAMACH",
    "CAPOWR",
    "GATECH",
    "GAGAP",
    "NAPSIS",
    "NAPSYB",
    "NAPSIS_OnMap",
    "NAWALL_OnMap",
    "GAWALL_OnMap",
    "TESLA",
    "ATESLA",
    "PCV",
    "SMIN",
    "LTNK",
    "SLAV",
    "INIT",
    "YACNST",
    "YAPOWR",
    "YABRCK",
    "YAREFN",
    "YAWEAP",
    "YAGRND",
    "YATECH",
    "NASAM",
    "GTGCAN",
    "GAROBO",
    "ADOG",
    "GGI",
    "JUMPJET",
    "GHOST",
    "SNIPE",
    "TANY",
    "TNKD",
    "MGTK",
    "SREF",
    "BFRT",
    "SHAD",
    "ROBO",
    "GGI_FormDeployed",
    "NAFLAK",
    "DOG",
    "FLAKT",
    "SHK",
    "DESO",
    "DESO_FormDeployed",
    "BORIS",
    "APOC",
    "TTNK",
    "ZEP",
    "SCHP",
    "TERROR",
    "DTRUCK",
    "YADOG",
    "YDOG",
    "BRUTE",
    "VIRUS",
    "YTNK",
    "YAGGUN",
    "GAFWLL",
    "DISK",
    "YAYARD",
    "YHVR",
    "AEGIS",
    "DRED",
    "V3",
    "IVAN",
];

pub(super) fn check_pip_coverage(config: &super::VisualConfig, symbols: &engine_schema::Symbols) {
    let official = include_str!("../../../../../../docs/reference/garrison-buildings.csv");
    let sites = official
        .lines()
        .skip(1)
        .map(|row| row.split_once(',').unwrap().0)
        .chain(["CARUS03", "CAWA2A", "CAWA2B"]);
    let others = [
        "ASW", "BEAG", "BFRT", "CMIN", "FV", "HARV", "HORNET", "HTK", "LCRF", "MIND", "NABNKR",
        "NATBNK", "ORCA", "SAPC", "SHAD", "SLAV", "YAPOWR", "YAPSYT", "YHVR",
    ];
    let expected: std::collections::BTreeSet<_> = sites.chain(others).collect();
    let actual: std::collections::BTreeSet<_> = config
        .insignia
        .pips
        .keys()
        .map(|&id| {
            config.defs[id as usize]
                .as_ref()
                .unwrap()
                .template_name
                .as_str()
        })
        .collect();
    assert_eq!(actual, expected);
    let reactor = symbols.template("YAPOWR").unwrap().0;
    assert_eq!(config.insignia.pips[&reactor].slots, 5);
    for name in ["CARUS03", "CAWA2A", "CAWA2B"] {
        let id = symbols.template(name).unwrap().0;
        assert_eq!(config.insignia.pips[&id].slots, 10, "{name}");
    }
}
