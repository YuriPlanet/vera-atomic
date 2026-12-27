// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{RuleSources, compile_layers};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct Workspace {
    path: PathBuf,
    root: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let parent = fs::canonicalize(std::env::temp_dir()).expect("temporary parent");
        let path = parent.join(format!(
            "vera-rule-sources-test-{}-{}",
            std::process::id(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).expect("new isolated directory");
        let root = path.join("rules");
        fs::create_dir(&root).expect("new rule directory");
        Self { path, root }
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("rule parent");
        }
        fs::write(path, text).expect("rule contents");
    }

    fn entry(&self) -> PathBuf {
        self.root.join("main.ini")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let parent = fs::canonicalize(std::env::temp_dir()).expect("temporary parent");
        assert_eq!(self.path.parent(), Some(parent.as_path()));
        assert!(self.path.file_name().is_some_and(|name| {
            name.to_string_lossy()
                .starts_with(&format!("vera-rule-sources-test-{}-", std::process::id()))
        }));
        assert_eq!(self.root.parent(), Some(self.path.as_path()));
        fs::remove_dir_all(&self.path).expect("remove owned test directory");
    }
}

fn read(path: &Path) -> RuleSources {
    RuleSources::read(path).expect("valid include graph")
}

fn initial(sources: &RuleSources) -> i64 {
    let layers: Vec<_> = sources.layers().collect();
    compile_layers(&layers)
        .expect("valid layered rules")
        .rules
        .counters[0]
        .initial
}

#[test]
fn include_order_is_deterministic_with_shared_dependencies() {
    let ws = Workspace::new();
    ws.write(
        "shared.ini",
        "[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=1\n",
    );
    ws.write(
        "a.ini",
        "[#include]\nbase=shared.ini\n[Counter:C]\nInitial=2\n",
    );
    ws.write(
        "b.ini",
        "[#include]\nbase=shared.ini\n[Counter:C]\nInitial=3\n",
    );
    ws.write("main.ini", "[#include]\nfirst=a.ini\nsecond=b.ini\n");

    let sources = read(&ws.entry());
    let labels: Vec<_> = sources
        .layers()
        .map(|layer| layer.name.to_owned())
        .collect();
    assert!(labels[0].ends_with("main.ini"));
    assert_eq!(&labels[1..], ["a.ini", "b.ini", "shared.ini"]);
    assert_eq!(labels.len(), 4);
    assert_eq!(initial(&sources), 1);

    ws.write(
        "main.ini",
        "[#include]\nfirst=a.ini\nsecond=b.ini\n[Counter:C]\nInitial=4\n",
    );
    assert_eq!(initial(&read(&ws.entry())), 1);

    // The later sibling overrides an earlier subtree when it has no include.
    ws.write("b.ini", "[Counter:C]\nInitial=3\n");
    assert_eq!(initial(&read(&ws.entry())), 3);
}

#[test]
fn shared_include_uses_last_occurrence_and_preserves_winning_provenance() {
    let ws = Workspace::new();
    ws.write(
        "main.ini",
        "[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=4\n[#include]\na=a.ini\nb=b.ini\n",
    );
    ws.write(
        "a.ini",
        "[Counter:C]\nInitial=2\n[#include]\nshared=shared.ini\nother=other.ini\n",
    );
    ws.write(
        "b.ini",
        "[Counter:C]\nInitial=3\n[#include]\nshared=shared.ini\n",
    );
    ws.write("other.ini", "[Counter:C]\nInitial=5\n");
    ws.write("shared.ini", "[Counter:C]\nInitial=7\n");
    let sources = read(&ws.entry());
    let labels: Vec<_> = sources
        .layers()
        .map(|layer| layer.name.to_owned())
        .collect();
    assert!(labels[0].ends_with("main.ini"));
    assert_eq!(&labels[1..], ["a.ini", "other.ini", "b.ini", "shared.ini"]);
    assert_eq!(initial(&sources), 7);

    ws.write(
        "shared.ini",
        "; shared winner\n[Counter:C]\nInitial=invalid\n",
    );
    let sources = read(&ws.entry());
    let errors = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "shared.ini"
        && error.section == "Counter:C"
        && error.line == 3
        && error.message.contains("invalid integer")));
}

#[test]
fn nested_include_overrides_parent_and_the_winning_file_owns_errors() {
    let ws = Workspace::new();
    ws.write(
        "main.ini",
        "[Counter:C]\nScope=House\nMin=0\nMax=10\nInitial=4\n[#include]\nchild=child.ini\n",
    );
    ws.write(
        "child.ini",
        "[Counter:C]\nInitial=2\n[#include]\nnested=nested.ini\n",
    );
    ws.write("nested.ini", "[Counter:C]\nInitial=7\n");
    assert_eq!(initial(&read(&ws.entry())), 7);
    ws.write("nested.ini", "; provenance\n[Counter:C]\nInitial=invalid\n");
    let sources = read(&ws.entry());
    let errors = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "nested.ini"
        && error.section == "Counter:C"
        && error.line == 3
        && error.message.contains("invalid integer")));
}

#[test]
fn rejects_include_graph_exceeding_unique_file_limit() {
    let ws = Workspace::new();
    let mut entry = String::from("[#include]\n");
    for index in 0..64 {
        let name = format!("child{index}.ini");
        ws.write(&name, "[Tag:T]\n");
        entry.push_str(&format!("entry{index}={name}\n"));
    }
    ws.write("main.ini", &entry);
    let errors = RuleSources::read(&ws.entry()).unwrap_err();
    assert!(errors.iter().any(
        |error| error.section == "#include" && error.message.contains("at most 64 rule files")
    ));
}

#[test]
fn repeated_references_and_large_files_obey_existing_budgets() {
    let ws = Workspace::new();
    ws.write("shared.ini", "[Tag:T]\n");
    let mut entry = String::from("[#include]\n");
    for index in 0..257 {
        entry.push_str(&format!("entry{index}=shared.ini\n"));
    }
    ws.write("main.ini", &entry);
    let errors = RuleSources::read(&ws.entry()).unwrap_err();
    assert!(errors.iter().any(|error| error.section == "#include"
        && error.message.contains("at most 256 include entries")));

    ws.write("main.ini", &"x".repeat(1024 * 1024 + 1));
    let errors = RuleSources::read(&ws.entry()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("exceeds the byte limit"))
    );
}

#[test]
fn compile_error_keeps_child_file_and_original_line() {
    let ws = Workspace::new();
    ws.write("main.ini", "[#include]\nfirst=sub/child.ini\n");
    ws.write(
        "sub/child.ini",
        "; description\n[Counter:C]\nScope=House\nMin=0\nMax=invalid\nInitial=0\n",
    );
    let sources = read(&ws.entry());
    let errors = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap_err();
    assert!(errors.iter().any(|error| error.source == "sub/child.ini"
        && error.section == "Counter:C"
        && error.line == 5
        && error.message.contains("invalid integer")));
}

#[test]
fn reports_independent_cycles_and_every_internal_reference() {
    let ws = Workspace::new();
    ws.write("main.ini", "[#include]\na=a.ini\nd=d.ini\n");
    ws.write("a.ini", "[#include]\nb=b.ini\nc=c.ini\n");
    ws.write("b.ini", "[#include]\na=a.ini\nc=c.ini\n");
    ws.write("c.ini", "[#include]\na=a.ini\n");
    ws.write("d.ini", "[#include]\ne=e.ini\n");
    ws.write("e.ini", "[#include]\nd=d.ini\n");
    let errors = RuleSources::read(&ws.entry()).unwrap_err();
    let cycles: Vec<_> = errors
        .iter()
        .filter(|error| error.message.contains("include cycle"))
        .collect();
    assert_eq!(cycles.len(), 2);
    let all = cycles
        .iter()
        .map(|error| error.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for edge in [
        "a.ini:2 -> b.ini",
        "a.ini:3 -> c.ini",
        "b.ini:2 -> a.ini",
        "b.ini:3 -> c.ini",
        "c.ini:2 -> a.ini",
        "d.ini:2 -> e.ini",
        "e.ini:2 -> d.ini",
    ] {
        assert!(all.contains(edge), "missing {edge} in {all}");
    }
}

#[test]
fn rejects_parent_absolute_and_malformed_include_paths() {
    let ws = Workspace::new();
    fs::write(ws.path.join("outside.ini"), "[Tag:Outside]\n").unwrap();
    let absolute = ws
        .path
        .join("outside.ini")
        .to_string_lossy()
        .replace('\\', "/");
    for relative in [
        "../outside.ini",
        "sub/../../outside.ini",
        "./inside.ini",
        "/outside.ini",
        absolute.as_str(),
    ] {
        ws.write("main.ini", &format!("[#include]\nx={relative}\n"));
        let errors = RuleSources::read(&ws.entry()).unwrap_err();
        assert!(
            errors.iter().any(|error| error.line == 2
                && error.section == "#include"
                && error.message.contains("invalid relative include path")),
            "{relative}"
        );
    }
}

#[cfg(unix)]
#[test]
fn rejects_symlink_to_file_outside_the_rule_directory() {
    use std::os::unix::fs::symlink;
    let ws = Workspace::new();
    let outside = ws.path.join("outside.ini");
    fs::write(&outside, "[Tag:Outside]\n").unwrap();
    symlink(&outside, ws.root.join("link.ini")).unwrap();
    ws.write("main.ini", "[#include]\nx=link.ini\n");
    let errors = RuleSources::read(&ws.entry()).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.line == 2 && error.message.contains("escapes the rule directory"))
    );
}
