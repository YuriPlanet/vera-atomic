// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=VERA_BUILD_GIT");
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={}", Path::new(&head).display());
    } else {
        println!("cargo:rerun-if-changed=.git/HEAD");
    }
    let valid = |hash: &String| {
        hash == "dev"
            || (hash.len() >= 4 && hash.len() <= 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let hash = std::env::var("VERA_BUILD_GIT")
        .ok()
        .filter(valid)
        .or_else(|| git(&["rev-parse", "--short", "HEAD"]).filter(valid))
        .unwrap_or_else(|| "dev".to_owned());
    println!("cargo:rustc-env=VERA_GIT_HASH={hash}");
}
