// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Capture a reproducible simulation prefix and the exact composed redraw.
use crate::{
    Camera,
    geometry::{Geometry, StaticGeometry},
    session::SessionHost,
};
use engine_render_proto::{Handle, RenderFramePacket};
use engine_schema::{
    Compilation, RuleKind,
    vrules::{StripMode, export_runtime_rules},
};
use engine_sim::{DebugLease, EntityId};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    error::Error,
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (seconds / 86400) as i64;
    // Proleptic Gregorian UTC date from Unix days.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let day_seconds = seconds % 86400;
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        day_seconds / 3600,
        day_seconds / 60 % 60,
        day_seconds % 60
    )
}

fn create_directory(frame: u64) -> io::Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    let root = std::env::var_os("VERA_BUG_DIR")
        .map(PathBuf::from)
        .map(|p| if p.is_absolute() { p } else { cwd.join(p) })
        .unwrap_or_else(|| {
            cwd.ancestors()
                .find(|path| path.join("Cargo.toml").is_file() && path.join("target").is_dir())
                .map_or_else(
                    || cwd.join("bug-reports"),
                    |path| path.join("target/bug-reports"),
                )
        });
    fs::create_dir_all(&root)?;
    let name = format!("{}-frame{frame}", timestamp());
    for suffix in 0..10000 {
        let dir = root.join(if suffix == 0 {
            name.clone()
        } else {
            format!("{name}-{suffix}")
        });
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "cannot allocate a unique report directory",
    ))
}

fn lease(value: Option<DebugLease>, map: Option<&engine_map::StaticMap>) -> Value {
    value.map_or(
        Value::Null,
        |v| json!({"cell":[v.cell.x,v.cell.y],"surface":v.surface,"height":map.and_then(|m| m.surface_cell(engine_map::SurfaceNode {cell:v.cell,surface:engine_map::SurfaceId(v.surface)})).map(|t| t.height),"subcell":v.subcell}),
    )
}

pub struct Screenshot {
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

pub struct Report {
    pub path: PathBuf,
    pub screenshot_warning: Option<String>,
}

/// Bound the readback extent, retaining the same projected framing.
pub fn capture_camera(camera: &Camera) -> Result<Camera, String> {
    let [width, height] = camera.size;
    if !width.is_finite() || !height.is_finite() || width < 1.0 || height < 1.0 {
        return Err("invalid window size for screenshot".into());
    }
    let scale = (4096.0 / width.max(height)).min(1.0);
    let mut bounded = *camera;
    bounded.size = [
        (width * scale).round().max(1.0),
        (height * scale).round().max(1.0),
    ];
    bounded.zoom *= scale;
    Ok(bounded)
}

pub fn capture(
    camera: &Camera,
    terrain: &StaticGeometry,
    geometry: &mut Geometry<'_>,
    cycle: Option<crate::gpu::TerrainPhase>,
) -> Result<Screenshot, String> {
    let bounded = capture_camera(camera)?;
    let clip = geometry.world_clip;
    if let Some((rect, end)) = clip {
        let sx = bounded.size[0] / camera.size[0];
        let sy = bounded.size[1] / camera.size[1];
        geometry.world_clip = Some((
            [rect[0] * sx, rect[1] * sy, rect[2] * sx, rect[3] * sy],
            end,
        ));
    }
    let result = pollster::block_on(crate::gpu::render_offscreen_cycle(
        &bounded, terrain, geometry, cycle,
    ));
    geometry.world_clip = clip;
    let rgba = result.map_err(|error| error.to_string())?;
    Ok(Screenshot {
        size: [bounded.size[0] as u32, bounded.size[1] as u32],
        rgba,
    })
}

pub(super) fn state(
    host: &SessionHost,
    camera: &Camera,
    selected: &BTreeSet<Handle>,
    previous: &RenderFramePacket,
    current: &RenderFramePacket,
) -> Value {
    let sim = host.sim();
    let map_view = sim.debug_navigation_map();
    let (rules, map) = host.scenario_fingerprints();
    let entities: Vec<_> = selected.iter().filter_map(|handle| {
        let id = EntityId::from_wire(handle.0)?;
        let pose = sim.spatial_pose(id)?;
        let pos = pose.position;
        let template = sim.template(id)?;
        let name = host.symbols().iter().find(|s| s.kind == RuleKind::Entity && s.id == template.0).map(|s| s.name.as_str());
        let view = sim.debug_movement(id)?;
        let displacement = if previous.frame.checked_add(1) == Some(current.frame) {
            previous.entities.iter().find(|e| e.handle == *handle).zip(current.entities.iter().find(|e| e.handle == *handle)).and_then(|(a,b)| {
                (a.teleport_seq == b.teleport_seq).then(|| [b.x.saturating_sub(a.x), b.y.saturating_sub(a.y), b.z.saturating_sub(a.z)])
            })
        } else { None };
        let speed = displacement.map(|d| ((d[0] as f64).hypot(d[1] as f64).hypot(d[2] as f64))/4294967296.0);
        let arc = view.arc.map(|a| json!({"start_q32":[a.start.x.to_bits(),a.start.y.to_bits()],"control_q32":[a.control.x.to_bits(),a.control.y.to_bits()],"end_q32":[a.end.x.to_bits(),a.end.y.to_bits()],"progress_q32":a.progress}));
        let path: Vec<_> = view.path.iter().map(|step| json!({"cell":[step.node.cell.x,step.node.cell.y],"surface":step.node.surface.0,"height":map_view.and_then(|m| m.surface_cell(step.node)).map(|t| t.height),"via_link":step.via_link})).collect();
        let goal_height = view.goal.and_then(|node| map_view.and_then(|m| m.surface_cell(node)).map(|t| t.height));
        Some(json!({"id":handle.0,"template":name,"position_q32":[pos.x.to_bits(),pos.y.to_bits()],"z_q32":pose.z.to_bits(),"surface":pose.surface_id,"facing":sim.facing(id),"speed_cells_per_frame":speed,"displacement_q32":displacement,"velocity_q32":view.velocity_q32,"ground_speed_fraction_q32":view.ground_speed_fraction,"path":path,"arc":arc,"goal":view.goal.map(|node| [node.cell.x,node.cell.y]),"goal_surface":view.goal.map(|node| node.surface.0),"goal_height":goal_height,"occupied":lease(view.occupied,map_view),"reserved":lease(view.reserved,map_view),"order":view.order}))
    }).collect();
    let x = camera.center[0] / crate::HALF_WIDTH;
    let y = camera.center[1] / crate::HALF_HEIGHT;
    json!({"frame":sim.frame(),"git":env!("VERA_GIT_HASH"),"state_hash":format!("{:016x}",sim.state_hash()),"rules_fingerprint":format!("{rules:016x}"),"map_fingerprint":format!("{map:016x}"),"camera":{"projected_center":camera.center,"ground_plane_world_center":[(x+y)/2.0,(y-x)/2.0],"zoom":camera.zoom},"selected":entities})
}

pub fn write(
    host: &SessionHost,
    camera: &Camera,
    selected: &BTreeSet<Handle>,
    previous: &RenderFramePacket,
    current: &RenderFramePacket,
    screenshot: Result<Screenshot, String>,
    spawn: Option<&(Vec<u8>, Vec<u8>)>,
) -> Result<Report, Box<dyn Error>> {
    if !host.recording_enabled() {
        return Err("本局未开启后台录像，无法导出完整回放".into());
    }
    let replay = host.snapshot_recording()?;
    let compilation = Compilation {
        rules: host.rules().clone(),
        symbols: host.symbols().clone(),
    };
    let rules = export_runtime_rules(&compilation, StripMode::Bindings)?;
    let mut state = state(host, camera, selected, previous, current);
    let dir = create_directory(host.sim().frame())?;
    let result = (|| -> Result<Option<String>, Box<dyn Error>> {
        replay.write_file(dir.join("session.vareplay"))?;
        fs::write(dir.join("runtime.vrules"), rules)?;
        crate::app::bundle::write_map(&dir.join("map.vamap"), host.map())?;
        if let Some((ini, map)) = spawn {
            fs::write(dir.join("spawn.ini"), ini)?;
            fs::write(dir.join("spawnmap.ini"), map)?;
        }
        let image = screenshot.and_then(|image| {
            let output = (|| -> Result<(), Box<dyn Error>> {
                let file = fs::File::create(dir.join("screenshot.png"))?;
                let mut encoder = png::Encoder::new(file, image.size[0], image.size[1]);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                encoder.write_header()?.write_image_data(&image.rgba)?;
                Ok(())
            })();
            output
                .map(|()| image.size)
                .map_err(|error| error.to_string())
        });
        let warning = match image {
            Ok(size) => {
                state["screenshot"] =
                    json!({"status":"saved", "size":size, "original_size":camera.size});
                (size != [camera.size[0] as u32, camera.size[1] as u32])
                    .then(|| format!("screenshot scaled to {}x{}", size[0], size[1]))
            }
            Err(error) => {
                let path = dir.join("screenshot.png");
                let cleanup = if path.exists() {
                    fs::remove_file(path).err()
                } else {
                    None
                };
                let detail = cleanup.map_or(error.clone(), |e| {
                    format!("{error}; incomplete PNG could not be removed: {e}")
                });
                state["screenshot"] =
                    json!({"status":"failed", "error":detail, "original_size":camera.size});
                Some(format!("screenshot unavailable: {detail}"))
            }
        };
        fs::write(dir.join("state.json"), serde_json::to_vec_pretty(&state)?)?;
        Ok(warning)
    })();
    let screenshot_warning = match result {
        Ok(warning) => warning,
        Err(error) => {
            // This unique directory was created by this attempt, so removing it cannot
            // remove an earlier report. Preserve the failure if cleanup itself fails.
            if let Err(cleanup) = fs::remove_dir_all(&dir) {
                return Err(io::Error::other(format!(
                    "{error}; cannot remove incomplete report {}: {cleanup}",
                    dir.display()
                ))
                .into());
            }
            return Err(error);
        }
    };
    Ok(Report {
        path: dir,
        screenshot_warning,
    })
}
