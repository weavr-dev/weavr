//! AC-2 (WR-PRD-01, WR-ARC-03): local use needs no network. The service can log in and
//! link to a relay, but only from its account modules and only when logged in (the behaviour is
//! tested in `account.rs`), and it counts only after a yes (`count.rs`). These tests keep network crates out of the local crates, network
//! code inside those modules, and socket types out of the sources.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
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
    "weavr-count",
];

/// Everything `package` is built with on any system, tests left out.
fn built_with(package: &str) -> BTreeSet<String> {
    let out = std::process::Command::new(env!("CARGO"))
        .current_dir(workspace_root())
        .args(["tree", "-p", package, "-e", "normal", "--target", "all"])
        .args(["--prefix", "none", "--format", "{p}"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8(out.stdout).unwrap();
    let names = tree.lines().filter_map(|l| l.split_whitespace().next());
    names.map(str::to_owned).collect()
}

#[test]
fn ac2_local_core_crates_have_no_network_dependencies() {
    for package in LOCAL_CRATES {
        let built = built_with(package);
        assert!(built.contains(*package));
        for name in FORBIDDEN {
            assert!(!built.contains(*name), "network crate {name} in {package}");
        }
    }
}

/// WR-TEST-09: the row of `count` in the table of allowed dependencies (`13`). It is given the
/// time, the chance and the names of mods, and gets nothing itself (WR-CODE-08).
#[test]
fn wr_test_09_the_daily_count_knows_no_other_module() {
    let built = built_with("weavr-count");
    let ours: Vec<_> = built.iter().filter(|p| p.starts_with("weavr")).collect();
    assert_eq!(ours, ["weavr-count"]);
    let mut files = Vec::new();
    rust_files(&workspace_root().join("crates/count/src"), &mut files);
    assert!(!files.is_empty());
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for outside in [
            "std::fs",
            "std::net",
            "std::env::var",
            "std::time",
            "std::process",
        ] {
            assert!(!text.contains(outside), "{outside} in {}", file.display());
        }
    }
}

/// The service's alone (ADR-0014): the service itself, its rules, and what reaches the relay,
/// the secure store, the database or a pseudo terminal.
const THE_CORES: &[&str] = &[
    "weavr-core",
    "weavr-session",
    "weavr-policy",
    "weavr-adapter",
    "weavr-protocol",
    "weavr-count",
    "reqwest",
    "tokio-tungstenite",
    "keyring",
    "snow",
    "rusqlite",
    "portable-pty",
];

/// What a surface is built on holds nothing of the service, however indirectly.
#[test]
fn what_surfaces_use_holds_nothing_of_the_core() {
    for package in ["weavr-client", "weavr-types"] {
        let built = built_with(package);
        for name in THE_CORES {
            assert!(!built.contains(*name), "{name} in {package}");
        }
    }
    // The names are right: the service has them all.
    let core = built_with("weavr-core");
    for name in THE_CORES {
        assert!(core.contains(*name), "no {name} in weavr-core");
    }
}

/// The only modules of the service that may use network crates: account and relay link, and the
/// daily count, which sends nothing without a yes (ADR-0024).
const NETWORK_MODULES: &[&str] = &[
    "apps/core/src/relay.rs",
    "apps/core/src/link.rs",
    "apps/core/src/count.rs",
];

#[test]
fn network_code_lives_only_in_the_modules_named_for_it() {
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

/// The service and what it shares with surfaces.
const SOURCES: &[&str] = &["apps/core/src", "crates/client/src", "crates/session/src"];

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

/// The one way in that the founder allowed (ADR-0033): paired devices in the same network, once its
/// person turned it on. And its tests.
const LISTENS: &[&str] = &[
    "apps/core/src/remote_access/near.rs",
    "apps/core/src/remote_access/stream/tests/near.rs",
];

#[test]
fn ac2_no_socket_types_in_sources() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in SOURCES {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(!files.is_empty());
    let listens: Vec<PathBuf> = LISTENS.iter().map(|m| root.join(m)).collect();
    assert!(listens.iter().all(|m| files.contains(m)), "they moved");
    for file in files.into_iter().filter(|file| !listens.contains(file)) {
        let text = std::fs::read_to_string(&file).unwrap();
        for ty in SOCKET_TYPES {
            assert!(!text.contains(ty), "{ty} used in {}", file.display());
        }
    }
}
