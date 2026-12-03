// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn screen_regions_and_fractional_grid_use_shared_pixel_anchors() {
    for screen in [[640, 480], [1160, 620], [1921, 1081]] {
        let hud = HudLayout::new(screen, 209, true, true);
        let regions = hud.sidebar_regions(SidebarSpec {
            top_inset: 156,
            tab_height: 28,
            tabs: 5,
            content_height: 44,
            status_height: 20,
            columns: 2,
            row_height: 50,
            gap: 4,
        });
        assert_eq!(hud.sidebar[0], hud.tactical[2]);
        assert_eq!(hud.command_rail.unwrap()[1], hud.tactical[3]);
        assert!(!HudLayout::contains(hud.tactical, [hud.sidebar[0], 1.0]));
        assert!(HudLayout::contains(hud.sidebar, [hud.sidebar[0], 1.0]));
        let outer = hud.radar_outer.unwrap();
        let inner = hud.radar_inner.unwrap();
        assert!(inner[0] > outer[0] && inner[2] < outer[2]);
        assert!(
            regions
                .tabs
                .iter()
                .all(|tab| tab[3] <= regions.resources[1])
        );
        assert!(regions.resources[3] <= regions.grid[1]);
        let first = regions.cell(0);
        let second = regions.cell(1);
        assert_eq!(second[0] - first[2], 4.0);
        assert!(((first[2] - first[0]) - (second[2] - second[0])).abs() <= 1.0);
        assert_eq!(regions.cell(2)[1] - first[1], 54.0);
        let center = [(first[0] + first[2]) / 2.0, (first[1] + first[3]) / 2.0];
        assert!(HudLayout::contains(first, center));
        assert!(!HudLayout::contains(second, center));
        for button in hud.command_buttons.into_iter().flatten() {
            assert_eq!(
                HudLayout::clip(button, hud.command_rail.unwrap()),
                Some(button)
            );
        }
    }
}

#[test]
fn small_viewports_disable_regions_that_do_not_fit() {
    let hud = HudLayout::new([180, 180], 160, true, true);
    assert!(hud.radar_outer.is_none());
    assert!(hud.command_rail.is_none());
    assert_eq!(hud.tactical, [0.0, 0.0, 20.0, 180.0]);
}
