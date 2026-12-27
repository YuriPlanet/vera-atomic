// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The pack sidebar drives visibility while a placed sensor handles the radar.
use super::*;
use crate::sidebar::SidebarAction;
use engine_render_proto::{Handle, RenderFramePacket, fog::FogCell};
use std::collections::BTreeSet;

fn fog_session() -> ScenarioSession {
    fixture("visibility.scene.ini", &read("testing/visibility.ini"))
}

fn click(sidebar: &mut Sidebar, host: &SessionHost, button: &str) -> Command {
    let panel = sidebar.panel_id("Panel_Construction").unwrap();
    assert!(sidebar.set_active_panel(panel));
    let caster = entity(host, "SMCV");
    let request = sidebar.ui_request(PLAYER, &[caster], None).unwrap();
    let packet = host.ui_snapshot(&request).unwrap();
    let ability = host.symbols().ability(button).unwrap();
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
        caster: caster.into(),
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
fn pack_fog_sidebar_controls_power_reveal_expiry_and_reobservation() {
    let mut session = fog_session();
    let host = &mut session.host;
    let sidebar_text = format!(
        "{}\n{}",
        read("sidebar.ini"),
        read("testing/visibility.sidebar.ini")
    );
    let mut sidebar = Sidebar::new(
        SidebarConfig::compile("sidebar.ini", &sidebar_text, host.rules(), host.symbols()).unwrap(),
    );
    let target = entity(host, "GACNST");
    let visuals = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let building = visuals
        .definition(host.symbols().template("GACNST").unwrap().0)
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

    let radar = entity(host, "NAPSIS_OnMap");
    for expected in [false, true] {
        host.step(&[request(host, radar, "Structure_TogglePower")])
            .unwrap();
        host.step(&[]).unwrap();
        assert_eq!(host.snapshot_for(PLAYER, None).radar_enabled, expected);
    }
    for (delta, expected) in [(1, false), (-1, true)] {
        host.step(&[Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: host.symbols().counter("Match_GridOutage").unwrap(),
            delta,
        }])
        .unwrap();
        host.step(&[]).unwrap();
        assert_eq!(host.snapshot_for(PLAYER, None).radar_enabled, expected);
    }

    let reveal = click(&mut sidebar, host, "Ability_Survey");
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

    let reveal = click(&mut sidebar, host, "Ability_Survey");
    host.step(&[reveal]).unwrap();
    assert!(sees(&host.snapshot_for(PLAYER, None), target));
    let cover = click(&mut sidebar, host, "Ability_RestoreShroud");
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
fn pack_scout_move_explores_fogs_and_reobserves_enemy_building() {
    let mut session = fog_session();
    let host = &mut session.host;
    let scout = entity(host, "AMCV");
    let target = entity(host, "GACNST");
    let initial = host.snapshot_for(PLAYER, None);
    assert!(!sees(&initial, target));
    let selection = BTreeSet::from([Handle(scout.to_wire())]);
    let approach = CellCoord { x: 135, y: 70 };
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
        for _ in 0..850 {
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
