// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Use the acknowledged order, even if it no longer exists after this tick.
use super::*;
use engine_sim::AbilityReceipts;
use std::collections::HashSet;

impl AudioFeedback {
    pub(in crate::window) fn production(
        &mut self,
        config: &AudioConfig,
        host: &SessionHost,
        commands: &[Command],
        receipts: &AbilityReceipts,
    ) {
        let event = commands.iter().enumerate().find_map(|(i, command)| {
            let house = match *command {
                Command::RequestAbility { house, .. }
                | Command::SetOperationHold { house, .. }
                | Command::CancelOperation { house, .. } => house,
                _ => return None,
            };
            if house != LOCAL_HOUSE {
                return None;
            }
            let product = |ability: engine_schema::AbilityId| {
                let template = host
                    .rules()
                    .abilities
                    .get(ability.0 as usize)?
                    .produce_entity?;
                host.rules().templates().get(template.0 as usize)
            };
            if let Command::RequestAbility { ability, .. } = *command
                && receipts.rejection(i)
                    == Some(CommandRejection::Production(
                        ProductionDiagnosticKind::QueueFull,
                    ))
                && product(ability)?.blueprint
            {
                return Some(AudioEvent::UnableToComply);
            }
            let ability = receipts.front_order(i)?;
            Some(match command {
                Command::CancelOperation { .. } => AudioEvent::Canceled,
                Command::SetOperationHold { held: true, .. } => AudioEvent::OnHold,
                _ if config.training_tag.is_some_and(|tag| {
                    product(ability)
                        .is_some_and(|def| def.tags.contains(&engine_schema::TagId(tag)))
                }) =>
                {
                    AudioEvent::Training
                }
                _ => AudioEvent::Building,
            })
        });
        if let Some(event) = event {
            self.eva = Some(Prompt::global(event));
        }
    }
}

pub(super) fn power_alert_allowed(config: &AudioConfig, host: &SessionHost) -> bool {
    config.power_alert_condition.is_none_or(|condition| {
        let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        host.sim()
            .observe_house_condition(
                LOCAL_HOUSE,
                engine_schema::ConditionId(condition),
                &mut budget,
            )
            .unwrap_or(false)
    })
}

pub(super) fn manual_switch(
    config: &AudioConfig,
    host: &SessionHost,
    current: &RenderFramePacket,
) -> bool {
    crate::window::display::notices(host, current)
        .any(|(tag, _, _)| config.manual_power_notices.contains(&Some(tag)))
}

/// Avoid scanning a large snapshot for every casualty of the same explosion.
#[derive(Default)]
pub(super) struct LocalRemovals(Option<HashSet<Handle>>);

impl LocalRemovals {
    pub(super) fn owned(&mut self, previous: &RenderFramePacket, id: Handle) -> bool {
        self.0
            .get_or_insert_with(|| {
                previous
                    .entities
                    .iter()
                    .filter(|e| e.identity.controlled_by(LOCAL_HOUSE.0))
                    .map(|e| e.handle)
                    .collect()
            })
            .contains(&id)
    }
}

pub(super) fn reports_loss(config: &AudioConfig, host: &SessionHost, template: u32) -> bool {
    use crate::window::display::{Alert, attack_class};
    let Some(def) = host.rules().templates().get(template as usize) else {
        return false;
    };
    !config
        .ignore_unit_loss_tag
        .is_some_and(|tag| def.tags.contains(&engine_schema::TagId(tag)))
        && attack_class(host.rules(), template, false, None) != Some(Alert::Base)
}
