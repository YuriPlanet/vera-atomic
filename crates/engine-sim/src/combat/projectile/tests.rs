// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::compile_ini;

const INI: &str = "[Locomotor:Shell]\nMode=Ballistic\nSpeed=0.5\n\
[Entity:Attacker]\nComponents=Transform\n\
[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n\
[Entity:Shot]\nComponents=Transform,Collider,EcaHost\nLocomotor=Shell\nEvents=Impact,Timeout\n\
[Event:Impact]\nEvent=OnReachTarget\nCondition=Cond_Always\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";

fn setup() -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    setup_with("Speed=0.5")
}

fn setup_with(profile: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    let ini = INI.replace("Speed=0.5", profile);
    setup_ini(&ini)
}

fn setup_ini(ini: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    let compiled = compile_ini("projectile.ini", ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    (sim, source, target, shot)
}

fn pos(x: i32) -> Position {
    Position {
        x: SimFixed::from_int(x),
        y: SimFixed::from_int(0),
    }
}

fn set_position(sim: &mut Sim, entity: SlotHandle, position: Position) {
    let pose = sim.spatial_pose_slot(entity).unwrap();
    sim.commit_spatial_pose(entity, SpatialPose { position, ..pose });
}

mod guidance;
mod lifecycle;
