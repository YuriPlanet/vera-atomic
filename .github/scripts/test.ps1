# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only

param(
    [ValidateSet('ci', 'gpu', 'retail', 'scale')]
    [string] $Tier = 'ci',
    [string] $Binary,
    [string] $OutputDirectory,
    [ValidateSet('default', 'objects', 'fog', 'm54')] [string] $Suite = 'default',
    [switch] $IncludeFont
)

$ErrorActionPreference = 'Stop'
$workspaceRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$gpu = @(
    'mobile_parts_and_static_occluder_match_gpu_picking',
    'twenty_thousand_cold_slope_support_cpu',
    'smudge_respects_observer_fog_pixels',
    'smudge_ground_batch_shows_stage_and_stays_below_units',
    'smudge_follows_ramp_depth_and_later_terrain_covers_it',
    'water_palette_rotation_preserves_land_and_terrain_batch',
    'world_beam_is_clipped_per_fragment_by_shroud',
    'radiation_ground_covers_low_and_high_ramp_points',
    'styled_beam_modes_render_and_fade',
    'world_effect_depth_interpolates_along_long_segment',
    'transient_light_changes_terrain_pixels_and_expiry_restores_them',
    'trail_pixels_fade_and_obey_world_clip',
    'twenty_thousand_water_and_smudges_gpu_ab',
    'twenty_thousand_beam_impact_and_trail_gpu_abba',
    'configured_overlay_obeys_world_depth_on_gpu',
    'unexplored_overlay_anchor_cannot_leak_into_visible_neighbor_on_gpu',
    'fog_placeholder_entity_uses_world_pipeline',
    'fog_edge_images_and_unexplored_pixels',
    'twenty_thousand_visible_entities_with_fog_gpu_profile',
    'fog_world_terrain_sprite_and_hud_pixels',
    'minimap_fog_and_offline_gpu_pixels',
    'twenty_thousand_visible_entities_gpu_profile',
    'synthetic_sidebar_offscreen', 'presentation_effects_render_offscreen',
    'anytown_synthetic_effect_image', 'building_zshape_raster_and_pick_choose_the_same_owner_at_each_pixel',
    'reload_stages_a_fresh_material_budget_and_retains_cache_on_failure',
    'world_is_clipped_but_later_hud_is_not', 'fractional_fit_world_and_sidebar_share_the_same_pixel',
    'bounded_world_geometry_keeps_the_hud_visible', 'world_sprites_are_clipped_with_the_same_boundary',
    'overlay_texture_respects_transparency_clip_and_vector_order',
    'sidebar_and_footprint_overlay_world_in_order',
    'terrain_sprite_and_alpha_obey_same_pixel_depth_for_pick_and_draw',
    'transparent_pick_matches_gpu_blend_order_and_depth_tests',
    'darken_multiplies_masked_destination_and_respects_depth',
    'animation_opacity_sort_and_depth_are_independent',
    'flat_and_tiled_animations_draw_bounded_columns_offscreen',
    'materials_evict_idle_frames_but_keep_the_whole_current_draw',
    'terrain_and_sprite_apply_independent_intensity_and_tint',
    'empty_world_clears_to_opaque_black',
    'authored_tile_shadow_darkens_receiving_terrain_on_gpu',
    'ground_shadow_darken_survives_terrain_depth_and_respects_hull_depth',
    'projected_voxel_ground_slope_and_air_masks_darken_offscreen',
    'voxel_diffuse_and_highlight_pixels_render_offscreen',
    'projectile_velocity_pose_changes_drawn_pixels_offscreen',
    'configured_infantry_and_projectile_masks_darken_at_ground_on_gpu',
    'surface_effect_is_composited_beneath_transparent_and_opaque_sprites',
    'fractional_zoom_uses_the_same_tile_pixels_as_cpu_picking',
    'cameo_midtones_round_trip_through_srgb_texture',
    'translucent_mask_darkens_the_icon_without_replacing_its_color'
)
$retail = @(
    'retail_pack_resources_do_not_cover_moving_units_or_steal_picks',
    'retail_slope_voxels_keep_every_opaque_body_pixel',
    'retail_voxel_is_occluded_by_high_cliff_and_building',
    'alamo_overlay_inventory',
    'retail_smudge_body_frames_draw_in_each_theater',
    'retail_anytown_overlay_inventory',
    'fog_demo_retail_ghost_pixels_and_reobserve',
    'retail_shroud_and_fog_masks_decode_through_visual_assets',
    'sandbox_fixed_camera_visual_states',
    'sandbox_shadow_sources_resolve_without_copying_assets',
    'retail_anytown_complete_match_with_gpu_profile', 'retail_classic_skirmish_effect_image', 'retail_skirmish_pack_canvas_countries',
    'anytown_mineral_sources_have_one_body_and_one_shadow', 'retail_units_render_in_anytown',
    'classic_retail_resources_and_cameo_assets_decode_headlessly',
    'oil_demo_visual_assets_decode_from_the_supplied_installation',
    'actual_anytown_preserves_mapped_deposits_and_scenery', 'retail_anytown_raw_records',
    'retail_anytown_art_and_anchors', 'retail_anytown_ramp_overlap_matches_picking',
    'owned_retail_audio_decodes_without_opening_a_device', 'sandbox_declared_audio_decodes_without_opening_a_device', 'skirmish_pack_audio_decodes_without_opening_a_device', 'skirmish_pack_loads_retail_visuals_when_assets_available', 'retail_samples_decode_from_the_retail_asset_stack', 'synthetic_and_retail_scenario_terrain_are_identical', 'sandbox_map_gpu_depth_agrees_with_sprite_picking'
)
$font = @('cjk_font_rasterizes_distinct_characters')
$scale = @('full_world_transform_reuses_storage_and_external_id_slots')

function Invoke-Native([string] $Command, [string[]] $Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command failed with exit code $LASTEXITCODE" }
}

function Invoke-IgnoredTests {
    $entries = @{}
    foreach ($kind in @('gpu', 'retail', 'font', 'scale')) {
        foreach ($name in (Get-Variable -Name $kind -ValueOnly)) {
            if ($entries.ContainsKey($name)) { throw "Duplicate ignored test classification: $name" }
            $entries[$name] = $kind
        }
    }
    $json = & cargo test --workspace --locked --no-run --message-format=json
    if ($LASTEXITCODE -ne 0) { throw 'cargo test --no-run failed' }
    $executables = @($json | ForEach-Object {
        $item = $_ | ConvertFrom-Json
        if ($item.reason -eq 'compiler-artifact' -and $item.profile.test -and $item.executable) { $item.executable }
    } | Select-Object -Unique)
    $seen = @{}
    $runs = @()
    foreach ($exe in $executables) {
        $listing = & $exe --list --ignored
        if ($LASTEXITCODE -ne 0) { throw "Could not list ignored tests: $exe" }
        $selected = @()
        foreach ($line in $listing) {
            if ($line -notmatch '^(.+): test$') { continue }
            $fullName = $Matches[1]
            $name = ($fullName -split '::')[-1]
            if (!$entries.ContainsKey($name)) { throw "Unclassified ignored test: $fullName ($exe)" }
            $seen[$name] = $true
            if ($entries[$name] -eq $Tier -or ($IncludeFont -and $entries[$name] -eq 'font')) {
                $selected += $fullName
            }
        }
        if ($selected.Count) { $runs += @{ exe = $exe; names = $selected } }
    }
    foreach ($name in $entries.Keys) {
        if (!$seen.ContainsKey($name)) { throw "Classified ignored test not found: $name" }
    }
    if (!$runs.Count) { throw "No ignored tests selected for $Tier" }
    $savedArtifacts = $env:VERA_TEST_ARTIFACT_DIR
    $captureRoot = if ($savedArtifacts) { Join-Path $savedArtifacts ("$Tier-" + [guid]::NewGuid().ToString('N')) }
    try {
        foreach ($run in $runs) {
            if ($captureRoot) {
                $env:VERA_TEST_ARTIFACT_DIR = Join-Path $captureRoot ([IO.Path]::GetFileNameWithoutExtension($run.exe))
                New-Item -ItemType Directory -Force -Path $env:VERA_TEST_ARTIFACT_DIR | Out-Null
            }
            Invoke-Native $run.exe (@('--ignored', '--exact', '--nocapture', '--test-threads=1') + $run.names)
        }
    } finally { $env:VERA_TEST_ARTIFACT_DIR = $savedArtifacts }
}

Push-Location -LiteralPath $workspaceRoot
try {
    switch ($Tier) {
        'ci' {
            # Captures can request GPU work inside otherwise headless tests.
            $savedArtifacts = $env:VERA_TEST_ARTIFACT_DIR
            try {
                Remove-Item Env:VERA_TEST_ARTIFACT_DIR -ErrorAction SilentlyContinue
                & "$PSScriptRoot/check.ps1"
                if ($LASTEXITCODE -ne 0) { throw "Workspace checks failed with exit code $LASTEXITCODE" }
            } finally { $env:VERA_TEST_ARTIFACT_DIR = $savedArtifacts }
            $dependencies = & cargo tree --locked -p engine-client --no-default-features --features app --edges normal --prefix none
            if ($LASTEXITCODE -ne 0) { throw 'cargo tree failed' }
            if ($dependencies -match '^(wgpu(?:-[^ ]+)?|winit|cpal|alsa(?:-sys)?) ') { throw 'Headless build includes interactive dependencies' }
            Invoke-Native cargo @('build', '--locked', '-p', 'engine-client', '--no-default-features', '--features', 'app', '--bin', 'vera-headless')
            $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
            $headless = Join-Path $targetDir ('debug/vera-headless' + $(if ($IsWindows) { '.exe' }))
            $temp = Join-Path ([IO.Path]::GetTempPath()) ('vera-test-' + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Path $temp | Out-Null
            try {
                $sandboxReplay = Join-Path $temp 'yr-sandbox.vareplay'
                Invoke-Native $headless @('run', '--scenario', 'yr-sandbox', '10')
                Invoke-Native $headless @('record', '--scenario', 'yr-sandbox', $sandboxReplay, '10')
                Invoke-Native $headless @('verify', '--scenario', 'yr-sandbox', $sandboxReplay)
                foreach ($scenario in 'movement-lifecycle', 'combat') {
                    $replay = Join-Path $temp "$scenario.vareplay"
                    Invoke-Native $headless @('record', '--suite', $scenario, $replay)
                    Invoke-Native $headless @('verify', '--suite', $scenario, $replay)
                }
            } finally {
                foreach ($name in 'yr-sandbox.vareplay', 'movement-lifecycle.vareplay', 'combat.vareplay') {
                    Remove-Item -LiteralPath (Join-Path $temp $name) -Force -ErrorAction SilentlyContinue
                }
                Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
            }
        }
        'gpu' { Invoke-IgnoredTests }
        'retail' {
            if (!$env:VERA_ASSET_ROOT -or ![IO.Path]::IsPathFullyQualified($env:VERA_ASSET_ROOT) -or !(Test-Path -LiteralPath $env:VERA_ASSET_ROOT -PathType Container)) {
                throw 'VERA_ASSET_ROOT must name an existing absolute retail asset directory'
            }
            Invoke-IgnoredTests
        }
        'scale' {
            if (!$Binary -or !$OutputDirectory) { throw 'Scale runs require -Binary and -OutputDirectory; use the remote workflow for 20,000-entity acceptance.' }
            if ($Suite -eq 'default' -and (Test-Path -LiteralPath (Join-Path $OutputDirectory 'transform.log'))) {
                throw 'Scale artifact already exists: transform.log'
            }
            & "$PSScriptRoot/run-m2-scale.ps1" -Binary $Binary -OutputDirectory $OutputDirectory -Suite $Suite
            if ($Suite -eq 'default') {
                & cargo test --release --locked -p engine-sim --test topology_and_objects suite::topology_write_conflicts::full_world_transform_reuses_storage_and_external_id_slots -- --ignored --exact --nocapture | Tee-Object -FilePath (Join-Path $OutputDirectory 'transform.log')
                if ($LASTEXITCODE -ne 0) { throw "Scale transformation test failed with exit code $LASTEXITCODE" }
            }
        }
    }
} finally { Pop-Location }
