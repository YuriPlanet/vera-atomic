// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit pack bindings for tests, in Allied, Soviet and Yuri order.
//! A widget, its image and its command have independent identifiers.

pub(super) fn hud_id(side: u32, role: &str) -> &'static str {
    let ids = match role {
        "attack_move" => [
            "Widget_AttackMove",
            "HUD_SovietWidgetAttackMove",
            "HUD_YuriWidgetAttackMove",
        ],
        "cheer" => [
            "Widget_Cheer",
            "HUD_SovietWidgetCheer",
            "HUD_YuriWidgetCheer",
        ],
        "command_open" => [
            "Widget_CommandOpen",
            "HUD_SovietWidgetCommandOpen",
            "HUD_YuriWidgetCommandOpen",
        ],
        "command_rail_art" => [
            "Widget_CommandRailArt",
            "HUD_SovietWidgetCommandRailArt",
            "HUD_YuriWidgetCommandRailArt",
        ],
        "command_right_cap" => [
            "Widget_CommandRightCap",
            "HUD_SovietWidgetCommandRightCap",
            "HUD_YuriWidgetCommandRightCap",
        ],
        "command_row" => [
            "Container_CommandRow",
            "HUD_SovietContainerCommandRow",
            "HUD_YuriContainerCommandRow",
        ],
        "command_strip" => [
            "Widget_CommandStrip",
            "HUD_SovietWidgetCommandStrip",
            "HUD_YuriWidgetCommandStrip",
        ],
        "command_tile_art" => [
            "Widget_CommandTileArt",
            "HUD_SovietWidgetCommandTileArt",
            "HUD_YuriWidgetCommandTileArt",
        ],
        "command_toggle" => [
            "Widget_CommandToggle",
            "HUD_SovietWidgetCommandToggle",
            "HUD_YuriWidgetCommandToggle",
        ],
        "deploy" => [
            "Widget_Deploy",
            "HUD_SovietWidgetDeploy",
            "HUD_YuriWidgetDeploy",
        ],
        "diplomacy" => [
            "HUD_AlliedWidgetDiplomacy",
            "HUD_SovietWidgetDiplomacy",
            "HUD_YuriWidgetDiplomacy",
        ],
        "footer_art" => [
            "HUD_AlliedWidgetFooterArt",
            "HUD_SovietWidgetFooterArt",
            "HUD_YuriWidgetFooterArt",
        ],
        "group_1" => [
            "Widget_Group1",
            "HUD_SovietWidgetGroup1",
            "HUD_YuriWidgetGroup1",
        ],
        "group_2" => [
            "Widget_Group2",
            "HUD_SovietWidgetGroup2",
            "HUD_YuriWidgetGroup2",
        ],
        "group_3" => [
            "Widget_Group3",
            "HUD_SovietWidgetGroup3",
            "HUD_YuriWidgetGroup3",
        ],
        "guard" => [
            "Widget_Guard",
            "HUD_SovietWidgetGuard",
            "HUD_YuriWidgetGuard",
        ],
        "image_command_attack_move" => [
            "Image_CommandAttackMove",
            "HUD_SovietImageCommandAttackMove",
            "HUD_YuriImageCommandAttackMove",
        ],
        "image_command_beacon" => [
            "Image_CommandBeacon",
            "HUD_SovietImageCommandBeacon",
            "HUD_YuriImageCommandBeacon",
        ],
        "image_command_cap_left" => [
            "Image_CommandCapLeft",
            "HUD_SovietImageCommandCapLeft",
            "HUD_YuriImageCommandCapLeft",
        ],
        "image_command_cap_right" => [
            "Image_CommandCapRight",
            "HUD_SovietImageCommandCapRight",
            "HUD_YuriImageCommandCapRight",
        ],
        "image_command_cheer" => [
            "Image_CommandCheer",
            "HUD_SovietImageCommandCheer",
            "HUD_YuriImageCommandCheer",
        ],
        "image_command_deploy" => [
            "Image_CommandDeploy",
            "HUD_SovietImageCommandDeploy",
            "HUD_YuriImageCommandDeploy",
        ],
        "image_command_group_1" => [
            "Image_CommandGroup1",
            "HUD_SovietImageCommandGroup1",
            "HUD_YuriImageCommandGroup1",
        ],
        "image_command_group_2" => [
            "Image_CommandGroup2",
            "HUD_SovietImageCommandGroup2",
            "HUD_YuriImageCommandGroup2",
        ],
        "image_command_group_3" => [
            "Image_CommandGroup3",
            "HUD_SovietImageCommandGroup3",
            "HUD_YuriImageCommandGroup3",
        ],
        "image_command_guard" => [
            "Image_CommandGuard",
            "HUD_SovietImageCommandGuard",
            "HUD_YuriImageCommandGuard",
        ],
        "image_command_planning" => [
            "Image_CommandPlanning",
            "HUD_SovietImageCommandPlanning",
            "HUD_YuriImageCommandPlanning",
        ],
        "image_command_rail" => [
            "Image_CommandRail",
            "HUD_SovietImageCommandRail",
            "HUD_YuriImageCommandRail",
        ],
        "image_command_select" => [
            "Image_CommandSelect",
            "HUD_SovietImageCommandSelect",
            "HUD_YuriImageCommandSelect",
        ],
        "image_command_stop" => [
            "Image_CommandStop",
            "HUD_SovietImageCommandStop",
            "HUD_YuriImageCommandStop",
        ],
        "image_command_tiles" => [
            "Image_CommandTiles",
            "HUD_SovietImageCommandTiles",
            "HUD_YuriImageCommandTiles",
        ],
        "image_credits" => [
            "HUD_AlliedImageCredits",
            "HUD_SovietImageCredits",
            "HUD_YuriImageCredits",
        ],
        "image_footer" => [
            "HUD_AlliedImageFooter",
            "HUD_SovietImageFooter",
            "HUD_YuriImageFooter",
        ],
        "image_middle" => [
            "HUD_AlliedImageMiddle",
            "HUD_SovietImageMiddle",
            "HUD_YuriImageMiddle",
        ],
        "image_radar_art" => [
            "HUD_AlliedImageRadarArt",
            "HUD_SovietImageRadarArt",
            "HUD_YuriImageRadarArt",
        ],
        "image_radar_offline" => [
            "HUD_AlliedImageRadarOffline",
            "HUD_SovietImageRadarOffline",
            "HUD_YuriImageRadarOffline",
        ],
        "image_repair" => [
            "HUD_AlliedImageRepair",
            "HUD_SovietImageRepair",
            "HUD_YuriImageRepair",
        ],
        "image_row" => [
            "HUD_AlliedImageRow",
            "HUD_SovietImageRow",
            "HUD_YuriImageRow",
        ],
        "image_scroll_down" => [
            "HUD_AlliedImageScrollDown",
            "HUD_SovietImageScrollDown",
            "HUD_YuriImageScrollDown",
        ],
        "image_scroll_up" => [
            "HUD_AlliedImageScrollUp",
            "HUD_SovietImageScrollUp",
            "HUD_YuriImageScrollUp",
        ],
        "image_sell" => [
            "HUD_AlliedImageSell",
            "HUD_SovietImageSell",
            "HUD_YuriImageSell",
        ],
        "image_tab_1" => [
            "HUD_AlliedImageTab1",
            "HUD_SovietImageTab1",
            "HUD_YuriImageTab1",
        ],
        "image_tab_2" => [
            "HUD_AlliedImageTab2",
            "HUD_SovietImageTab2",
            "HUD_YuriImageTab2",
        ],
        "image_tab_3" => [
            "HUD_AlliedImageTab3",
            "HUD_SovietImageTab3",
            "HUD_YuriImageTab3",
        ],
        "image_tail" => [
            "HUD_AlliedImageTail",
            "HUD_SovietImageTail",
            "HUD_YuriImageTail",
        ],
        "image_top" => [
            "HUD_AlliedImageTop",
            "HUD_SovietImageTop",
            "HUD_YuriImageTop",
        ],
        "next" => [
            "HUD_AlliedWidgetNext",
            "HUD_SovietWidgetNext",
            "HUD_YuriWidgetNext",
        ],
        "options" => [
            "HUD_AlliedWidgetOptions",
            "HUD_SovietWidgetOptions",
            "HUD_YuriWidgetOptions",
        ],
        "planning_art" => [
            "Widget_PlanningArt",
            "HUD_SovietWidgetPlanningArt",
            "HUD_YuriWidgetPlanningArt",
        ],
        "power_bar" => [
            "HUD_AlliedWidgetPowerBar",
            "HUD_SovietWidgetPowerBar",
            "HUD_YuriWidgetPowerBar",
        ],
        "prev" => [
            "HUD_AlliedWidgetPrev",
            "HUD_SovietWidgetPrev",
            "HUD_YuriWidgetPrev",
        ],
        "radar" => [
            "HUD_AlliedWidgetRadar",
            "HUD_SovietWidgetRadar",
            "HUD_YuriWidgetRadar",
        ],
        "repair_btn" => [
            "HUD_AlliedWidgetRepairBtn",
            "HUD_SovietWidgetRepairBtn",
            "HUD_YuriWidgetRepairBtn",
        ],
        "select_type" => [
            "Widget_SelectType",
            "HUD_SovietWidgetSelectType",
            "HUD_YuriWidgetSelectType",
        ],
        "sell_btn" => [
            "HUD_AlliedWidgetSellBtn",
            "HUD_SovietWidgetSellBtn",
            "HUD_YuriWidgetSellBtn",
        ],
        "side" => [
            "HUD_AlliedRegionSide",
            "HUD_SovietRegionSide",
            "HUD_YuriRegionSide",
        ],
        "slots" => [
            "HUD_AlliedWidgetSlots",
            "HUD_SovietWidgetSlots",
            "HUD_YuriWidgetSlots",
        ],
        "stop" => ["Widget_Stop", "HUD_SovietWidgetStop", "HUD_YuriWidgetStop"],
        "tab_0_btn" => [
            "HUD_AlliedWidgetTab0Btn",
            "HUD_SovietWidgetTab0Btn",
            "HUD_YuriWidgetTab0Btn",
        ],
        "tab_1_btn" => [
            "HUD_AlliedWidgetTab1Btn",
            "HUD_SovietWidgetTab1Btn",
            "HUD_YuriWidgetTab1Btn",
        ],
        "tab_2_btn" => [
            "HUD_AlliedWidgetTab2Btn",
            "HUD_SovietWidgetTab2Btn",
            "HUD_YuriWidgetTab2Btn",
        ],
        "tab_3_btn" => [
            "HUD_AlliedWidgetTab3Btn",
            "HUD_SovietWidgetTab3Btn",
            "HUD_YuriWidgetTab3Btn",
        ],
        "tail_art" => [
            "HUD_AlliedWidgetTailArt",
            "HUD_SovietWidgetTailArt",
            "HUD_YuriWidgetTailArt",
        ],
        _ => panic!("unknown pack HUD role {role}"),
    };
    ids[match side {
        5..=8 => 1,
        9 => 2,
        _ => 0,
    }]
}
