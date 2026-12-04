// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::session::ui::UiRequest;
use engine_render_proto::ui::{
    Ability, AbilityPhase, Button, ButtonValue, SelectedEntity, UiBindingPacket,
};
use engine_schema::{Compilation, IniLayer, compile_layers};
use engine_sim::EntityId;

mod bindings;
mod canvas_grid;
mod config;
mod power_meter;
mod presentation;
mod timed_operations;

const BASE: &str = include_str!("../bin/support/demo.ini");
const HOUSE: &str = include_str!("../../tests/fixtures/sidebar-house.ini");
const ENTITY: &str = include_str!("../../tests/fixtures/sidebar-entity.ini");
const HOUSE_UI: &str = include_str!("../../tests/fixtures/sidebar-house.ui.ini");
const ENTITY_UI: &str = include_str!("../../tests/fixtures/sidebar-entity.ui.ini");

fn compiled(rules: &str) -> Compilation {
    compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: BASE,
        },
        IniLayer {
            name: "fixture.ini",
            text: rules,
        },
    ])
    .unwrap()
}
fn id(bits: u64) -> EntityId {
    EntityId::from_wire(bits).unwrap()
}
fn ability(id: u32) -> Ability {
    Ability {
        upfront_affordable: true,
        ability: id,
        cast: None,
        phase: AbilityPhase::Idle,
        progress: None,
        stage: None,
        selected: None,
        cooldown_until: None,
        waiting_for_funds: false,
        suspended: false,
        held: Some(false),
        zero_speed: false,
        busy: false,
    }
}
fn packet(c: &Compilation, request: &UiRequest, selected: Vec<SelectedEntity>) -> UiBindingPacket {
    let mut buttons: Vec<_> = request
        .buttons
        .iter()
        .map(|id| {
            let def = &c.rules.ui_buttons[id.0 as usize];
            Button {
                id: id.0,
                panel: def.panel.map(|p| p.0),
                sort_weight: def.sort_weight,
                value: ButtonValue::Known {
                    visible: true,
                    enabled: true,
                },
            }
        })
        .collect();
    buttons.sort_unstable_by_key(|button| (button.panel, button.sort_weight, button.id));
    UiBindingPacket {
        frame: 10,
        observer: request.observer.0,
        resources: vec![],
        selected,
        queues: vec![],
        buttons,
        binding_budget_exhausted: false,
    }
}
