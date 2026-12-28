// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector as A, EffectOp as E, EventOp, IniLayer, TemplateId, compile_layers,
};

fn compile(text: &str) -> Result<engine_schema::RuleCompilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "topology.ini",
        text,
    }])
}

#[test]
fn typed_topology_fields_and_effects_are_preserved() {
    let input = "[Entity:Host]\nContainer.Capacity=256\nAttachment.Offset=Offset3(1.5,-2,0)\nFootprint=Offset(0,0),Offset(-1,2)\nBlueprint=yes\n[Event:Enter]\nEvent=OnEnterContainer\nEffect=Eff_EnterContainer(Self,Target),Eff_ExitContainer(Self),Eff_AttachEntity(Child,Source),Eff_DetachEntity(Child),Eff_PlaceBlueprint(Self),Eff_TransformEntity(Self,Host,Inherit=HealthRatio),Eff_RecordOwner(Self),Eff_TransferOwner(Target,OwnerHouse),Eff_RestoreOwner(Target)\n[Event:Exit]\nEvent=OnExitContainer\n";
    let c = compile(input).unwrap();
    let entity = &c.rules.entities[0];
    assert_eq!(entity.container_capacity, Some(256));
    assert_eq!(
        entity.attachment_offset,
        Some((3i64 << 31, -(2i64 << 32), 0))
    );
    assert_eq!(entity.footprint, [(0, 0), (-1, 2)]);
    assert!(entity.blueprint);
    assert_eq!(c.rules.events[0].event, EventOp::EnterContainer);
    assert_eq!(c.rules.events[1].event, EventOp::ExitContainer);
    assert_eq!(
        c.rules.events[0].effects,
        [
            E::EnterContainer(A::Self_, A::Target),
            E::ExitContainer(A::Self_, false),
            E::AttachEntity(A::Child, A::Source),
            E::DetachEntity(A::Child, false),
            E::PlaceBlueprint(A::Self_),
            E::TransformEntity(
                A::Self_,
                TemplateId(0),
                engine_schema::TransformInherit::LIFE_RATIO,
                (0, 0)
            ),
            E::RecordOwner(A::Self_),
            E::TransferOwner(A::Target, A::OwnerHouse),
            E::RestoreOwner(A::Target),
        ]
    );
    let default =
        compile("[Entity:Base]\n[Event:T]\nEvent=OnSpawn\nEffect=Eff_TransformEntity(Self,Base)\n")
            .unwrap();
    let entity = &default.rules.entities[0];
    assert_eq!(
        (
            entity.container_capacity,
            entity.attachment_offset,
            entity.blueprint
        ),
        (None, None, false)
    );
    assert!(entity.footprint.is_empty());
    assert_eq!(
        default.rules.events[0].effects,
        [E::TransformEntity(
            A::Self_,
            TemplateId(0),
            engine_schema::TransformInherit::NONE,
            (0, 0)
        )]
    );
    let queue = compile("[QueueManager:Factory]\nRallyOffset=Offset(-64,64)\n").unwrap();
    assert_eq!(queue.rules.queue_managers[0].rally_offset, Some((-64, 64)));
    assert_eq!(
        compile("[QueueManager:Factory]\n")
            .unwrap()
            .rules
            .queue_managers[0]
            .rally_offset,
        None
    );
}

#[test]
fn topology_configuration_rejects_invalid_boundaries() {
    for field in [
        "CargoSize=0",
        "CargoSize=257",
        "Container.SizeLimit=1",
        "Container.MaxDepth=3",
        "Container.Capacity=4\nContainer.MaxDepth=0",
        "Container.Capacity=4\nContainer.MaxDepth=4",
        "Container.Capacity=1\nContainer.PlatformFire=yes",
        "Container.Capacity=4\nContainer.SizeLimit=257",
        "ExitSurfaces=Sky",
        "Footprint.Adjacent=Sky",
        "Container.Capacity=0",
        "Container.Capacity=257",
        "Attachment.Offset=Offset3(65,0,0)",
        "Attachment.Offset=Offset3(0,-64.1,0)",
        "Attachment.Offset=Offset(0,0)",
        "Footprint=",
        "Footprint=Offset(1,0)",
        "Footprint=Offset(0,0),Offset(0,0)",
        "Footprint=Offset(0,0),Offset(65,0)",
        "Blueprint=yes",
    ] {
        assert!(
            compile(&format!("[Entity:E]\n{field}\n")).is_err(),
            "{field}"
        );
    }
    let points = (0..257)
        .map(|n| format!("Offset({},{})", n % 129 - 64, n / 129))
        .collect::<Vec<_>>()
        .join(",");
    assert!(compile(&format!("[Entity:E]\nFootprint={points}\n")).is_err());
    for field in ["RallyOffset=Offset(65,0)", "RallyOffset=Offset3(0,0,0)"] {
        assert!(
            compile(&format!("[QueueManager:Q]\n{field}\n")).is_err(),
            "{field}"
        );
    }
    for op in [
        "Eff_TransformEntity(Self,Missing)",
        "Eff_TransformEntity(Self,E,Inherit=Unknown)",
        "Eff_TransformEntity(Self,E,Inherit=HealthRatio,Inherit=HealthRatio)",
        "Eff_TransformEntity(Self,E,Offset=1)",
        "Eff_TransformEntity(Self,E,Offset=1,Inherit=HealthRatio)",
        "Eff_TransformEntity(Self,E,Offset=512,0)",
        "Eff_TransformEntity(Self,E,Offset=0,-512)",
        "Eff_TransformEntity(Self,E,Offset=1,1,Offset=2,2)",
        "Eff_EnterContainer(Self,Unknown)",
    ] {
        assert!(
            compile(&format!(
                "[Entity:E]\n[Event:T]\nEvent=OnSpawn\nEffect={op}\n"
            ))
            .is_err(),
            "{op}"
        );
    }
}

#[test]
fn transform_offset_is_order_independent_and_survives_rules_pack() {
    for options in [
        "Inherit=HealthRatio,Offset=-1,1",
        "Offset=-1,1,Inherit=HealthRatio",
    ] {
        let compiled = compile(&format!("[Entity:E]\n[Event:T]\nEvent=OnSpawn\nEffect=Eff_TransformEntity(Self,E,{options}),Eff_RecordOwner(Self)\n")).unwrap();
        let expected = E::TransformEntity(
            A::Self_,
            TemplateId(0),
            engine_schema::TransformInherit::LIFE_RATIO,
            (-1, 1),
        );
        assert_eq!(compiled.rules.events[0].effects[0], expected);
        let bytes = engine_schema::vrules::export_runtime_rules(
            &compiled,
            engine_schema::vrules::StripMode::All,
        )
        .unwrap();
        let decoded = engine_schema::vrules::read_runtime_rules(&bytes).unwrap();
        assert_eq!(decoded.rules.events[0].effects[0], expected);
        assert_eq!(decoded.rules.events[0].effects[1], E::RecordOwner(A::Self_));
    }
}

#[test]
fn both_exits_accept_only_an_explicit_blocked_stay_policy() {
    let body = "[Entity:Host]\n[Event:Drop]\nEvent=OnSpawn\nEffect=";
    for (name, effect) in [
        ("Eff_DetachEntity", E::DetachEntity(A::Self_, true)),
        ("Eff_ExitContainer", E::ExitContainer(A::Self_, true)),
    ] {
        let rules = compile(&format!("{body}{name}(Self,Blocked=Stay)"))
            .unwrap()
            .rules;
        assert_eq!(rules.events[0].effects, [effect]);
        for suffix in ["Stay", "Blocked=Ignore", "Blocked=Stay,Blocked=Stay"] {
            assert!(compile(&format!("{body}{name}(Self,{suffix})")).is_err());
        }
    }
}
