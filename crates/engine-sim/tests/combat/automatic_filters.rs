// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{HouseId, ScopeTarget};
use pr3_support::{setup, spawn};

#[test]
fn automatic_target_filters_apply_before_nearest_max_target_selection() {
    let ini = "\
[Tag:Candidate]\n[Tag:Allowed]\n[Tag:Chosen]\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=Research\n\
[Entity:Near]\nTags=Candidate\n\
[Entity:Far]\nTags=Candidate,Allowed\n\
[Filter:Required]\nRequireTags=Allowed\n\
[SearchArea:Pick]\nRadius=6\nIndexTag=Candidate\nMaxTargets=1\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Research]\nTriggerMode=Auto\nQueueManager=Q\nChargeTime=1\nStartCondition=Cond_CounterLT(OwnerHouse,Done,1)\nCastSteps=Choose\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n\
[CastStep:Choose]\nInput=Entity\nAutoSearchArea=Pick\nTargetFilter=Required\nEffects=Eff_SetTag(Target,Chosen,true)\n";
    let (mut sim, symbols) = setup(ini);
    let lab = symbols.template("Lab").unwrap();
    let near = symbols.template("Near").unwrap();
    let far = symbols.template("Far").unwrap();
    let done = symbols.counter("Done").unwrap();
    let chosen = symbols.tag("Chosen").unwrap();
    sim.step(&[
        spawn(lab, 0, 1, 1),
        spawn(near, 0, 2, 1),
        spawn(far, 0, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..12 {
        if sim.counter(ScopeTarget::House(HouseId(0)), done) == Some(1) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    assert!(!sim.has_tag(ScopeTarget::Entity(ids[1]), chosen));
    assert!(sim.has_tag(ScopeTarget::Entity(ids[2]), chosen));
}
