//! `weavr-core` as a program: what it takes, and that it never opens a window.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_weavr-core");

/// Ends with the test, also when that fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn it_says_its_version_and_refuses_what_it_does_not_know() {
    let out = Command::new(EXE).arg("--version").output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    // With the commit it was made from, as a running service names itself.
    assert_eq!(said.trim(), format!("weavr-core {}", weavr_client::BUILD));
    let build = weavr_client::installed_service(std::path::Path::new(EXE));
    assert_eq!(build.as_deref(), Some(weavr_client::BUILD));
    for unknown in [&["sessions"][..], &["--version", "x"], &["daemon", "run"]] {
        let status = Command::new(EXE).args(unknown).status().unwrap();
        assert_eq!(status.code(), Some(2), "{unknown:?}");
    }
}

#[test]
fn in_the_foreground_it_ends_with_who_started_it() {
    let home = tempfile::tempdir().unwrap();
    let child = Command::new(EXE)
        .arg(weavr_client::WITH_PARENT)
        .env("WEAVR_HOME", home.path())
        .env("WEAVR_NO_COUNT", "1")
        .env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"))
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut service = Running(child);
    assert!(wait_until(|| home.path().join("daemon.json").exists()));
    assert!(service.0.try_wait().unwrap().is_none());
    drop(service.0.stdin.take());
    assert!(wait_until(|| service.0.try_wait().unwrap().is_some()));
}

/// The subsystem in the program's header: with "console" Windows would open a window for it.
#[cfg(windows)]
#[test]
fn windows_opens_no_console_for_it() {
    let exe = std::fs::read(EXE).unwrap();
    let word = |at: usize| u16::from_le_bytes([exe[at], exe[at + 1]]);
    let header = usize::from(word(0x3c)) + (usize::from(word(0x3e)) << 16);
    assert_eq!(&exe[header..header + 4], b"PE\0\0");
    const WITHOUT_CONSOLE: u16 = 2;
    assert_eq!(word(header + 24 + 68), WITHOUT_CONSOLE);
}

#[tokio::test]
async fn a_program_is_asked_which_build_it_is() {
    let core = std::path::Path::new(env!("CARGO_BIN_EXE_weavr-core"));
    let folder = core.parent().unwrap();
    let build = weavr_update::build_of(folder, "weavr-core").await;
    assert_eq!(build.as_deref(), Some(weavr_client::BUILD));
    assert_eq!(weavr_update::build_of(folder, "weavr-nothing").await, None);
}

/// Task managers and the file's properties show whose program it is.
#[cfg(all(windows, target_env = "msvc"))]
#[test]
fn it_carries_its_icon_and_its_version() {
    let program = std::fs::read(EXE).unwrap();
    let icon = std::fs::read("weavr.ico").unwrap();
    let number = |at: usize| u32::from_le_bytes(icon[at..at + 4].try_into().unwrap()) as usize;
    let pictures = usize::from(u16::from_le_bytes([icon[4], icon[5]]));
    assert_ne!(pictures, 0);
    for picture in 0..pictures {
        let entry = 6 + 16 * picture;
        let (size, start) = (number(entry + 8), number(entry + 12));
        let picture = &icon[start..start + size];
        let found = program.windows(size).any(|part| part == picture);
        assert!(found, "a picture of {size} bytes is missing");
    }
    let level = br#"<requestedExecutionLevel level="asInvoker" uiAccess="false"/>"#;
    let found = program.windows(level.len()).any(|part| part == level);
    assert!(found, "no manifest");
    let script = "$v = (Get-Item -LiteralPath $env:PROGRAM).VersionInfo; \
                  $v.CompanyName, $v.ProductName, $v.FileDescription, $v.FileVersion, $v.ProductVersion, \
                  $v.OriginalFilename, $v.FileMajorPart, $v.FileMinorPart, $v.FileBuildPart";
    let said = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("PROGRAM", EXE)
        .output()
        .unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    let said: Vec<&str> = said.lines().collect();
    let version = env!("CARGO_PKG_VERSION");
    let names = [
        "Weavr",
        "Weavr",
        "Weavr local service",
        version,
        version,
        "weavr-core.exe",
    ];
    assert_eq!(said[..6], names);
    let numbers = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ];
    assert_eq!(said[6..], numbers);
}
