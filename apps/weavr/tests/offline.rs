//! AC-2 (WR-PRD-01, WR-ARC-03): local use needs no network. These tests keep
//! network crates and socket types out of the product.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

const FORBIDDEN: &[&str] = &[
    "hyper",
    "reqwest",
    "ureq",
    "h2",
    "rustls",
    "native-tls",
    "openssl",
    "tungstenite",
    "axum",
    "curl",
    "isahc",
    "surf",
];

const SOCKET_TYPES: &[&str] = &["TcpStream", "TcpListener", "UdpSocket"];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn ac2_no_network_crates_in_dependency_tree() {
    let out = std::process::Command::new(env!("CARGO"))
        .current_dir(workspace_root())
        .args([
            "tree",
            "-p",
            "weavr-cli",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    for name in tree.lines().filter_map(|l| l.split_whitespace().next()) {
        assert!(!FORBIDDEN.contains(&name), "network crate found: {name}");
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn ac2_no_socket_types_in_sources() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in ["apps/weavr/src", "crates/session/src"] {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(!files.is_empty());
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for ty in SOCKET_TYPES {
            assert!(!text.contains(ty), "{ty} used in {}", file.display());
        }
    }
}
