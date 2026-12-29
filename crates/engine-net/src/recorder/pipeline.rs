// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! At most one frame awaiting its digest. Only the recorder can extend the
//! command log. Snapshot, finish and the next step all drain the preceding job.
use super::{AbilityReceipts, Command, Recorder, Replay, Sim, io};
use engine_sim::StateHashWork;
use std::{
    sync::{
        Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
};

const STOPPED: &str = "recording hash worker stopped";

pub(super) struct HashWorker {
    send: Option<SyncSender<StateHashWork>>,
    done: Receiver<(StateHashWork, u64)>,
    worker: Option<JoinHandle<()>>,
    idle: Option<StateHashWork>,
}

impl HashWorker {
    fn new() -> io::Result<Self> {
        let (send, jobs) = mpsc::sync_channel::<StateHashWork>(1);
        let (reply, done) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("atomic-record".into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    let hash = job.finish();
                    if reply.send((job, hash)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            send: Some(send),
            done,
            worker: Some(worker),
            idle: Some(StateHashWork::default()),
        })
    }

    pub(super) fn submit(&mut self, sim: &Sim) -> io::Result<()> {
        let mut job = self
            .idle
            .take()
            .ok_or_else(|| io::Error::other("hash still pending"))?;
        sim.prepare_state_hash(&mut job);
        self.send
            .as_ref()
            .ok_or_else(|| io::Error::other(STOPPED))?
            .send(job)
            .map_err(|_| io::Error::other(STOPPED))
    }

    pub(super) fn drain(&mut self, recorder: &mut Recorder) -> io::Result<()> {
        if self.idle.is_none() {
            let (job, hash) = self.done.recv().map_err(|_| io::Error::other(STOPPED))?;
            recorder.accept_hash(hash);
            self.idle = Some(job);
        }
        Ok(())
    }
}

impl Drop for HashWorker {
    fn drop(&mut self) {
        self.send.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Active {
    recorder: Recorder,
    worker: Option<HashWorker>,
}

impl Active {
    fn drain(&mut self) -> io::Result<()> {
        if let Some(worker) = &mut self.worker {
            worker.drain(&mut self.recorder)?;
        }
        Ok(())
    }
}

fn unavailable<T>(_: T) -> io::Error {
    io::Error::other("recorder unavailable")
}

/// Own both ends so a successful post-step digest can attest the next
/// pre-state. No mutable borrow escapes without invalidation.
pub struct RecordedSim {
    sim: Sim,
    // A shared F9 snapshot can collect the outstanding hash. Ordinary ticks
    // already have exclusive access and never take the mutex.
    active: Option<Mutex<Active>>,
    continuous: bool,
}

impl RecordedSim {
    pub fn new(sim: Sim) -> Self {
        Self {
            sim,
            active: None,
            continuous: false,
        }
    }
    pub fn attach(&mut self, recorder: Recorder) -> io::Result<()> {
        if self.active.is_some() {
            return Err(io::Error::other("recording already active"));
        }
        let worker = self
            .sim
            .fog_mode()
            .is_some()
            .then(HashWorker::new)
            .transpose()?;
        self.active = Some(Mutex::new(Active { recorder, worker }));
        self.continuous = false;
        Ok(())
    }

    pub fn recording(&self) -> bool {
        self.active.is_some()
    }

    pub fn can_record(&mut self, commands: &[Command]) -> io::Result<bool> {
        self.active
            .as_mut()
            .ok_or_else(no_recording)?
            .get_mut()
            .map_err(unavailable)?
            .recorder
            .can_record(commands)
    }

    pub fn snapshot_recording(&self) -> io::Result<Replay> {
        let mut active = self
            .active
            .as_ref()
            .ok_or_else(no_recording)?
            .lock()
            .map_err(unavailable)?;
        active.drain()?;
        active.recorder.snapshot()
    }

    pub fn finish_recording(&mut self) -> io::Result<Replay> {
        let mut active = self
            .active
            .take()
            .ok_or_else(no_recording)?
            .into_inner()
            .map_err(unavailable)?;
        self.continuous = false;
        active.drain()?;
        active.recorder.finish()
    }

    pub fn record_step(
        &mut self,
        commands: &[Command],
        receipts: bool,
    ) -> io::Result<AbilityReceipts> {
        let active = self
            .active
            .as_mut()
            .ok_or_else(no_recording)?
            .get_mut()
            .map_err(unavailable)?;
        let continuous = std::mem::take(&mut self.continuous);
        if !continuous {
            // A mutable borrow could have replaced the simulation. Finish the
            // previous digest before independently validating the pre-state.
            active.drain()?;
        }
        let receipt = active.recorder.step_inner(
            &mut self.sim,
            commands,
            receipts,
            continuous,
            active.worker.as_mut(),
        )?;
        self.continuous = true;
        Ok(receipt)
    }
}

fn no_recording() -> io::Error {
    io::Error::other("no active recording")
}

impl std::ops::Deref for RecordedSim {
    type Target = Sim;
    fn deref(&self) -> &Sim {
        &self.sim
    }
}

impl std::ops::DerefMut for RecordedSim {
    fn deref_mut(&mut self) -> &mut Sim {
        self.continuous = false;
        &mut self.sim
    }
}
