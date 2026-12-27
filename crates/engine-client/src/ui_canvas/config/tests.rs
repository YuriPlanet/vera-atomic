// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::ui_canvas::*;
use engine_schema::compile_ini;

fn rules() -> engine_schema::Compilation {
    compile_ini(
        "rules",
        "[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=10\n\
        [Entity:Unit]\n[Ability:Make]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Unit,true)\n\
        [Condition:Ready]\nOp=Cond_Always\n[Status:Timed]\nDuration=5\n",
    )
    .unwrap()
}

const UI: &str = "[UiLayouts]\nDefault=Main\nSide1=Other\nScaleMode=Fixed\nFixedScale=150\n\
[UiLayout:Main]\nRoots=Side,Field\nWidth=800\nHeight=600\n\
[UiLayout:Other]\nRoots=Side,Field\n\
[UiRegion:Side]\nDock=Right\nW=240\nChildren=Controls\n\
[UiRegion:Field]\nType=Tactical\nDock=Fill\n\
[UiContainer:Controls]\nFlow=Grid\nFlowColumns=2\nGap=4\nPadding=1,2,3,4\nChildren=Make,Grid,Footer,Counter,Power,Map,Dialog,Volume\n\
[UiImage:Art]\nImage=picture.shp\nPalette=side.pal\nArchive=first.mix,second.mix\nFrame=0\nMode=NineSlice\nInsets=1,2,3,4\nFallbackColor=1,2,3,255\n\
[UiWidget:Make]\nType=Button\nAction=RequestAbility(Make)\nImageRef=Art\nPressedFrame=1\nVisibleWhen=Condition(Ready)\nTimerStatus=Timed\n\
[UiWidget:Grid]\nType=SlotGrid\nPanel=Build\nOrigin=-1,2\nCellSize=60,48\nColumns=2\nPitchX=63\nPitchY=50\nRowChrome=Art\n\
[UiWidget:Footer]\nType=Image\nImageRef=Art\nAfterGrid=Grid\nH=26\n\
[UiWidget:Counter]\nType=CounterText\nValue=Money\nAlign=Right\nFormat=$ {value}\n\
[UiWidget:Power]\nType=CounterBar\nCounter=Money\nMax=100\nOrientation=Vertical\nSegments=8\nTileHeight=3\n\
[UiWidget:Map]\nType=Minimap\nDisabledWhen=Condition(Ready)\nMask=Art\n\
[UiWidget:Dialog]\nType=Overlay\nModal=yes\nEscape=yes\n\
[UiWidget:Volume]\nType=Slider\nTarget=FxVolume\nMin=0\nMax=100\nStep=5\n";

#[test]
fn ticker_is_specific_to_counter_text_and_has_no_transition_alias() {
    let rules = rules();
    let parse =
        |s: &str| CanvasConfig::compile("ui", &UI.replace("Value=Money", s), &rules.symbols);
    let layout = parse("Value=Money\nCreditTicker=yes").unwrap();
    assert!(
        layout
            .nodes
            .iter()
            .any(|n| matches!(&n.widget,Widget::CounterText(t) if t.ticker))
    );
    for bad in [
        "Value=Money\nTransitionTicks=8",
        "Value=MatchTime\nCreditTicker=yes",
        "Value=Money\nCreditTicker=2",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn compiles_shared_layout_tree_and_explicit_widget_fields() {
    let compiled = rules();
    let config = CanvasConfig::compile("ui.ini", UI, &compiled.symbols).unwrap();
    assert_eq!(config.scale_mode, ScaleMode::Fixed);
    assert_eq!(config.fixed_scale_percent, 150);
    assert_eq!(config.layout_for_side(0), config.layouts.get("Main"));
    assert_eq!(config.layout_for_side(1), config.layouts.get("Other"));
    assert_eq!(config.layouts["Main"].roots, config.layouts["Other"].roots);
    let grid = config.nodes.iter().find(|n| n.name == "Grid").unwrap();
    let Widget::SlotGrid(grid) = &grid.widget else {
        panic!("grid")
    };
    assert_eq!(
        (grid.origin, grid.cell_size, grid.pitch),
        ([-1, 2], [60, 48], [63, 50])
    );
    assert_eq!(
        grid.row_chrome.as_ref().unwrap().archive.as_deref(),
        Some("first.mix,second.mix")
    );
    let footer = config.nodes.iter().find(|n| n.name == "Footer").unwrap();
    let location = config.location(footer.id).unwrap();
    assert_eq!(config.source, "ui.ini");
    assert_eq!(location.section, "UiWidget:Footer");
    assert_eq!(
        location.fields["AfterGrid"],
        UI.lines()
            .position(|line| line == "AfterGrid=Grid")
            .unwrap()
            + 1
    );
    assert_eq!(
        config
            .node(footer.geometry.after_grid.unwrap())
            .unwrap()
            .name,
        "Grid"
    );
    let power = config.nodes.iter().find(|n| n.name == "Power").unwrap();
    assert!(
        matches!(&power.widget, Widget::CounterBar(bar) if bar.tile_height == 3 && bar.segments == 8)
    );
}

#[test]
fn vertical_segment_meter_requires_valid_frames_and_grid() {
    let compiled = rules();
    let authored = UI.replace("Counter=Money\nMax=100\nOrientation=Vertical\nSegments=8\nTileHeight=3", "Supply=Money\nDemand=Money\nOrientation=Vertical\nTileHeight=3\nImageRef=Art\nEndAtGrid=Grid\nTrackFrame=0\nSupplyFrame=1\nReserveFrame=2\nDemandFrame=3");
    let config = CanvasConfig::compile("ui.ini", &authored, &compiled.symbols).unwrap();
    let bar = config
        .nodes
        .iter()
        .find(|node| node.name == "Power")
        .unwrap();
    let Widget::CounterBar(bar) = &bar.widget else {
        panic!("meter")
    };
    assert_eq!(bar.segment_style.as_ref().unwrap().frames, [0, 1, 2, 3]);
    assert_eq!(config.node(bar.end_at_grid.unwrap()).unwrap().name, "Grid");
    for invalid in [
        authored.replace("EndAtGrid=Grid", "EndAtGrid=Make"),
        authored.replace("DemandFrame=3\n", ""),
        authored.replace("Orientation=Vertical", "Orientation=Horizontal"),
        authored.replace("TrackFrame=0", "TrackFrame=4096"),
    ] {
        assert!(CanvasConfig::compile("ui.ini", &invalid, &compiled.symbols).is_err());
    }
}

#[test]
fn minimap_content_insets_compile_and_validate() {
    let symbols = rules().symbols;
    let authored = UI.replace("Mask=Art\n", "Mask=Art\nContentInsets=16,1,12,1\n");
    let config = CanvasConfig::compile("ui.ini", &authored, &symbols).unwrap();
    let map = config.nodes.iter().find(|node| node.name == "Map").unwrap();
    assert!(matches!(&map.widget, Widget::Minimap(map) if map.content_insets == [16, 1, 12, 1]));
    let default = CanvasConfig::compile("ui.ini", UI, &symbols).unwrap();
    let map = default
        .nodes
        .iter()
        .find(|node| node.name == "Map")
        .unwrap();
    assert!(matches!(&map.widget, Widget::Minimap(map) if map.content_insets == [0; 4]));
    for value in ["1,2,3", "-1,0,0,0", "4097,0,0,0"] {
        let invalid = UI.replace("Mask=Art\n", &format!("Mask=Art\nContentInsets={value}\n"));
        assert!(CanvasConfig::compile("ui.ini", &invalid, &symbols).is_err());
    }
}

#[test]
fn integer_min_viewport_requires_integer_mode_and_valid_dimensions() {
    let symbols = rules().symbols;
    let input = UI.replace(
        "ScaleMode=Fixed",
        "ScaleMode=Integer\nIntegerMinViewport=420,360",
    );
    let config = CanvasConfig::compile("ui.ini", &input, &symbols).unwrap();
    assert_eq!(config.integer_min_viewport, Some([420, 360]));
    let default = CanvasConfig::compile("ui.ini", UI, &symbols).unwrap();
    assert_eq!(default.integer_min_viewport, None);
    for value in ["0,360", "420,0", "65536,360", "420", "-1,360"] {
        let invalid = input.replace(
            "IntegerMinViewport=420,360",
            &format!("IntegerMinViewport={value}"),
        );
        assert!(
            CanvasConfig::compile("ui.ini", &invalid, &symbols).is_err(),
            "{value}"
        );
    }
    assert!(
        CanvasConfig::compile(
            "ui.ini",
            &input.replace("ScaleMode=Integer", "ScaleMode=Fit"),
            &symbols
        )
        .is_err()
    );
}

#[test]
fn faction_members_share_layout_unless_overridden() {
    let symbols = rules().symbols;
    let run = |mapping: &str| {
        CanvasConfig::compile("ui.ini", &UI.replace("Side1=Other", mapping), &symbols)
    };
    let config = run("Side2=Main\nFaction.Other=1,2,3").unwrap();
    for id in [1, 3] {
        assert_eq!(config.side_layouts[&id], "Other");
    }
    assert_eq!(config.side_layouts[&2], "Main");
    assert_eq!(config.layout_for_side(7), config.layouts.get("Main"));
    for invalid in [
        "Faction.Main=1,1",
        "Faction.Main=1,",
        "Faction.Main=1\nFaction.Other=1",
        "Faction.Unknown=1\nSide1=Other",
    ] {
        assert!(run(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn side_indices_are_sparse_u32_keys_with_strict_diagnostics() {
    let symbols = rules().symbols;
    let ui = UI
        .replace(
            "Side1=Other",
            "Side1=Other\nSide5=Other\nSide4294967295=Other",
        )
        .replace(
            "[UiLayout:Other]\nRoots=Side,Field",
            "[UiLayout:Other]\nWidth=900\nRoots=Side,Field",
        );
    let config = CanvasConfig::compile("ui.ini", &ui, &symbols).unwrap();
    for side in [1, 5, u32::MAX] {
        assert_eq!(config.layout_for_side(side), config.layouts.get("Other"));
    }
    for side in [0, 2, 3, 6] {
        assert_eq!(config.layout_for_side(side), config.layouts.get("Main"));
    }
    for key in ["Side", "Side-1", "Side+1", "Side1x", "Side4294967296"] {
        let invalid = UI.replace("Side1=Other", &format!("{key}=Other"));
        let error = CanvasConfig::compile("ui.ini", &invalid, &symbols).unwrap_err();
        assert_eq!((error.section.as_str(), error.line), ("UiLayouts", 3));
        assert!(error.message.contains(&format!("unknown field {key}")));
    }
    let missing = UI.replace("Side1=Other", "Side5=Missing");
    let error = CanvasConfig::compile("ui.ini", &missing, &symbols).unwrap_err();
    assert_eq!((error.section.as_str(), error.line), ("UiLayouts", 3));
    assert!(error.message.contains("unknown layout Missing"));
    let duplicate = UI.replace("Side1=Other", "Side1=Other\nSide01=Main");
    let error = CanvasConfig::compile("ui.ini", &duplicate, &symbols).unwrap_err();
    assert!(error.message.contains("duplicate side index 1"));
}

#[test]
fn after_grid_reserve_is_explicit_and_requires_a_target() {
    let symbols = rules().symbols;
    let custom = UI.replace("AfterGrid=Grid\n", "AfterGrid=Grid\nAfterGridReserve=25\n");
    let config = CanvasConfig::compile("ui.ini", &custom, &symbols).unwrap();
    let footer = config
        .nodes
        .iter()
        .find(|node| node.name == "Footer")
        .unwrap();
    assert_eq!(footer.geometry.after_grid_reserve, Some(25));
    for invalid in [
        custom.replace("AfterGrid=Grid\n", ""),
        custom.replace("AfterGridReserve=25", "AfterGridReserve=-1"),
        custom.replace("AfterGridReserve=25", "AfterGridReserve=65536"),
    ] {
        assert!(CanvasConfig::compile("ui.ini", &invalid, &symbols).is_err());
    }
}

#[test]
fn rejects_bad_references_cycles_limits_and_keeps_lines() {
    let compiled = rules();
    let missing = UI.replace("TimerStatus=Timed", "TimerStatus=Missing");
    let error = CanvasConfig::compile("bad.ini", &missing, &compiled.symbols).unwrap_err();
    assert_eq!(error.source, "bad.ini");
    assert_eq!(error.section, "UiWidget:Make");
    assert!(error.line > 0 && error.message.contains("Missing"));
    for invalid in [
        UI.replace("PitchX=63", "PitchX=0"),
        UI.replace("Max=100\nOrientation", "Max=0\nOrientation"),
        UI.replace("AfterGrid=Grid", "AfterGrid=Grid\nDock=Bottom"),
        UI.replace("Children=Controls", "Children=Controls,Controls"),
        UI.replace("Children=Controls", "Children=Side"),
        UI.replace("ScaleMode=Fixed", "ScaleMode=Magic"),
    ] {
        assert!(CanvasConfig::compile("bad.ini", &invalid, &compiled.symbols).is_err());
    }
    let optional = missing.replace(
        "Type=Button\nAction=RequestAbility(Make)",
        "Type=Button\nOptional=yes\nAction=RequestAbility(Missing)",
    );
    let config = CanvasConfig::compile("optional.ini", &optional, &compiled.symbols).unwrap();
    let node = config.nodes.iter().find(|n| n.name == "Make").unwrap();
    assert!(
        matches!(&node.widget, Widget::Button(Button { action: Action::RequestAbility(reference), .. }) if reference.id.is_none())
    );
    assert!(node.timer_status.as_ref().unwrap().id.is_none());
}

#[test]
fn image_and_palette_are_a_pair_even_with_a_fallback() {
    let compiled = rules();
    for invalid in [
        UI.replace("Palette=side.pal\n", ""),
        UI.replace("Image=picture.shp\n", ""),
    ] {
        let error = CanvasConfig::compile("ui.ini", &invalid, &compiled.symbols).unwrap_err();
        assert_eq!(error.section, "UiImage:Art");
        assert!(error.message.contains("Image and Palette"));
    }
    let fallback = UI.replace("Image=picture.shp\nPalette=side.pal\n", "");
    CanvasConfig::compile("ui.ini", &fallback, &compiled.symbols).unwrap();
    CanvasConfig::compile("ui.ini", UI, &compiled.symbols).unwrap();
}

#[test]
fn after_grid_uses_placement_dependencies_per_layout() {
    let symbols = rules().symbols;
    let shared = "[UiLayouts]\nDefault=A\nSide1=B\n\
[UiLayout:A]\nRoots=Root\n[UiLayout:B]\nRoots=Root\n\
[UiContainer:Root]\nChildren=Grid,Footer\n\
[UiWidget:Grid]\nType=SlotGrid\nPanel=Build\nCellSize=60,48\n\
[UiWidget:Footer]\nType=Image\nFallbackColor=0,0,0,255\nAfterGrid=Grid\nH=10\n";
    CanvasConfig::compile("ui.ini", shared, &symbols).unwrap();

    // Grid is inside a delayed ancestor: the ancestor requires its own descendant.
    let descendant = shared
        .replace("Children=Grid,Footer", "Children=Footer")
        .replace(
            "[UiWidget:Footer]\nType=Image\nFallbackColor=0,0,0,255\n",
            "[UiContainer:Footer]\n",
        )
        .replace("AfterGrid=Grid\n", "AfterGrid=Grid\nChildren=Grid\n");
    let error = CanvasConfig::compile("ui.ini", &descendant, &symbols).unwrap_err();
    assert_eq!(error.section, "UiContainer:Footer");
    assert_eq!(
        error.line,
        descendant
            .lines()
            .position(|line| line == "AfterGrid=Grid")
            .unwrap()
            + 1
    );
    assert!(error.message.contains("placement dependency cycle"));

    // Each subtree waits on a grid inside the other subtree.
    let cross = "[UiLayouts]\nDefault=A\n[UiLayout:A]\nRoots=L,R\n\
[UiContainer:L]\nAfterGrid=RightGrid\nChildren=LeftGrid\n\
[UiContainer:R]\nAfterGrid=LeftGrid\nChildren=RightGrid\n\
[UiWidget:LeftGrid]\nType=SlotGrid\nPanel=Build\nCellSize=60,48\n\
[UiWidget:RightGrid]\nType=SlotGrid\nPanel=Build\nCellSize=60,48\n";
    let error = CanvasConfig::compile("ui.ini", cross, &symbols).unwrap_err();
    assert!(error.message.contains("placement dependency cycle"));
    assert!(
        error.line
            == cross
                .lines()
                .position(|line| line == "AfterGrid=RightGrid")
                .unwrap()
                + 1
            || error.line
                == cross
                    .lines()
                    .position(|line| line == "AfterGrid=LeftGrid")
                    .unwrap()
                    + 1
    );
}

#[test]
fn dialog_uses_layout_colors_without_recoloring_the_shared_art() {
    let rules = rules();
    let parse = |s: &str| {
        CanvasConfig::compile(
            "test",
            &UI.replace(
                "[UiLayout:Main]",
                &format!("[UiLayout:Main]\nDialogButton=Art\n{s}"),
            ),
            &rules.symbols,
        )
    };
    let theme = parse("DialogAccent=152,58,211,255\nDialogHighlight=224,177,255,255").unwrap();
    let dialog = &theme.layouts["Main"].dialog;
    assert_eq!(
        dialog.button.as_ref().unwrap().accent,
        Some([152, 58, 211, 255])
    );
    assert_eq!(dialog.highlight, Some([224, 177, 255, 255]));
    assert!(theme.images["Art"].accent.is_none());
    for bad in [
        "DialogAccent=256,0,0,255",
        "DialogHighlight=1,2,3",
        "DialogAccent=1,2,,4",
    ] {
        assert!(parse(bad).is_err());
    }
    let art = |s: &str| {
        CanvasConfig::compile(
            "test",
            &UI.replace("[UiImage:Art]", &format!("[UiImage:Art]\n{s}")),
            &rules.symbols,
        )
    };
    assert!(art("Accent=152,58,211,255\nAccentFrom=255,0,0").is_ok());
    assert!(art("Accent=152,58,211,255\nAccentFrom=22,22,22").is_err());
    assert!(art("AccentFrom=255,0,0").is_err());
}
