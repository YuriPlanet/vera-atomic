// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector, AreaLayer, AreaShape, AreaSort, AreaSurfaceSource, EffectId, EffectOp, FilterId,
    IniLayer, SearchAreaDef, SearchAreaId, TagId, compile_layers,
};

fn compile(text: &str) -> Result<engine_schema::Compilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "area.ini",
        text,
    }])
}

#[test]
fn area_shape_defaults_to_cylinder_and_encodes_explicit_square() {
    let default = compile("[SearchArea:A]\nRadius=2\n").unwrap();
    let cylinder = compile("[SearchArea:A]\nRadius=2\nShape=Cylinder\n").unwrap();
    let square = compile("[SearchArea:A]\nRadius=2\nShape=Square\n").unwrap();
    let grid =
        compile("[SearchArea:A]\nRadius=0\nShape=GridSquare\nSurfaceSource=Support\n").unwrap();
    assert_eq!(grid.rules.search_areas[0].shape, AreaShape::GridSquare);
    assert_eq!(
        grid.rules.search_areas[0].surface_source,
        AreaSurfaceSource::Support
    );
    assert_eq!(default.rules.search_areas[0].shape, AreaShape::Cylinder);
    assert_eq!(square.rules.search_areas[0].shape, AreaShape::Square);
    assert_eq!(default.rules.to_bytes(), cylinder.rules.to_bytes());
    assert_ne!(default.rules.to_bytes(), square.rules.to_bytes());
    assert!(compile("[SearchArea:A]\nRadius=2\nShape=Triangle\n").is_err());
}

#[test]
fn search_area_surface_source_selects_contact_and_excludes_fixed_surface_id() {
    let fixed = compile("[SearchArea:A]\nRadius=2\nSurfaceId=7\n").unwrap();
    let explicit = compile("[SearchArea:A]\nRadius=2\nSurfaceSource=Fixed\nSurfaceId=7\n").unwrap();
    let contact = compile("[SearchArea:A]\nRadius=2\nSurfaceSource=Contact\n").unwrap();
    assert_eq!(default_area_surface_source(), AreaSurfaceSource::Fixed);
    assert_eq!(
        fixed.rules.search_areas[0].surface_source,
        AreaSurfaceSource::Fixed
    );
    assert_eq!(fixed.rules.to_bytes(), explicit.rules.to_bytes());
    assert_eq!(
        contact.rules.search_areas[0].surface_source,
        AreaSurfaceSource::Contact
    );
    assert_eq!(contact.rules.search_areas[0].surface_id, None);
    assert_ne!(contact.rules.to_bytes(), fixed.rules.to_bytes());
    for field in [
        "SurfaceSource=Contact\nSurfaceId=0",
        "SurfaceSource=Contact\nLayer=Air",
        "SurfaceSource=Contact\nLayer=Subterranean",
        "SurfaceSource=Support\nSurfaceId=0",
        "SurfaceSource=Support\nLayer=Air",
        "SurfaceSource=Missing",
    ] {
        assert!(
            compile(&format!("[SearchArea:A]\nRadius=2\n{field}\n")).is_err(),
            "{field}"
        );
    }
    assert!(compile("[SearchArea:A]\nRadius=2\nSurfaceSource=Contact\nLayer=Ground\n").is_ok());
}

fn default_area_surface_source() -> AreaSurfaceSource {
    SearchAreaDef::default().surface_source
}

#[test]
fn search_area_compiles_all_fields_and_child_reference() {
    let compiled = compile(
        "[Tag:Eligible]\n[Filter:Hostile]\n[SearchArea:Area]\nRadius=2.5\nShape=Sphere\nSortMode=LowestHP\nMaxTargets=256\nLayer=Air\nSurfaceId=65535\nIndexTag=Eligible\nTargetFilter=Hostile\n[Effect:Child]\nOp=Eff_DestroyEntity(Self)\n[Effect:Root]\nOp=Eff_SearchArea(Self,Area,Child)\n[Ability:Gun]\nSearchArea=Area\n",
    ).unwrap();
    let area = SearchAreaDef {
        radius: 5_i64 << 31,
        shape: AreaShape::Sphere,
        sort_mode: AreaSort::LowestHp,
        max_targets: 256,
        layer: Some(AreaLayer::Air),
        surface_id: Some(65535),
        surface_source: AreaSurfaceSource::Fixed,
        sample: engine_schema::AreaSample::Auto,
        index_tag: Some(TagId(0)),
        target_filter: Some(FilterId(0)),
        priority_profile: None,
    };
    assert_eq!(compiled.rules.search_areas, vec![area]);
    assert_eq!(
        compiled.rules.abilities[0].search_area,
        Some(SearchAreaId(0))
    );
    assert_eq!(
        compiled.rules.effects[1].op,
        Some(EffectOp::SearchArea(
            ActorSelector::Self_,
            SearchAreaId(0),
            EffectId(0)
        ))
    );
}

#[test]
fn search_area_is_the_only_weapon_range_configuration() {
    let named = compile(
        "[SearchArea:Area]
Radius=2.5
[Ability:Gun]
SearchArea=Area
[Warhead:Blast]
",
    )
    .unwrap();
    assert_eq!(
        named.rules.search_areas[named.rules.abilities[0].search_area.unwrap().0 as usize],
        SearchAreaDef {
            radius: 5_i64 << 31,
            ..SearchAreaDef::default()
        }
    );
    assert!(
        compile(
            "[Ability:Gun]
Range=2.5
"
        )
        .is_err()
    );
    assert!(
        compile(
            "[Warhead:W]
[Ability:Gun]
AcquireWarhead=W
"
        )
        .is_err()
    );
}

#[test]
fn search_area_rejects_invalid_bounds_and_references() {
    for field in [
        "Radius=-0.1",
        "Radius=64.1",
        "Radius=1\nMaxTargets=0",
        "Radius=1\nMaxTargets=257",
        "Radius=1\nSurfaceId=65536",
        "Radius=1\nIndexTag=Missing",
        "Radius=1\nTargetFilter=Missing",
        "Radius=1\nRequireVisibleToCaster=yes",
    ] {
        assert!(
            compile(&format!("[SearchArea:A]\n{field}\n")).is_err(),
            "{field}"
        );
    }
    assert!(compile("[SearchArea:A]\n").is_err());
    assert!(compile("[Effect:A]\nOp=Eff_SearchArea(Self,Missing,A)\n").is_err());
    assert!(
        compile("[SearchArea:A]\nRadius=1\n[Effect:E]\nOp=Eff_SearchArea(Self,A,Missing)\n")
            .is_err()
    );
}

#[test]
fn search_area_child_edges_participate_in_composition_cycles() {
    let errors = compile("[SearchArea:A]\nRadius=1\n[Effect:One]\nOp=Eff_SearchArea(Self,A,Two)\n[Effect:Two]\nSequence=One\n").unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("Effect:One -> Effect:Two")
                && e.message.contains("Effect:Two -> Effect:One")),
        "{errors:?}"
    );
}

#[test]
fn unrelated_sections_do_not_renumber_area_or_effect_ids() {
    let base = "[SearchArea:A]\nRadius=64\nSortMode=DeterministicRandom\n[Effect:Leaf]\nOp=Eff_DestroyEntity(Self)\n[Effect:Root]\nOp=Eff_SearchArea(Target,A,Leaf)\n";
    let a = compile(base).unwrap();
    let b = compile(&format!("[Warhead:Earlier]\n{base}")).unwrap();
    assert_eq!(a.rules.search_areas, b.rules.search_areas);
    assert_eq!(a.rules.effects, b.rules.effects);
}

#[test]
fn destroy_entity_preserves_its_selector() {
    let compiled = compile("[Effect:Hit]\nOp=Eff_DestroyEntity(Target)\n").unwrap();
    assert_eq!(
        compiled.rules.effects[0].op,
        Some(EffectOp::DestroyEntity(ActorSelector::Target))
    );
    assert!(compile("[Effect:Hit]\nOp=Eff_DestroyEntity()\n").is_err());
}

#[test]
fn set_is_canonical_and_rejects_empty_conflicting_or_cyclic_definitions() {
    let rules = compile("[Effect:A]\nOp=Eff_DestroyEntity(Self)\n[Effect:B]\nOp=Eff_DestroyEntity(Self)\n[Effect:C]\nSet=B,A,B\n").unwrap().rules;
    assert_eq!(
        rules.effects[2].set,
        vec![EffectId(0), EffectId(1), EffectId(1)]
    );
    let a = "[Effect:A]\nOp=Eff_DestroyEntity(Self)\n[Effect:B]\nOp=Eff_DestroyEntity(Self)\n[Effect:C]\nSet=B,A,B\n[Event:First]\nEvent=OnSpawn()\nEffect=C\n";
    let b = "[Effect:A]\nOp=Eff_DestroyEntity(Self)\n[Effect:B]\nOp=Eff_DestroyEntity(Self)\n[Effect:C]\nSet=B,B,A\n[Event:Renamed]\nEvent=OnSpawn()\nEffect=C\n";
    let a = compile(a).unwrap();
    let b = compile(b).unwrap();
    assert_eq!(a.rules, b.rules);
    assert_eq!(a.rules.to_bytes(), b.rules.to_bytes());
    for definition in [
        "[Effect:A]\nSet=\n",
        "[Effect:A]\nSet=Missing\n",
        "[Effect:A]\nOp=Eff_DestroyEntity(Self)\nSet=A\n",
        "[Effect:A]\nSet=A\n",
        "[Effect:A]\nSet=B\n[Effect:B]\nSequence=A\n",
    ] {
        assert!(compile(definition).is_err(), "{definition}");
    }
}

#[test]
fn compatibility_preset_range_uses_the_same_weapon_normalization() {
    let compat = "[Preset:Ranged]\nArguments=Radius\nRequired=Radius\nType.Radius=Int\nTemplates=Ranged_Area,Ranged_Ability\nBindings=Ranged_Bind\n[PresetSection:Ranged_Area]\nKind=SearchArea\nName=${Entity}_GunArea\nRadius=${Radius}\n[PresetSection:Ranged_Ability]\nKind=Ability\nName=${Entity}_Gun\nTriggerMode=Auto\nSearchArea=${Entity}_GunArea\n[PresetBinding:Ranged_Bind]\nSelect=Self\nField=Abilities\nValue=${Entity}_Gun\n[PresetCompat:Ranged]\nPreset=Ranged\nMap.Radius=Gun.Range\n[Entity:Unit]\nGun.Range=2\n";
    let explicit = "[Entity:Unit]\nAbilities=Unit_Gun\n[SearchArea:Unit_GunArea]\nRadius=2\n[Ability:Unit_Gun]\nTriggerMode=Auto\nSearchArea=Unit_GunArea\n";
    assert_eq!(
        compile(compat).unwrap().rules,
        compile(explicit).unwrap().rules
    );
}
