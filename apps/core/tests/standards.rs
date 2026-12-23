//! Coding standards that the compiler alone does not enforce.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

/// WR-RS-08: the only files allowed to contain unsafe code (ADR-0007, ADR-0008, ADR-0010).
const UNSAFE_ALLOWED_IN: &[&str] = &[
    "crates/session/src/console.rs",
    "crates/client/src/platform.rs",
    "apps/core/src/platform.rs",
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn wr_rs_08_unsafe_code_only_in_the_allowed_modules() {
    let root = workspace_root();
    let keyword = concat!("un", "safe");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("apps"), &mut files);
    assert!(!files.is_empty());
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if UNSAFE_ALLOWED_IN.contains(&relative.as_str())
            || relative.ends_with("tests/standards.rs")
        {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let used = text.match_indices(keyword).any(|(i, _)| {
            let after = text[i + keyword.len()..].chars().next();
            let before = text[..i].chars().next_back();
            matches!(after, Some(' ' | '_' | '{')) && !before.is_some_and(|c| c.is_alphanumeric())
        });
        assert!(
            !used,
            "{keyword} used outside {UNSAFE_ALLOWED_IN:?}: {relative}"
        );
    }
}

/// `adapter-7` T-1: what is particular to one AI tool lies in its own files, so that a new tool or
/// a new version of one is a change in one place.
#[test]
fn a_tool_is_named_only_in_its_own_places() {
    let own = |file: &str| {
        file == "crates/types/src/provider.rs"
            || file.starts_with("crates/adapter/src/tools/")
            || file.ends_with("/tests.rs")
            || !file.contains("/src/")
    };
    let root = workspace_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("apps"), &mut files);
    let names = weavr_types::Provider::ALL.map(|p| {
        let variant = format!("Provider::{p:?}");
        [
            variant,
            format!("\"{}", p.id()),
            format!("\"{}", p.program()),
        ]
    });
    let mut found = Vec::new();
    for file in files {
        let relative = file.strip_prefix(&root).unwrap().to_string_lossy();
        let relative = relative.replace('\\', "/");
        if own(&relative) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        // Tests may name them.
        let code = text.split("\nmod tests {").next().unwrap();
        for (at, line) in code.lines().enumerate() {
            let line = line.split("//").next().unwrap();
            if names.iter().flatten().any(|n| line.contains(n.as_str())) {
                found.push(format!("{relative}:{}: {}", at + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
