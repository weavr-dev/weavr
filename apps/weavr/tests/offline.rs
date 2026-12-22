//! AC-2 (WR-PRD-01, WR-ARC-03): local use needs no network. Since B3 the service can log in and
//! link to a relay, but only from its account modules and only when logged in (the behaviour is
//! tested in `account.rs`). These tests keep network crates out of the local crates, network
//! code inside those modules, and socket types out of the sources.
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

/// Crates of local use; none of them may reach the network.
const LOCAL_CRATES: &[&str] = &[
    "weavr-types",
    "weavr-client",
    "weavr-session",
    "weavr-adapter",
    "weavr-protocol",
];

#[test]
fn ac2_local_core_crates_have_no_network_dependencies() {
    for package in LOCAL_CRATES {
        let out = std::process::Command::new(env!("CARGO"))
            .current_dir(workspace_root())
            .args([
                "tree", "-p", package, "-e", "normal", "--prefix", "none", "--format", "{p}",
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
            assert!(
                !FORBIDDEN.contains(&name),
                "network crate {name} in {package}"
            );
        }
    }
}

/// The only modules of the service that may use network crates (account and relay link). The
/// `weavr` tool has none.
const NETWORK_MODULES: &[&str] = &["apps/core/src/relay.rs", "apps/core/src/link.rs"];

#[test]
fn network_code_lives_only_in_the_account_modules() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in SOURCES {
        rust_files(&root.join(dir), &mut files);
    }
    let allowed: Vec<PathBuf> = NETWORK_MODULES.iter().map(|m| root.join(m)).collect();
    assert!(allowed.iter().all(|m| files.contains(m)), "they moved");
    for file in files {
        if allowed.contains(&file) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for krate in ["reqwest", "tokio_tungstenite", "tungstenite", "hyper"] {
            assert!(
                !text.contains(&format!("{krate}::")),
                "{krate} used in {}",
                file.display()
            );
        }
    }
}

/// Everything that runs on a person's computer.
const SOURCES: &[&str] = &["apps/core/src", "apps/weavr/src", "crates/session/src"];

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
    for dir in SOURCES {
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
