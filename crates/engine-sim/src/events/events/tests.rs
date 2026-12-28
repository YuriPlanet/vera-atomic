// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn equal_timer_enqueues_choose_caster_independently_of_signal_names() {
    let ini = "\
        [Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
        [Counter:Mark]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
        [Entity:Factory]\nAbilities=Build\nEvents=A,Y\n[Entity:Child]\n\
        [QueueManager:Queue]\nExitOffsets=Offset(1,0)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=5\n\
        ProduceEntity=Child\nCostMode=Prepay\nCost=Money(50)\n\
        [Event:A]\nEvent=OnCustomSignal(A)\nEffect=Eff_EnqueueAbility(Self,Build)\n\
        [Event:Y]\nEvent=OnCustomSignal(Y)\nEffect=Eff_EnqueueAbility(Self,Build)\n\
        [Event:ZMark]\nGlobal=yes\nEvent=OnCounterChanged(Money)\nEffect=Eff_AddCounter(CasterHouse,Mark,1)\n";
    let compiled = engine_schema::compile_ini("enqueue-signals.ini", ini).unwrap();
    let template = compiled.symbols.template("Factory").unwrap();
    let mark = compiled.symbols.counter("Mark").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    for renamed in [false, true] {
        let houses = (0..2)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        let mut sim =
            Sim::try_new_on_map(compiled.rules.clone(), houses, Arc::clone(&map)).unwrap();
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let factory = sim.entities().next().unwrap();
        let handle = sim.registry.get(factory).unwrap();
        for rule in 0..2 {
            let caster = HouseId(rule ^ u32::from(renamed));
            sim.timers.set_with_caster(
                TimerTarget::Entity(handle),
                TimerKind::Signal(EventId(rule)),
                2,
                Some(caster),
                None,
            );
        }
        sim.step(&[]).unwrap();
        assert_eq!(sim.production_queue(factory).len(), 1);
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), mark), Some(1));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(1)), mark), Some(0));
    }
}

#[test]
fn event_bindings_are_explicit_and_generation_checked() {
    let compiled = engine_schema::compile_ini("binding.ini", "[Entity:Drone]\n").unwrap();
    let template = compiled.symbols.template("Drone").unwrap();
    let mut sim = Sim::new(compiled.rules, 1);
    let spawn = || Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    };
    sim.step(&[spawn(), spawn()]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    let event = Event {
        bucket: Some(Bucket::Spawn),
        subject: SlotTarget::Entity(target),
        source: Some(source),
        caster_house: None,
        target: Some(target),
        target_cell: None,
        target_surface: None,
        depth: 0,
        sequence_parent: None,
    };
    assert_eq!(
        sim.actor_target(event, ActorSelector::Source),
        Some(SlotTarget::Entity(source))
    );
    assert_eq!(
        sim.actor_target(event, ActorSelector::SourceHouse),
        Some(SlotTarget::House(HouseId(0)))
    );
    assert_eq!(
        sim.actor_target(event, ActorSelector::Target),
        Some(SlotTarget::Entity(target))
    );
    let counter = Event::counter(SlotTarget::Entity(target), CounterId(0), 1);
    assert_eq!(sim.actor_target(counter, ActorSelector::Source), None);
    assert_eq!(sim.actor_target(counter, ActorSelector::SourceHouse), None);
    assert_eq!(sim.actor_target(counter, ActorSelector::Target), None);
    sim.step(&[Command::Despawn { entity: ids[0] }, spawn()])
        .unwrap();
    assert_eq!(sim.actor_target(event, ActorSelector::Source), None);
    assert_eq!(sim.actor_target(event, ActorSelector::SourceHouse), None);
    assert_eq!(
        sim.actor_target(
            Event {
                subject: SlotTarget::Entity(source),
                ..event
            },
            ActorSelector::Self_
        ),
        None
    );
    assert_eq!(
        sim.actor_target(event, ActorSelector::Target),
        Some(SlotTarget::Entity(target))
    );
}
