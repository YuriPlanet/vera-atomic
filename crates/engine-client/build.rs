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

fn watch_head() {
    let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) else {
        return;
    };
    println!("cargo:rerun-if-changed={head}");
    // Commits on a named branch advance its ref without rewriting HEAD.
    let Some(reference) = git(&["symbolic-ref", "--quiet", "HEAD"]) else {
        return;
    };
    let Some(path) = git(&["rev-parse", "--git-path", &reference]) else {
        return;
    };
    let path = Path::new(&path);
    if path.is_file() {
        println!("cargo:rerun-if-changed={}", path.display());
    } else {
        // A packed ref can become loose on the next commit. Watch the
        // nearest directory that already exists to avoid perpetual rebuilds.
        if let Some(parent) = path.ancestors().find(|p| p.is_dir()) {
            println!("cargo:rerun-if-changed={}", parent.display());
        }
        if let Some(packed) = git(&["rev-parse", "--git-path", "packed-refs"])
            && Path::new(&packed).is_file()
        {
            println!("cargo:rerun-if-changed={packed}");
        }
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=VERA_BUILD_GIT");
    let valid = |hash: &String| {
        hash == "dev"
            || (hash.len() >= 4 && hash.len() <= 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let hash = std::env::var("VERA_BUILD_GIT")
        .ok()
        .filter(valid)
        .or_else(|| {
            watch_head();
            git(&["rev-parse", "--short", "HEAD"]).filter(valid)
        })
        .unwrap_or_else(|| "dev".to_owned());
    println!("cargo:rustc-env=VERA_GIT_HASH={hash}");
}
