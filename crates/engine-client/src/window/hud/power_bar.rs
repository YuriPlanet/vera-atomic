// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only meter: one unscaled source segment per complete row.
use crate::{
    sidebar::SidebarDraw,
    ui_canvas::{
        CounterBar,
        assets::CanvasAssets,
        budget::HudBudget,
        layout::{CanvasLayout, PlacedNode},
    },
};

fn segment_counts(rows: usize, values: Option<(i64, i64)>, scale: u32, reserve: u32) -> [usize; 4] {
    let Some((supply, demand)) = values else {
        return [rows, 0, 0, 0];
    };
    let demand = demand.max(0) as u128;
    let spare = (supply.max(0) as u128).saturating_sub(demand);
    let yellow = spare.min(u128::from(reserve));
    let green = spare - yellow;
    let total = demand + yellow + green;
    let denominator = total.max(u128::from(scale)).max(1);
    let count = |value: u128| (value * rows as u128 / denominator) as usize;
    let (green, yellow, red) = (count(green), count(yellow), count(demand));
    [
        rows.saturating_sub(green + yellow + red),
        green,
        yellow,
        red,
    ]
}

pub(super) fn draw(
    bar: &CounterBar,
    placed: &PlacedNode,
    layout: &CanvasLayout,
    assets: &mut CanvasAssets,
    budget: &mut HudBudget,
    values: Option<(i64, i64)>,
    pulse: bool,
) -> Vec<SidebarDraw> {
    let (Some(style), Some(image)) = (&bar.segment_style, &bar.image) else {
        return Vec::new();
    };
    let mut area = placed.rect;
    if let Some(grid) = bar.end_at_grid {
        let Some(bottom) = layout
            .node(grid)
            .and_then(|node| node.grid)
            .map(|grid| grid.last_row_bottom)
        else {
            return Vec::new();
        };
        area[3] = area[3].min(bottom);
    }
    let stride = bar.tile_height as f32 * layout.scale;
    let height = style.art_height as f32 * layout.scale;
    let rows = ((area[3] - area[1]).max(0.0) / stride).floor() as usize;
    let counts = segment_counts(rows, values, style.scale_max, style.reserve);
    let mut out = Vec::new();
    let mut row = 0usize;
    let mut frames = style.frames;
    if pulse {
        frames[3] = frames[2];
    }
    for (frame, count) in frames.into_iter().zip(counts) {
        for _ in 0..count {
            if budget.remaining() == 0 {
                budget.take(1);
                return out;
            }
            let y = area[1] + row as f32 * stride;
            out.extend(assets.draw_budgeted(
                image,
                Some(frame),
                [area[0], y, area[2], y + height],
                placed.clip,
                layout.scale,
                budget,
            ));
            row += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_surplus_reserve_and_demand_form_bounded_segments() {
        assert_eq!(segment_counts(100, Some((0, 0)), 1000, 100), [100, 0, 0, 0]);
        assert_eq!(
            segment_counts(100, Some((300, 100)), 1000, 100),
            [70, 10, 10, 10]
        );
        assert_eq!(
            segment_counts(100, Some((100, 300)), 1000, 100),
            [70, 0, 0, 30]
        );
        assert_eq!(
            segment_counts(100, Some((2000, 1000)), 1000, 100),
            [0, 45, 5, 50]
        );
        assert_eq!(segment_counts(100, None, 1000, 100), [100, 0, 0, 0]);
    }

    #[test]
    fn ini_segment_meter_draws_native_sized_color_frames_without_partial_rows() {
        use crate::ui_canvas::{
            CanvasConfig, Widget, assets::CanvasAssetSource, layout::CanvasLayout,
        };
        use engine_assets::{AssetError, SharedBytes};
        use std::sync::Arc;

        struct Source;
        impl CanvasAssetSource for Source {
            fn read(
                &self,
                _: Option<&str>,
                name: &str,
                _: usize,
            ) -> Result<Option<SharedBytes>, AssetError> {
                let bytes = match name {
                    "test.pal" => {
                        let mut palette = vec![0; 768];
                        for (index, rgb) in [[5, 5, 5], [0, 63, 0], [63, 63, 0], [63, 0, 0]]
                            .into_iter()
                            .enumerate()
                        {
                            palette[(index + 1) * 3..(index + 2) * 3].copy_from_slice(&rgb);
                        }
                        palette
                    }
                    "test.shp" => {
                        let mut bytes = Vec::new();
                        for value in [0_u16, 2, 2, 4] {
                            bytes.extend_from_slice(&value.to_le_bytes());
                        }
                        for index in 0..4_u32 {
                            for value in [0_u16, 0, 2, 2] {
                                bytes.extend_from_slice(&value.to_le_bytes());
                            }
                            bytes.extend_from_slice(&[0; 12]);
                            bytes.extend_from_slice(&(104 + index * 4).to_le_bytes());
                        }
                        for index in 1..=4_u8 {
                            bytes.extend_from_slice(&[index; 4]);
                        }
                        bytes
                    }
                    _ => return Ok(None),
                };
                Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
            }
        }
        let rules = engine_schema::compile_ini("rules.ini", "[Counter:S]\nScope=House\nMin=0\nMax=1000\nInitial=0\n[Counter:D]\nScope=House\nMin=0\nMax=1000\nInitial=0\n").unwrap();
        let ini = "[UiLayouts]\nDefault=Test\nScaleMode=Fixed\n[UiLayout:Test]\nWidth=120\nHeight=120\nRoots=Meter\n[UiImage:Art]\nImage=test.shp\nPalette=test.pal\n[UiWidget:Meter]\nType=CounterBar\nSupply=S\nDemand=D\nOrientation=Vertical\nTileHeight=3\nArtHeight=2\nScaleMax=120\nReserve=30\nImageRef=Art\nTrackFrame=0\nSupplyFrame=1\nReserveFrame=2\nDemandFrame=3\nW=2\nH=120\n";
        let config = CanvasConfig::compile("ui.ini", ini, &rules.symbols).unwrap();
        let layout = CanvasLayout::resolve(&config, [120, 120], 0).unwrap();
        let placed = &layout.nodes[0];
        let Widget::CounterBar(bar) = &config.node(placed.id).unwrap().widget else {
            panic!("meter")
        };
        let mut assets = CanvasAssets::preload(&config, &Source);
        let render = |assets: &mut CanvasAssets, values| {
            draw(
                bar,
                placed,
                &layout,
                assets,
                &mut HudBudget::default(),
                Some(values),
                false,
            )
        };
        let colored = render(&mut assets, (90, 30));
        assert_eq!(colored.len(), 40);
        for (row, draw) in colored.iter().enumerate() {
            let SidebarDraw::Texture { rect, image, .. } = draw else {
                panic!("segment")
            };
            assert_eq!(*rect, [0.0, (row * 3) as f32, 2.0, (row * 3 + 2) as f32]);
            let expected = [[20, 20, 20], [0, 252, 0], [252, 252, 0], [252, 0, 0]][row / 10];
            assert_eq!(&image.rgba()[..3], &expected);
        }
        let shortage = render(&mut assets, (30, 120));
        assert_eq!(shortage.len(), 40);
        assert!(shortage.iter().all(|draw| matches!(draw, SidebarDraw::Texture { image, .. } if image.rgba()[..3] == [252, 0, 0])));
    }
}
