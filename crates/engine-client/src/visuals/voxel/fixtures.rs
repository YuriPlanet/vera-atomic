// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Synthetic and local retail poses for cross-backend pixel tests.
use crate::{
    sprite::SpriteFrame,
    visuals::voxel::{
        self, LightingMode, Model, Paint, Plan, Receiver, ShadowSlope, VoxelImage, pose::VoxelPose,
    },
};
use engine_assets::{
    ArchiveSource,
    hva_file::HvaFile,
    pal_file::Palette,
    vpl_file::VplFile,
    vxl_file::{VxlFile, VxlLimb, VxlVoxel},
};
use std::sync::Arc;

pub(crate) struct Sample {
    model: Arc<Model>,
    hva: HvaFile,
    lighting: VplFile,
}

impl Sample {
    fn frame(&self, n: u32, pose: Option<VoxelPose>, mask: Option<Receiver>) -> Arc<SpriteFrame> {
        let plan = Plan::prepare(
            self.model.as_ref(),
            &self.hva,
            n % self.hva.frame_count,
            (n * 2048) as u16,
            pose,
            mask,
        )
        .unwrap();
        let img = VoxelImage {
            model: self.model.clone(),
            offset: [plan.origin[0] - 2, plan.origin[1] + 3],
            plan,
            paint: mask.is_none().then(|| {
                Box::new(Paint {
                    palette: Palette::from_rgb(|i| [i, 255 - i, i.wrapping_mul(17)]),
                    lighting: match n % 4 {
                        0 => None,
                        1 => Some((self.lighting.clone(), LightingMode::Flat)),
                        2 => Some((self.lighting.clone(), LightingMode::Diffuse)),
                        _ => Some((self.lighting.clone(), LightingMode::BlinnPhong)),
                    },
                    bias: -3.,
                    mount: (n % 5 == 2).then(crate::visuals::building_depth::Mount::fixture),
                    gradient: match n % 5 {
                        1 => voxel::Gradient::Flat,
                        2 => voxel::Gradient::Mounted,
                        _ => voxel::Gradient::Vertical,
                    },
                })
            }),
        };
        let frame = SpriteFrame::from_voxel(img)
            .unwrap()
            .with_world_depth(mask.is_none(), false);
        Arc::new(if mask.is_some() {
            frame.with_projected_shadow()
        } else {
            frame
        })
    }

    pub(crate) fn frames(&self, count: u32) -> Vec<Arc<SpriteFrame>> {
        let mut frames = Vec::new();
        for n in 0..count {
            let mut p = VoxelPose::flat((n * 2816) as u16);
            if n >= 2 {
                p.pitch = -2048;
                p.roll = 1536;
                p.body_yaw = 2473;
                p.body_rock = [-368, 921];
                p.turret_offset = [-3, 1, 2];
                p.barrel_pivot = [4, -1, 2];
                p.scale_pivot = [2, 3, -1];
                p.scale_percent = 114;
                p.ground_gradient = [1220, -2379];
            }
            let receiver = Receiver {
                index: n as usize % self.model.file().limbs.len(),
                slope: ShadowSlope::from_ramp(Some((n % 17) as u8)),
                scale: if n % 2 != 0 { 0.7 } else { 1. },
            };
            for mask in [None, Some(receiver)] {
                frames.push(self.frame(n, (n != 0).then_some(p), mask));
            }
        }
        frames
    }
}

pub(crate) fn synthetic() -> Sample {
    let id = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    let limb = |name: &str, colour: u8| VxlLimb {
        name: name.to_owned(),
        scale: 0.5,
        bounds: [-3., -2., 0., 3., 2., 4.],
        transform: id,
        size_x: 6,
        size_y: 4,
        size_z: 4,
        normals_mode: if colour == 1 { 2 } else { 4 },
        native_spans: None,
        voxels: (0..96u8)
            .map(|i| VxlVoxel {
                x: i % 6,
                y: i / 6 % 4,
                z: i / 24,
                color_index: if i % 7 == 1 { 0 } else { colour + i },
                normal_index: i * 2,
            })
            .collect(),
    };
    let mut raised = id;
    raised[2] = 0.2;
    raised[11] = 7.;
    let mut vpl = vec![0; 16 + 768 + 256 * 4];
    vpl[8] = 4;
    for (i, v) in vpl[16 + 768..].iter_mut().enumerate() {
        *v = if i % 13 == 0 { 0 } else { (i + i / 256) as u8 };
    }
    Sample {
        model: Arc::new(Model::new(VxlFile {
            limb_count: 2,
            body_size: 0,
            limbs: vec![limb("a", 1), limb("b", 120)],
        })),
        hva: HvaFile {
            frame_count: 2,
            section_count: 2,
            section_names: vec!["a".into(), "b".into()],
            transforms: vec![id, id, raised, id],
        },
        lighting: VplFile::from_bytes(&vpl).unwrap(),
    }
}

pub(crate) fn retail(mut check: impl FnMut(Vec<Arc<SpriteFrame>>)) {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    let read = |path: &str| {
        source
            .read(path, 16 * 1024 * 1024)
            .unwrap()
            .unwrap_or_else(|| panic!("missing {path}"))
    };
    let lighting = VplFile::from_bytes(&read("voxels.vpl")).unwrap();
    let sample = |name: &str| {
        let vxl = VxlFile::from_bytes_bounded(&read(&format!("{name}.vxl")), voxel::DECODE_LIMITS)
            .unwrap();
        Sample {
            model: Arc::new(Model::new(vxl)),
            hva: HvaFile::from_bytes(&read(&format!("{name}.hva"))).unwrap(),
            lighting: lighting.clone(),
        }
    };
    for name in [
        "gtnk", "htnk", "ltnk", "gtnkbarl", "htnktur", "cmin", "harv", "shad", "falc", "zep",
    ] {
        check(sample(name).frames(6));
    }
    // Subpixel edge cases found by comparing body, section and shadow
    // pixels across 96 poses per asset. Keep the exact inputs: reassociating
    // the pose or fusing a product and sum can move a centre to its neighbour.
    let ordinary = |yaw, rock, gradient| VoxelPose {
        body_rock: rock,
        ground_gradient: gradient,
        ..VoxelPose::flat(yaw)
    };
    let pitched = VoxelPose {
        pitch: 3328,
        roll: -3328,
        ..VoxelPose::flat(256)
    };
    let attachment = VoxelPose {
        pitch: 512,
        body_yaw: 32768,
        turret_offset: [-10, 2, 1],
        barrel_pivot: [0, 0, 1],
        ..ordinary(22528, [246, 408], [0, 0])
    };
    for (name, n, pose) in [
        ("disk", 12, ordinary(58368, [-134, -188], [0, 0])),
        ("ltnk", 46, ordinary(27136, [128, 218], [-1108, 710])),
        ("pcv", 19, ordinary(26880, [-183, -255], [0, 0])),
        ("pcv", 85, ordinary(20224, [-45, -9], [3328, 0])),
        ("schp", 71, ordinary(17664, [53, 125], [-1108, 710])),
        ("smin", 14, ordinary(2560, [252, 378], [0, 0])),
        ("zep", 27, pitched),
        ("ltnktur", 72, attachment),
    ] {
        let model = sample(name);
        let receiver = Receiver {
            index: n as usize % model.model.file().limbs.len(),
            slope: ShadowSlope::from_ramp(Some((n % 19) as u8)),
            scale: if pose.roll != 0 { 0.7 } else { 1. },
        };
        check(
            [None, Some(receiver)]
                .map(|mask| model.frame(n, Some(pose), mask))
                .into(),
        );
    }
}
