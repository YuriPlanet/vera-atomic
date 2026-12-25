// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    ActorSelector as A, ConditionOp as C, CounterId, EffectOp as E, IniLayer, compile_layers,
};

fn compile(text: &str) -> Result<engine_schema::RuleCompilation, Vec<engine_schema::Diagnostic>> {
    compile_layers(&[IniLayer {
        name: "economy.ini",
        text,
    }])
}

const COUNTERS: &str = "[Counter:Load]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=0\n";

#[test]
fn transfer_fraction_is_unique_and_within_the_source_balance() {
    let compile_share = |args: &str| {
        compile(&format!(
            "{COUNTERS}\n[Effect:Fraction]\nOp=Eff_TransferCounterScaled(Self,Load,OwnerHouse,Money,1,{args})\n"
        ))
    };
    for valid in ["Share=50%", "Share=1,Limit=2", "Limit=2,Share=0.5"] {
        compile_share(valid).unwrap();
    }
    for invalid in [
        "Share=0",
        "Share=-1",
        "Share=101%",
        "Share=1,Share=1",
        "Share=no",
    ] {
        assert!(compile_share(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn ability_conditions_and_transfer_are_typed() {
    let input = format!(
        "{COUNTERS}\n[Tag:Radar]\n[Condition:Eligible]\nOp=Cond_Always\n[Ability:Reward]\nStartCondition=Cond_OwnerHasEntityWithTag(Radar),Eligible\n[Filter:Own]\nCondition=Cond_SameOwner(Self,Target)\n[Effect:Limited]\nOp=Eff_TransferCounterScaled(Self,Load,OwnerHouse,Money,25,Limit=2)\n[Effect:Unlimited]\nOp=Eff_TransferCounterScaled(Self,Load,OwnerHouse,Money,25)\n"
    );
    let c = compile(&input).unwrap();
    assert!(matches!(
        c.rules.abilities[0].start_conditions.as_slice(),
        [C::OwnerHasEntityWithTag(_), C::Ref(_)]
    ));
    assert_eq!(
        c.rules.filters[0].conditions,
        [C::SameOwner(A::Self_, A::Target)]
    );
    assert_eq!(
        c.rules.effects[0].op,
        Some(E::TransferCounterScaled(
            A::Self_,
            CounterId(0),
            A::OwnerHouse,
            CounterId(1),
            25,
            engine_schema::TransferTerms {
                limit: Some(2),
                ..Default::default()
            }
        ))
    );
    assert_eq!(
        c.rules.effects[1].op,
        Some(E::TransferCounterScaled(
            A::Self_,
            CounterId(0),
            A::OwnerHouse,
            CounterId(1),
            25,
            engine_schema::TransferTerms::default()
        ))
    );
    assert!(
        compile("[Ability:Free]\n").unwrap().rules.abilities[0]
            .start_conditions
            .is_empty()
    );
}

#[test]
fn invalid_transfer_arguments_and_conditions_are_rejected() {
    for args in [
        "Self,Load,OwnerHouse,Money,0",
        "Self,Load,OwnerHouse,Money,-1",
        "Self,Load,OwnerHouse,Money,9223372036854775808",
        "Self,Load,OwnerHouse,Money,1,Limit=0",
        "Self,Load,OwnerHouse,Money,1,Limit=-1",
        "Self,Load,OwnerHouse,Money,1,Limit=9223372036854775808",
        "Self,Load,OwnerHouse,Money,1,Limit=1,Limit=2",
        "Self,Load,OwnerHouse,Money,1,Other=2",
        "Self,Load,OwnerHouse,Money,1,2",
        "Self,Missing,OwnerHouse,Money,1",
    ] {
        assert!(
            compile(&format!(
                "{COUNTERS}\n[Effect:E]\nOp=Eff_TransferCounterScaled({args})\n"
            ))
            .is_err(),
            "{args}"
        );
    }
    for condition in [
        "Cond_SameOwner(Self)",
        "Cond_SameOwner(Self,Missing)",
        "Cond_OwnerHasEntityWithTag(Missing)",
        "Missing",
    ] {
        assert!(
            compile(&format!("[Ability:A]\nStartCondition={condition}\n")).is_err(),
            "{condition}"
        );
    }
}
