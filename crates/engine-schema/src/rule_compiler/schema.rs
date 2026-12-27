// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::Kind;
pub fn kind(s: &str) -> Option<Kind> {
    Some(match s {
        "ValueExpr" => Kind::ValueExpr,
        "Status" => Kind::Status,
        "ElevationModel" => Kind::ElevationModel,
        "Pathfinding" => Kind::Pathfinding,
        "FogOfWar" => Kind::FogOfWar,
        "Diplomacy" => Kind::Diplomacy,
        "SurfaceSpan" => Kind::SurfaceSpan,
        "SurfaceLink" => Kind::SurfaceLink,
        "Tag" => Kind::Tag,
        "Counter" => Kind::Counter,
        "Entity" => Kind::Entity,
        "Event" => Kind::Event,
        "Condition" => Kind::Condition,
        "Effect" => Kind::Effect,
        "Ability" => Kind::Ability,
        "Filter" => Kind::Filter,
        "SearchArea" => Kind::SearchArea,
        "UiBinding" => Kind::UiBinding,
        "CastStep" => Kind::CastStep,
        "DataLink" => Kind::DataLink,
        "QueueManager" => Kind::QueueManager,
        "UiButton" => Kind::UiButton,
        "Locomotor" => Kind::Locomotor,
        "UiSlot" => Kind::UiSlot,
        "Armor" => Kind::Armor,
        "Warhead" => Kind::Warhead,
        "CellField" => Kind::CellField,
        "TileEffect" => Kind::TileEffect,
        "TileResource" => Kind::TileResource,
        "CellPlacement" => Kind::CellPlacement,
        "CellQuery" => Kind::CellQuery,
        _ => return None,
    })
}

/// A denied name is never parsed. It cannot be reintroduced by a preset.
pub(super) fn retired_name(host: &str, key: &str) -> bool {
    match host {
        "QueueManager" => matches!(key, "Mode" | "Service.Replace"),
        "CastStep" => key == "Range",
        "Pathfinding" => matches!(
            key,
            "SearchClosure" | "DirectionTiebreak" | "RouteAroundSearchBudget"
        ),
        "Entity" => matches!(
            key,
            "Components"
                | "WeaponSlot"
                | "Collider.Enabled"
                | "Placement.ProviderTag"
                | "RouteCycle.SortieRadius"
        ),
        "Locomotor" => matches!(
            key,
            "Speed"
                | "MinSpeed"
                | "Acceleration"
                | "Deceleration"
                | "TurnRate"
                | "AngularTurns"
                | "Trajectory"
                | "Height"
                | "BallisticAim"
                | "CarryOverResidual"
                | "SubCellSlots"
        ),
        _ => false,
    }
}

/// Native host keys accepted by the current compiler.
pub(super) fn host_fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "Entity" => &[
            "Abilities",
            "Attachment.Offset",
            "Attachment.Foreign",
            "Attachment.Exclusive",
            "RouteCycle.Resources",
            "RouteCycle.SourceFilter",
            "RouteCycle.SourceSignal",
            "RouteCycle.Counters",
            "RouteCycle.DepotFilter",
            "RouteCycle.DepotLink",
            "RouteCycle.SearchRadius",
            "RouteCycle.ReturnEmpty",
            "RouteCycle.RescanAfterUnload",
            "RouteCycle.RecallTag",
            "RouteCycle.Signal",
            "RouteCycle.Period",
            "RouteCycle.AutoStart",
            "RouteCycle.ResumeOnIdleGuard",
            "RouteCycle.DockOffset",
            "RouteCycle.ReverseApproach",
            "RouteCycle.LoadTicks",
            "RouteCycle.UnloadTicks",
            "RouteCycle.ContinueRadius",
            "RouteCycle.SharedCapacity",
            "RouteCycle.MixResources",
            "RouteCycle.ReturnMotion",
            "RouteCycle.TransferRange",
            "Blueprint",
            "Assist.Area",
            "Assist.Depth",
            "Assist.SourceAbility",
            "Assist.WhileCharging",
            "Assist.Cooldown",
            "Assist.Interval",
            "AttackMove.Pursue",
            "Targeting.TrackBody",
            "Targeting.Acquire",
            "Aim.InitialFacing",
            "Aim.TurnRate",
            "Aim.Tolerance",
            "Aim.HoldFrames",
            "Aim.ReturnRate",
            "ProductionLimit",
            "ProductionRequiresPlacement",
            "Placement.Range",
            "Placement.ProviderFilter",
            "Collider.Height",
            "Collider.LinkedSurface",
            "Container.Capacity",
            "Container.FireFromHost",
            "Container.AlternateFire",
            "Container.NestedFire",
            "Container.PlatformFire",
            "Container.FireBlockedBy",
            "Container.RangeBonus",
            "Container.DamageMultiplier",
            "Container.CountBySize",
            "Container.SizeLimit",
            "Container.MaxDepth",
            "Container.SlingCapacity",
            "Container.SlingSizeLimit",
            "Container.SlingRange",
            "Container.SlingRequireTags",
            "Container.SlingOffset",
            "Muzzle.FireFLH",
            "Muzzle.WorldOffset",
            "AlternateFLH0",
            "AlternateFLH1",
            "AlternateFLH2",
            "AlternateFLH3",
            "AlternateFLH4",
            "CargoSize",
            "ExitSurfaces",
            "Counters",
            "Events",
            "Footprint",
            "Footprint.Surfaces",
            "Footprint.Passable",
            "Service.Slots",
            "Service.StartDelay",
            "Service.Period",
            "Service.Pulse",
            "Service.CompleteCondition",
            "Footprint.Adjacent",
            "Locomotor",
            "OccupiesCell",
            "Statuses",
            "SubCellSlots",
            "Tags",
            "Threat.Range",
            "Threat.Strength",
            "ThreatAvoidanceCoefficient",
            "UiBindings",
            "Visibility.DetectorArea",
            "Visibility.DetectorTag",
            "Visibility.HiddenTag",
            "Vision.Radius",
            "Vision.Public",
            "Vision.Sensors",
            "Vision.IdentityRadius",
            "Vision.IntentRadius",
            "Visibility.Intent",
            "Vision.ActiveCondition",
            "Visibility.StationaryOnly",
            "Visibility.ManualAttack",
            "Visibility.IdentityDetectorTag",
            "Visibility.ExposedTag",
            "Visibility.BlinkTag",
            "Vitality.Armor",
            "Vitality.MaxHP",
            "AutoNameTag",
        ],
        "Ability" => &[
            "Subject",
            "GrantTag",
            "Dispatch",
            "Burst",
            "BurstDelay",
            "Sustain.Area",
            "RangeElevation",
            "Sustain.Key",
            "Sustain.Period",
            "CastSteps",
            "ChargeCondition",
            "ChargeTime",
            "ChargeModifier",
            "ProductPlacement",
            "Cooldown",
            "CooldownKey",
            "Cost",
            "CostMode",
            "CostScope",
            "CostScale",
            "DataLink",
            "Effects",
            "EjectEffect",
            "ProduceEntity",
            "QueueManager",
            "SearchArea",
            "SelectCondition",
            "StartCondition",
            "AbandonWhen",
            "PublicActivation",
            "TargetFilter",
            "TriggerMode",
        ],
        "Effect" => &["Op", "Sequence", "Set"],
        "Event" => &[
            "Event",
            "Condition",
            "Effect",
            "Global",
            "Order",
            "Watch.Scope",
            "Watch.House",
            "Watch.Rect",
            "Watch.Surface",
            "Watch.Filter",
            "Watch.Edge",
            "Watch.Hold",
            "Watch.Initial",
            "Watch.Enabled",
            "Watch.Disable",
            "Watch.Limit",
            "Watch.Quota",
            "Watch.Cooldown",
            "Watch.Until",
            "Watch.RetryDelay",
            "Watch.Retries",
        ],
        "Locomotor" => &[
            "AccelFraction",
            "ApproachAlignment",
            "ApproachTolerance",
            "ArcTimeScale",
            "BlockedByTags",
            "BlockedByTerrain",
            "Bounce.Count",
            "Bounce.Restitution",
            "Bounce.Loss",
            "Bounce.MinSpeed",
            "BrakeFloor",
            "BrakeFraction",
            "CirclingRadius",
            "ClimbHeight",
            "ClimbPitch",
            "CornerArc",
            "CornerArcCut",
            "CornerArcRadius",
            "CornerSpeedFactor",
            "RideHeight",
            "RideAcceleration",
            "RideDamping",
            "StraightFactor",
            "RecoveryDistancePerTick",
            "MinimumRecovery",
            "ClearanceAhead",
            "ClearanceSource",
            "DepartureFraction",
            "BlendDescent",
            "DescentProbe",
            "DescentRatio",
            "DownhillSpeedFactor",
            "Drag",
            "ExpireOnTargetLoss",
            "FlightGuidance",
            "FlightTime",
            "FollowupOffsets",
            "Gravity",
            "GroundContact",
            "GroundReachDelay",
            "Homing",
            "HomingAltitude",
            "HomingDelay",
            "InitialAim",
            "LandingRadius",
            "LaunchDelay",
            "LaunchLink",
            "LaunchOffset",
            "LaunchPivot",
            "LaunchVelocity",
            "VelocitySpread",
            "LeadFactor",
            "Lifetime",
            "LifetimeMax",
            "Drift.Interval",
            "Drift.Chance",
            "Drift.Step",
            "LiftRate",
            "MaxFallSpeed",
            "MinSpeedPerTick",
            "MirrorBurst",
            "InheritFirepower",
            "Mode",
            "MoveWhileTurningAngle",
            "NavClearance",
            "PassRadius",
            "PreferredHeight",
            "ReachTolerance",
            "ReentryAlignment",
            "ReentryDistance",
            "RaiseRate",
            "RestPitch",
            "Scatter",
            "SlowdownDistance",
            "SpeedByLand",
            "SpeedPerTick",
            "SteeringGain",
            "Surfaces",
            "TerrainStep",
            "Thrust",
            "TiltDelay",
            "TurnSpeed",
            "UphillSpeedFactor",
        ],
        _ => return None,
    })
}

#[test]
fn native_host_field_inventory_covers_each_active_name_once() {
    let inventory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/reference/native-fields.md");
    let text = std::fs::read_to_string(inventory).unwrap();
    let mut expected = ["Entity", "Ability", "Locomotor", "Effect", "Event"]
        .into_iter()
        .flat_map(|host| {
            host_fields(host)
                .unwrap()
                .iter()
                .map(move |field| format!("{host}.{field}"))
        })
        .collect::<Vec<_>>();
    let mut actual = Vec::new();
    for line in text.lines().filter_map(|s| s.strip_prefix("| `")) {
        let (key, fields) = line.split_once("` | ").unwrap();
        let fields = fields
            .strip_suffix(" |")
            .unwrap()
            .split(" | ")
            .collect::<Vec<_>>();
        assert!(
            fields.len() == 3 && fields.iter().all(|f| !f.trim().is_empty()),
            "{key}"
        );
        if !key.starts_with("QueueManager.") {
            actual.push(key.to_owned());
        }
    }
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}
