// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::ui_canvas::*;
use engine_schema::compile_ini;

fn rules() -> engine_schema::Compilation {
    compile_ini(
        "rules",
        "[Counter:Money]\nScope=House\nMin=0\nMax=100\nInitial=10\n\
        [Entity:Unit]\n[Ability:Make]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,Unit,true)\n\
        [UiPanel:Build]\n[Condition:Ready]\nOp=Cond_Always\n[Status:Timed]\nDuration=5\n",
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
