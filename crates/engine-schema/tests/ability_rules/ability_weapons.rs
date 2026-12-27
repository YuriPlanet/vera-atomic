// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{AbilityId, ActorSelector, ConditionOp, FilterId, SearchAreaId, compile_ini};

#[test]
fn abilities_own_ordered_selection_burst_and_both_filters() {
    let ini = "[Tag:Allowed]\n[Filter:AreaFilter]\nAllowRelation=Enemy\n\
[Filter:AbilityFilter]\nRequireTags=Allowed\n\
[SearchArea:Range]\nRadius=5\nTargetFilter=AreaFilter\n\
[Entity:Unit]\nAbilities=Second,First\n\
[Ability:First]\nTriggerMode=Active,Auto\nSearchArea=Range\n\
SelectCondition=Cond_HasTag(Target,Allowed,true)\nStartCondition=Cond_Always\n\
TargetFilter=AbilityFilter\nBurst=3\nBurstDelay=2\n\
[Ability:Second]\nTriggerMode=Auto\nSearchArea=Range\n";
    let compiled = compile_ini("ability-weapons.ini", ini).unwrap();
    let first = compiled.symbols.ability("First").unwrap();
    let second = compiled.symbols.ability("Second").unwrap();
    assert_eq!(compiled.rules.entities[0].abilities, [second, first]);
    let ability = &compiled.rules.abilities[first.0 as usize];
    assert_eq!(ability.search_area, Some(SearchAreaId(0)));
    assert_eq!((ability.burst, ability.burst_delay), (3, 2));
    assert_eq!(ability.target_filter, Some(FilterId(0)));
    assert_eq!(
        compiled.rules.search_areas[0].target_filter,
        Some(FilterId(1))
    );
    assert!(matches!(
        ability.select_conditions.as_slice(),
        [ConditionOp::HasTag {
            actor: ActorSelector::Target,
            ..
        }]
    ));
    let other = &compiled.rules.abilities[second.0 as usize];
    assert_eq!((other.burst, other.burst_delay), (1, 0));
    assert_ne!(
        compiled.rules.fingerprint(),
        compile_ini("changed.ini", &ini.replace("BurstDelay=2", "BurstDelay=4"))
            .unwrap()
            .rules
            .fingerprint()
    );
}

#[test]
fn duplicate_mounts_and_legacy_weapon_fields_are_rejected() {
    for ini in [
        "[Ability:A]\n[Entity:E]\nAbilities=A,A\n",
        "[WeaponSlot:W]\n",
        "[Entity:E]\nWeapons.Slots=W\n",
        "[Ability:A]\nSearchArea=Missing\n",
        "[Ability:A]\nBurst=0\n",
        "[Ability:A]\nBurst=257\n",
        "[Ability:A]\nBurst=2\n",
    ] {
        assert!(compile_ini("invalid.ini", ini).is_err(), "{ini}");
    }
    let single = compile_ini("single.ini", "[Ability:A]\n[Entity:E]\nAbilities=A\n").unwrap();
    assert_eq!(single.rules.entities[0].abilities, [AbilityId(0)]);
}
