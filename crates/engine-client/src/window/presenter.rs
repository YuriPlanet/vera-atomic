// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One in-flight draw. The event thread owns simulation, input and the
//! committed hit-test snapshot. The render thread owns the GPU during submission.
use super::{App, Camera, Handle, RenderFramePacket, popups::Button};
use crate::{geometry::Geometry, gpu::Gpu, sprite::SpriteScene, ui_canvas::layout::Rect};
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread::{self, JoinHandle},
};
use winit::window::Window;

pub(super) static EMPTY_SCENE: SpriteScene = SpriteScene {
    instances: Vec::new(),
};

pub(super) struct Frame {
    pub camera: Camera,
    pub input_camera: Option<Camera>,
    pub draws: Geometry<'static>,
    pub sprites: SpriteScene,
    pub frame: RenderFramePacket,
    pub buttons: Vec<(Rect, Button)>,
    pub software_pointer: bool,
    pub selection: Option<BTreeSet<Handle>>,
}

struct Job {
    gpu: Box<Gpu>,
    frame: Frame,
}

struct Completion {
    job: Box<Job>,
    presented: Result<bool, String>,
    completed_at: std::time::Instant,
}

pub(super) struct Presenter {
    started: std::time::Instant,
    presents: u64,
    pub window: Arc<Window>,
    device: Option<Box<Gpu>>,
    submit: Option<SyncSender<Box<Job>>>,
    completed: Receiver<Completion>,
    worker: Option<JoinHandle<()>>,
}

const STOPPED: &str = "render worker stopped";

impl Presenter {
    pub fn new(gpu: Gpu) -> std::io::Result<Self> {
        let (submit, jobs) = mpsc::sync_channel::<Box<Job>>(1);
        let (done, completed) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("atomic-render".into())
            .spawn(move || {
                while let Ok(mut job) = jobs.recv() {
                    let draws = job.frame.draws.bind_scene(&job.frame.sprites);
                    let presented = job
                        .gpu
                        .render_presented(&job.frame.camera, &draws)
                        .map_err(|error| error.to_string());
                    let completed_at = std::time::Instant::now();
                    job.frame.draws = draws.bind_scene(&EMPTY_SCENE);
                    if done
                        .send(Completion {
                            job,
                            presented,
                            completed_at,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            started: std::time::Instant::now(),
            presents: 0,
            window: Arc::clone(&gpu.window),
            device: Some(Box::new(gpu)),
            submit: Some(submit),
            completed,
            worker: Some(worker),
        })
    }

    pub fn started(&self) -> std::time::Instant {
        self.started
    }
    pub fn report(&self, ticks: u64) {
        let seconds = self.started.elapsed().as_secs_f64();
        if seconds > 0.0 {
            println!(
                "window_seconds={seconds:.3} presented={} tps={:.2} fps={:.2}",
                self.presents,
                ticks as f64 / seconds,
                self.presents as f64 / seconds
            );
        }
    }

    pub fn ready(&self) -> bool {
        self.device.is_some()
    }
    pub fn device(&self) -> &Gpu {
        self.device.as_deref().expect("idle renderer")
    }
    pub fn device_mut(&mut self) -> &mut Gpu {
        self.device.as_deref_mut().expect("idle renderer")
    }

    pub fn submit(&mut self, frame: Frame) -> Result<(), String> {
        let gpu = self.device.take().ok_or("frame already submitted")?;
        self.submit
            .as_ref()
            .ok_or(STOPPED)?
            .send(Box::new(Job { gpu, frame }))
            .map_err(|_| STOPPED.to_owned())
    }

    fn complete(&mut self, wait: bool) -> Result<Option<(Frame, std::time::Instant)>, String> {
        if self.ready() {
            return Ok(None);
        }
        let done = if wait {
            self.completed.recv().map_err(|_| STOPPED)?
        } else {
            match self.completed.try_recv() {
                Ok(done) => done,
                Err(TryRecvError::Empty) => return Ok(None),
                Err(TryRecvError::Disconnected) => return Err(STOPPED.into()),
            }
        };
        let Job { gpu, frame } = *done.job;
        self.device = Some(gpu);
        if done.presented? {
            self.presents += 1;
            Ok(Some((frame, done.completed_at)))
        } else {
            Ok(None)
        }
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.submit.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl App {
    pub(super) fn render_ready(&self) -> bool {
        self.gpu.as_ref().is_some_and(Presenter::ready)
    }

    pub(super) fn finish_present(&mut self, wait: bool) -> Result<(), String> {
        let Some(gpu) = &mut self.gpu else {
            return Ok(());
        };
        let Some((frame, completed_at)) = gpu.complete(wait)? else {
            return Ok(());
        };
        if let Some(samples) = &mut self.samples {
            samples.present(completed_at);
        }
        let degraded = gpu.device().presentation_degraded();
        gpu.window
            .set_cursor_visible(!frame.software_pointer || degraded);
        if degraded {
            self.popups.invalidate();
        } else {
            self.popups.presented = frame.buttons;
        }
        self.canvas.commit_presented(degraded);
        if let (Some(sidebar), Some(selection)) = (&mut self.sidebar, frame.selection.as_ref()) {
            sidebar.commit_canvas_presented(selection);
        }
        self.display_camera = frame.input_camera;
        if !self.overlay.paused {
            self.controls.tactical.advance_amounts();
        }
        self.display_frame = frame.frame;
        self.display_sprites = frame.sprites;
        Ok(())
    }
}
