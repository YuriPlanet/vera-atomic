// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observable hand-test path through the opt-in sandbox configuration.
use super::*;
use crate::sidebar::SidebarAction;
use engine_render_proto::{Handle, RenderFramePacket, fog::FogCell};
use std::collections::BTreeSet;

fn fog_session() -> ScenarioSession {
    let scene = SceneFile::read(&scenario_file("fog-demo-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("fog-demo-rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("yrsandbox.map"), None, &scene)
            .unwrap();
    ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap()
}

fn click(sidebar: &mut Sidebar, host: &SessionHost, button: &str, ability: &str) -> Command {
    let panel = UiPanelId(named(host, RuleKind::UiPanel, "Sandbox"));
    assert!(sidebar.set_active_panel(panel));
    let caster = entity(host, "FogConsole");
    let request = sidebar.ui_request(PLAYER, &[caster], None).unwrap();
    let packet = host.ui_snapshot(&request).unwrap();
    let ability = host.symbols().ability(ability).unwrap();
    let layout = sidebar.layout(
        &packet,
        [1280, 720],
        &[(Handle(caster.to_wire()), ability.0)],
        &[],
        &[],
    );
    let button = UiButtonId(named(host, RuleKind::UiButton, button));
    let rect = layout
        .grid_visuals
        .iter()
        .find(|item| item.button == button && item.enabled)
        .unwrap_or_else(|| panic!("missing enabled button {button:?}; ability={ability:?} grid={:?}, buttons={:?}, selected={:?}", layout.grid_visuals, packet.buttons, packet.selected))
        .rect;
    let point = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    let SidebarAction::RequestAbility {
        caster: actual,
        ability: selected,
    } = sidebar.click(&layout, point)
    else {
        panic!("button did not request its ability");
    };
    assert_eq!(actual, Handle(caster.to_wire()));
    assert_eq!(selected, ability);
    Command::RequestAbility {
        house: PLAYER,
        caster,
        ability,
    }
}

fn sees(frame: &RenderFramePacket, id: EntityId) -> bool {
    frame
        .entities
        .iter()
        .any(|entity| entity.handle == Handle(id.to_wire()))
}

#[test]
fn sandbox_fog_sidebar_controls_power_reveal_expiry_and_reobservation() {
    let mut session = fog_session();
    let host = &mut session.host;
    let sidebar_text = read("fog-demo-sidebar.ini");
    let mut sidebar = Sidebar::new(
        SidebarConfig::compile(
            "fog-demo-sidebar.ini",
            &sidebar_text,
            host.rules(),
            host.symbols(),
        )
        .unwrap(),
    );
    let target = entity(host, "TargetBuilding");
    let visuals = VisualConfig::compile(
        "fog-demo-visuals.ini",
        &read("fog-demo-visuals.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let building = visuals
        .definition(host.symbols().template("TargetBuilding").unwrap().0)
        .unwrap();
    assert_eq!(building.image, "ggcnst.shp");
    #[cfg(feature = "window")]
    assert!(building.is_fog_memory_building());
    let cell = host.sim().position(target).unwrap().cell_floor();
    let initial = host.snapshot_for(PLAYER, None);
    assert!(initial.radar_enabled);
    assert_eq!(
        initial.fog.as_ref().unwrap().get(cell.x, cell.y),
        FogCell::Unexplored
    );
    assert!(!sees(&initial, target));

    let radar = click(&mut sidebar, host, "ConsoleRadarButton", "ConsoleRadar");
    host.step(&[radar]).unwrap();
    host.step(&[]).unwrap();
    assert!(!host.snapshot_for(PLAYER, None).radar_enabled);
    let radar = click(&mut sidebar, host, "ConsoleRadarButton", "ConsoleRadar");
    host.step(&[radar]).unwrap();
    host.step(&[]).unwrap();
    assert!(host.snapshot_for(PLAYER, None).radar_enabled);

    let power = click(&mut sidebar, host, "ConsolePowerButton", "ConsolePower");
    host.step(&[power]).unwrap();
    host.step(&[]).unwrap();
    assert!(!host.snapshot_for(PLAYER, None).radar_enabled);
    let power = click(&mut sidebar, host, "ConsolePowerButton", "ConsolePower");
    host.step(&[power]).unwrap();
    host.step(&[]).unwrap();
    assert!(host.snapshot_for(PLAYER, None).radar_enabled);

    let reveal = click(
        &mut sidebar,
        host,
        "ConsoleFogRevealButton",
        "ConsoleFogReveal",
    );
    host.step(&[reveal]).unwrap();
    let visible = host.snapshot_for(PLAYER, None);
    assert_eq!(
        visible.fog.as_ref().unwrap().get(cell.x, cell.y),
        FogCell::Visible
    );
    assert!(sees(&visible, target));
    for _ in 0..45 {
        host.step(&[]).unwrap();
    }
    let fogged = host.snapshot_for(PLAYER, None);
    assert_eq!(
        fogged.fog.as_ref().unwrap().get(cell.x, cell.y),
        FogCell::Fog
    );
    assert!(!sees(&fogged, target));

    let reveal = click(
        &mut sidebar,
        host,
        "ConsoleFogRevealButton",
        "ConsoleFogReveal",
    );
    host.step(&[reveal]).unwrap();
    assert!(sees(&host.snapshot_for(PLAYER, None), target));
    let cover = click(
        &mut sidebar,
        host,
        "ConsoleFogCoverButton",
        "ConsoleFogCover",
    );
    host.step(&[cover]).unwrap();
    for _ in 0..45 {
        host.step(&[]).unwrap();
    }
    let covered = host.snapshot_for(PLAYER, None);
    assert_eq!(
        covered.fog.as_ref().unwrap().get(cell.x, cell.y),
        FogCell::Unexplored
    );
    assert!(!sees(&covered, target));
}

#[test]
fn sandbox_scout_move_explores_fogs_and_reobserves_enemy_building() {
    let mut session = fog_session();
    let host = &mut session.host;
    let scout = entity(host, "LightVehicle");
    let target = entity(host, "TargetBuilding");
    let initial = host.snapshot_for(PLAYER, None);
    assert!(!sees(&initial, target));
    let selection = BTreeSet::from([Handle(scout.to_wire())]);
    let approach = CellCoord { x: 132, y: 69 };
    let home = CellCoord { x: 120, y: 58 };
    for (destination, expect_visible) in [(approach, true), (home, false), (approach, true)] {
        let frame = host.snapshot_for(PLAYER, None);
        let commands = host
            .move_commands_for_selection(&frame, PLAYER, &selection, destination, true)
            .expect("fresh owned input frame");
        assert!(
            matches!(commands.as_slice(), [Command::Move { entities, .. }] if entities == &[scout])
        );
        host.step(&commands).unwrap();
        let mut reached = false;
        for _ in 0..250 {
            let frame = host.snapshot_for(PLAYER, None);
            if sees(&frame, target) == expect_visible {
                reached = true;
                break;
            }
            host.step(&[]).unwrap();
        }
        assert!(
            reached,
            "destination={destination:?} expected_visible={expect_visible} scout={:?}",
            host.sim().position(scout)
        );
    }
}
