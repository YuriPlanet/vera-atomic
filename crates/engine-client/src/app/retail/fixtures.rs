// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

// Raw retail projection of XMP03T4. Dynamic scenery in a compiled scenario
// has a different map fingerprint.
pub(crate) const ANYTOWN_MAP: u64 = 0xc7ee_df74_3860_6675;

pub(crate) fn mix(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut result = Vec::new();
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let body_len: usize = entries.iter().map(|(_, data)| data.len()).sum();
    result.extend_from_slice(&(body_len as u32).to_le_bytes());
    let mut offset = 0u32;
    for (name, data) in entries {
        result.extend_from_slice(&engine_assets::mix_hash::mix_hash(name).to_le_bytes());
        result.extend_from_slice(&offset.to_le_bytes());
        result.extend_from_slice(&(data.len() as u32).to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        result.extend_from_slice(data);
    }
    result
}

pub(crate) struct TempDir(pub(crate) std::path::PathBuf);
impl TempDir {
    pub(crate) fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "vera-retail-stack-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    pub(crate) fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

pub(crate) fn empty_install() -> TempDir {
    let root = TempDir::new();
    root.put("ra2md.mix", &mix(&[]));
    root.put("ra2.mix", &mix(&[]));
    root
}
