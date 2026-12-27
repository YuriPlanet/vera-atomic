// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{AbilityCost, CostMode, CounterId, IniLayer, compile_layers};

fn compile(text: &str) -> Result<engine_schema::RuleCompilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "production.ini",
        text,
    }])
}

const BASE: &str = "[Counter:Money]\nScope=House\nMin=0\nMax=10000\nInitial=1000\n";

#[test]
fn production_fields_are_typed_and_preserve_offset_order() {
    let input = format!(
        "{BASE}\n[Ability:Build]\nCost=Money(100)\nCostMode=Prepay\nQueueManager=Factory\nProduceEntity=Tank\nChargeTime=12\n\n[Entity:Tank]\n\n[QueueManager:Factory]\nCapacity=256\nExitOffsets=Offset(1,0),Offset(0,-1)\n"
    );
    let compiled = compile(&input).unwrap();
    let ability = &compiled.rules.abilities[compiled.symbols.ability("Build").unwrap().0 as usize];
    assert_eq!(
        ability.costs().first().copied(),
        Some(AbilityCost {
            counter: CounterId(0),
            amount: 100
        })
    );
    assert_eq!(ability.cost_mode(), Some(CostMode::Prepay));
    let queue = &compiled.rules.queue_managers[ability.queue_manager.unwrap().0 as usize];
    assert_eq!(queue.capacity, 256);
    assert_eq!(queue.exit_offsets, [(1, 0), (0, -1)]);
    assert_eq!(compiled.symbols.ability("missing"), None);

    let free = compile("[Ability:Free]\n[QueueManager:Default]\n").unwrap();
    assert_eq!(free.rules.abilities[0].costs().first().copied(), None);
    assert_eq!(free.rules.queue_managers[0].capacity, 1);
    assert!(free.rules.queue_managers[0].exit_offsets.is_empty());
}

#[test]
fn owned_counts_bind_entities_only_where_the_actor_is_available() {
    let scope =
        |actor: &str| format!("[Tag:Plant]\n[ValueExpr:Price]\nExpr=OwnedCount(Plant,{actor})\n");
    let queue = "[Entity:Unit]\n[QueueManager:Q]\nExitOffsets=Offset(1,0)\n[Ability:Build]\nCost=Money(10)\nCostScale=Price\nCostMode=DuringCharge\nQueueManager=Q\nChargeTime=1\nProduceEntity=Unit\n";
    for actor in ["Self", "Source", "Target"] {
        let expr = scope(actor);
        compile(&expr).unwrap();
        let errors = compile(&format!("{BASE}{queue}{expr}")).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("CostScale requires"))
        );
    }
    compile(&format!("{BASE}{queue}{}", scope("Alliance"))).unwrap();
    for actor in ["Global", "TargetCell", "CasterHouse", "OwnerHouse", "Child"] {
        let errors = compile(&scope(actor)).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains("entity selector")),
            "{actor}: {errors:?}"
        );
    }
}

#[test]
fn production_static_validation_rejects_invalid_costs_and_offsets() {
    for (field, expected) in [
        ("Cost=Unknown(1)\nCostMode=Prepay", "unknown counter"),
        ("Cost=Money(0)\nCostMode=Prepay", "positive"),
        ("Cost=Money(-1)\nCostMode=Prepay", "positive"),
        ("Cost=Money(1)", "requires CostMode"),
        ("Cost=Money(1,2)\nCostMode=Prepay", "expected Counter"),
    ] {
        let errors = compile(&format!("{BASE}\n[Ability:Build]\n{field}\n")).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(expected)),
            "{field}: {errors:?}"
        );
    }
    assert!(compile("[Counter:Money]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Ability:Build]\nCost=Money(1)\nCostMode=Prepay\n").is_ok());
    let errors = compile("[Counter:Money]\nScope=Global\nMin=0\nMax=10\nInitial=0\n[Ability:Build]\nCost=Money(1)\nCostMode=Prepay\n").unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("House or Entity scope"))
    );
    for (field, expected) in [
        ("Capacity=0", "between 1 and 256"),
        ("Capacity=257", "between 1 and 256"),
        ("ExitOffsets=Offset(65,0)", "between -64 and 64"),
        ("ExitOffsets=Offset(0,-65)", "between -64 and 64"),
        ("ExitOffsets=Offset(1,0),Offset(1,0)", "duplicate"),
        ("ExitOffsets=(1,0)", "expected Offset"),
    ] {
        let errors = compile(&format!("[QueueManager:Factory]\n{field}\n")).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(expected)),
            "{field}: {errors:?}"
        );
    }
    let offsets = (0..257)
        .map(|n| format!("Offset({},{})", n % 129 - 64, n / 129))
        .collect::<Vec<_>>()
        .join(",");
    let errors = compile(&format!("[QueueManager:Factory]\nExitOffsets={offsets}\n")).unwrap_err();
    assert!(errors.iter().any(|e| e.message.contains("at most 256")));
}
