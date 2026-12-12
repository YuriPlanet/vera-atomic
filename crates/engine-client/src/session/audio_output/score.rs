// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Preflight the queue outside CPAL. The callback only walks playable PCM.
use super::*;
use crate::presentation::audio::Playlist;

#[derive(Default)]
pub(super) struct Score {
    tracks: Vec<Arc<AudioClip>>,
    repeat: bool,
    current: usize,
    position: u64,
}

impl Score {
    pub(super) fn prepare(playlist: &Playlist, bank: &ClipBank) -> Self {
        let tracks = playlist
            .tracks
            .iter()
            .filter_map(|&id| {
                let clip = bank.get(id as usize)?.first()?.as_ref()?;
                (!clip.samples.is_empty()).then(|| clip.clone())
            })
            .collect();
        Self {
            tracks,
            repeat: playlist.repeat,
            ..Self::default()
        }
    }

    pub(super) fn playable(&self) -> bool {
        self.current < self.tracks.len()
    }

    pub(super) fn next(&mut self, rate: u64) -> [i16; 2] {
        let Some(clip) = self.tracks.get(self.current) else {
            return [0; 2];
        };
        let channels = usize::from(clip.channels);
        let offset = (self.position / rate) as usize * channels;
        let samples = [clip.samples[offset], clip.samples[offset + channels - 1]];
        self.position += u64::from(clip.sample_rate);
        if self.position / rate >= (clip.samples.len() / channels) as u64 {
            self.position = 0;
            self.current += 1;
            if self.repeat && self.current == self.tracks.len() {
                self.current = 0;
            }
        }
        samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_empty_entries_skip_and_loop_without_a_silent_frame() {
        let clip = |n| {
            Some(Arc::new(AudioClip {
                channels: 1,
                sample_rate: 10,
                samples: vec![n, n + 1],
            }))
        };
        let bank = vec![vec![clip(100)], vec![None], vec![clip(200)]];
        let mut list = Playlist {
            tracks: vec![1, 2, 1, 0],
            repeat: true,
        };
        let mut mixer = Mixer::new(Arc::new(bank), 10);
        mixer.score = Score::prepare(&list, &mixer.clips);
        assert_eq!(mixer.next_frame(), [200; 2]);
        mixer.paused.store(true, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [0; 2]);
        mixer.paused.store(false, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [201; 2]);
        mixer.levels[2].store(50, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [50; 2]);
        assert_eq!(mixer.next_frame(), [50; 2]);
        assert_eq!(mixer.next_frame(), [100; 2]);
        list.tracks = vec![1];
        let mut empty = Score::prepare(&list, &mixer.clips);
        assert!(!empty.playable());
        assert_eq!(empty.next(10), [0; 2]);
        list.tracks = vec![0];
        list.repeat = false;
        let mut once = Score::prepare(&list, &mixer.clips);
        for expected in [100, 100, 101, 101, 0] {
            assert_eq!(once.next(20), [expected; 2]);
        }
    }
}
