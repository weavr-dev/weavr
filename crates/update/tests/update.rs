//! A whole update against releases served on this computer.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use weavr_update::{Outcome, Place, Source, Store, UpdateError, look, update};

const TARGET: &str = if cfg!(windows) {
    "windows-x86_64"
} else {
    "linux-x86_64"
};

/// Where GitHub's half lies on this computer, and the name of this system's file there (`update-3`).
const AT_GITHUB: &str = "/github/weavr-dev/weavr/releases/download/v0.1.0/SHA256SUMS";
const BUILD: &str = if cfg!(windows) {
    "weavr-0.1.0-windows-x86_64.zip"
} else {
    "weavr-0.1.0-linux-x86_64.tar.gz"
};

#[derive(Default)]
struct Served {
    files: HashMap<String, Vec<u8>>,
    /// Every path that was asked for.
    asked: Vec<String>,
    /// GitHub's half answers with an error.
    github_down: bool,
}

impl Served {
    fn asked_for(&self, part: &str) -> usize {
        self.asked.iter().filter(|path| path.contains(part)).count()
    }
}

type Files = Arc<Mutex<Served>>;

/// Answers GET requests from `files`.
async fn serve() -> (String, Files) {
    let files = Files::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let shared = Arc::clone(&files);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut asked = Vec::new();
            while !asked.ends_with(b"\r\n\r\n") {
                match stream.read_u8().await {
                    Ok(byte) => asked.push(byte),
                    Err(_) => break,
                }
            }
            let asked = String::from_utf8_lossy(&asked).into_owned();
            let path = asked.split_whitespace().nth(1).unwrap_or_default();
            let path = path.split('?').next().unwrap_or_default().to_owned();
            let (status, body) = {
                let mut served = shared.lock().unwrap();
                served.asked.push(path.clone());
                match served.files.get(&path) {
                    _ if served.github_down && path.starts_with("/github/") => {
                        ("503 Service Unavailable", Vec::new())
                    }
                    Some(body) => ("200 OK", body.clone()),
                    None => ("404 Not Found", Vec::new()),
                }
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
            let _ = stream.shutdown().await;
        }
    });
    (base, files)
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A small program that runs here and is not ours.
fn working_program() -> PathBuf {
    if cfg!(windows) {
        // curl knows `--version` and needs nothing beside it.
        PathBuf::from(std::env::var("SystemRoot").unwrap()).join(r"System32\curl.exe")
    } else {
        // Not in /bin on macOS.
        "/usr/bin/true".into()
    }
}

/// An archive as the release job makes it.
fn pack(programs: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let inside = dir.path().join("in");
    std::fs::create_dir(&inside).unwrap();
    for (name, bytes) in programs {
        let file = inside.join(exe(name));
        std::fs::write(&file, bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let (tar, out, how) = if cfg!(windows) {
        let root = PathBuf::from(std::env::var("SystemRoot").unwrap());
        (root.join(r"System32\tar.exe"), "a.zip", "-acf")
    } else {
        ("tar".into(), "a.tar.gz", "-czf")
    };
    let out = dir.path().join(out);
    let mut command = Command::new(tar);
    command.arg(how).arg(&out).arg("-C").arg(&inside);
    command.args(programs.iter().map(|(name, _)| exe(name)));
    assert!(command.status().unwrap().success());
    std::fs::read(out).unwrap()
}

fn hash(bytes: &[u8]) -> String {
    let sum = Sha256::digest(bytes);
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

/// Both places name `sha` for the build.
fn offer(files: &Files, base: &str, commit: &str, date: &str, archive: Vec<u8>, sha: &str) {
    let list = serde_json::json!({
        "version": "0.1.0", "commit": commit, "date": date,
        "targets": {TARGET: {"url": format!("{base}/files/{commit}"), "sha256": sha}},
    });
    let files = &mut files.lock().unwrap().files;
    files.insert("/latest.json".into(), list.to_string().into_bytes());
    files.insert(format!("/files/{commit}"), archive);
    files.insert(AT_GITHUB.into(), sums(sha, BUILD));
}

/// As `sha256sum` writes it, between the builds of two other systems.
fn sums(sha: &str, file: &str) -> Vec<u8> {
    let other = "0".repeat(64);
    format!("{other}  a-first.zip\n{sha}  {file}\n{other}  z-last.zip\n").into_bytes()
}

/// A release that works here, offered by both places. Its SHA-256.
fn offer_working(files: &Files, base: &str) -> String {
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr-core", program.clone()), ("weavr", program)]);
    let sha = hash(&archive);
    offer(
        files,
        base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );
    sha
}

/// One test at a time. On Linux and macOS an update locks the folder it has open, and a program that
/// another test of this process starts at that moment has that folder open too, for an instant: the
/// next update here would find it still locked. The tests start programs all the time.
static ALONE: Mutex<()> = Mutex::new(());

struct Home {
    dir: tempfile::TempDir,
    place: Place,
    store: Store,
    _alone: MutexGuard<'static, ()>,
}

fn home(build: &str) -> Home {
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("programs");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join(exe("weavr")), "old").unwrap();
    std::fs::write(folder.join(exe("weavr-core")), "old core").unwrap();
    Home {
        place: Place {
            build: build.into(),
            built_at: None,
            folder,
            programs: vec!["weavr-core".into(), "weavr".into()],
        },
        store: Store::new(&dir.path().join("state")),
        dir,
        _alone: alone,
    }
}

fn installed(home: &Home, name: &str) -> Vec<u8> {
    std::fs::read(home.place.folder.join(exe(name))).unwrap()
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).unwrap().count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_release_is_installed_once() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr-core", program.clone()), ("weavr", program.clone())]);
    let sha = hash(&archive);
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );

    let found = look(&source, &home.store, &home.place).await.unwrap();
    assert_eq!(found.unwrap().commit, "bbbbbbb");
    assert_eq!(installed(&home, "weavr"), b"old", "looking changes nothing");

    let done = update(&source, &home.store, &home.place).await.unwrap();
    assert!(matches!(done, Outcome::Updated(r) if r.commit == "bbbbbbb"));
    assert_eq!(installed(&home, "weavr"), program);
    assert_eq!(installed(&home, "weavr-core"), program);
    assert_eq!(files_in(&home.place.folder), 2, "nothing is left behind");
    let state = home.store.load();
    assert_eq!(state.installed.unwrap().commit, "bbbbbbb");
    assert_eq!(state.problem, None);
    assert!(state.checked_at_ms > 0);

    // The old program still runs; it does not install the same release again.
    let asked = files.lock().unwrap().asked_for("/github/");
    let again = update(&source, &home.store, &home.place).await.unwrap();
    assert_eq!(again, Outcome::UpToDate);
    // update-3 AC-7
    let still = files.lock().unwrap().asked_for("/github/");
    assert_eq!(
        (asked, still),
        (2, 2),
        "without something newer GitHub is not asked"
    );
}

/// update-3 AC-3: whoever changed only one of the two places gets nothing installed.
#[tokio::test(flavor = "multi_thread")]
async fn another_hash_at_github_installs_nothing_and_is_not_forgotten() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let sha = offer_working(&files, &base);
    let other = sums(&hash(b"another file"), BUILD);
    files.lock().unwrap().files.insert(AT_GITHUB.into(), other);

    // Whoever only looks learns it too, and every surface after them.
    let looked = look(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(looked.code(), "update_sources_differ");
    assert!(home.store.load().sources_differ());
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_sources_differ");
    assert_eq!(installed(&home, "weavr"), b"old");
    assert_eq!(files_in(&home.place.folder), 2);
    assert_eq!(
        files.lock().unwrap().asked_for("/files/"),
        0,
        "not even downloaded"
    );

    // A look that fails for another reason is no all-clear.
    files.lock().unwrap().github_down = true;
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_github_unreachable");
    assert!(home.store.load().sources_differ());

    files.lock().unwrap().github_down = false;
    let right = sums(&sha.to_uppercase(), BUILD);
    files.lock().unwrap().files.insert(AT_GITHUB.into(), right);
    assert!(
        look(&source, &home.store, &home.place)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(home.store.load().problem, None);
}

/// update-3 AC-2
#[tokio::test(flavor = "multi_thread")]
async fn without_a_word_from_github_nothing_is_installed() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let sha = offer_working(&files, &base);
    let other_system = Some(sums(&sha, "weavr-0.1.0-plan9-mips.zip"));
    let too_long = Some(sums(&sha, BUILD).repeat(2000));
    for (at_github, down, code) in [
        (None, false, "update_not_at_github"),
        (other_system, false, "update_not_at_github"),
        (
            // Of a network that answers for GitHub itself.
            Some(b"\n<!doctype html>".to_vec()),
            false,
            "update_github_unreachable",
        ),
        (too_long, false, "update_github_unreachable"),
        (Some(sums(&sha, BUILD)), true, "update_github_unreachable"),
    ] {
        {
            let mut served = files.lock().unwrap();
            served.files.remove(AT_GITHUB);
            let there = at_github.map(|text| (AT_GITHUB.to_owned(), text));
            served.files.extend(there);
            served.github_down = down;
        }
        let failed = update(&source, &home.store, &home.place).await.unwrap_err();
        assert_eq!(failed.code(), code);
        assert_eq!(home.store.load().problem.as_deref(), Some(code));
        assert_eq!(installed(&home, "weavr"), b"old");
    }
    assert_eq!(files.lock().unwrap().asked_for("/files/"), 0);
}

/// update-3 AC-5 and AC-6: the number is all that the list says about where to ask, and GitHub
/// keeps the old releases too.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_cannot_choose_who_confirms_it_or_bring_an_old_release_back() {
    let (base, files) = serve().await;
    let home = home("0.1.1+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    offer_working(&files, &base);
    let found = look(&source, &home.store, &home.place).await.unwrap();
    assert_eq!(found, None, "0.1.0 is older than 0.1.1, whatever its date");

    let list = files.lock().unwrap().files["/latest.json"].clone();
    let list = String::from_utf8(list).unwrap();
    for number in [
        "0.1.2/../../x",
        "0.1.2%2f..",
        "../0.1.2",
        "0.1.2-a",
        "0.1",
        "+1.0.0",
        "",
    ] {
        let changed = list.replace("\"0.1.0\"", &format!("\"{number}\""));
        assert_ne!(changed, list);
        let changed = changed.into_bytes();
        files
            .lock()
            .unwrap()
            .files
            .insert("/latest.json".into(), changed);
        let failed = update(&source, &home.store, &home.place).await.unwrap_err();
        assert_eq!(failed.code(), "update_list_unreadable", "{number}");
    }
    assert_eq!(files.lock().unwrap().asked_for("/github/"), 0);
}

/// The programs come from different repositories, so the commit of a release need not be the one
/// that the core names.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_of_two_commits_is_installed_once() {
    let (base, files) = serve().await;
    let home = home("0.1.0+c0c0c0c");
    let source = Source::new(&base, TARGET).unwrap();
    let core = std::fs::read(working_program()).unwrap();
    // The same program with another content.
    let (first, second) = ([&core[..], b"1"].concat(), [&core[..], b"2"].concat());
    let release = |commit: &str, date: &str, weavr: &[u8]| {
        let archive = pack(&[("weavr-core", core.clone()), ("weavr", weavr.to_vec())]);
        let sha = hash(&archive);
        offer(&files, &base, commit, date, archive, &sha);
        let files = &mut files.lock().unwrap().files;
        let list = files.get_mut("/latest.json").unwrap();
        let mut said: serde_json::Value = serde_json::from_slice(list).unwrap();
        said["targets"][TARGET]["programs"] =
            serde_json::json!({"weavr-core": hash(&core), "weavr": hash(weavr)});
        *list = said.to_string().into_bytes();
    };
    let look = async || look(&source, &home.store, &home.place).await.unwrap();

    // Put there by the installer, which notes nothing.
    std::fs::write(home.place.folder.join(exe("weavr-core")), &core).unwrap();
    std::fs::write(home.place.folder.join(exe("weavr")), &first).unwrap();
    release("aaaaaaa", "2026-12-23T10:00:00Z", &first);
    assert_eq!(look().await, None, "it is here already");

    // Only `weavr` is new; the core even names the commit of this release.
    release("c0c0c0c", "2026-12-23T11:00:00Z", &second);
    assert!(look().await.is_some());
    let done = update(&source, &home.store, &home.place).await.unwrap();
    assert!(matches!(done, Outcome::Updated(_)));
    assert_eq!(installed(&home, "weavr"), second);
    for _ in 0..2 {
        let again = update(&source, &home.store, &home.place).await.unwrap();
        assert_eq!(again, Outcome::UpToDate);
    }
    // Also when what was noted is lost.
    std::fs::remove_dir_all(home.dir.path().join("state")).unwrap();
    assert_eq!(look().await, None);
    // The list of an old copy brings nothing back.
    release("aaaaaaa", "2026-12-23T10:00:00Z", &first);
    let dated = Place {
        built_at: Some(1_798_023_600), // 2026-12-23T11:00:00Z
        ..home.place.clone()
    };
    let old = weavr_update::look(&source, &home.store, &dated).await;
    assert_eq!(old.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_download_installs_nothing() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr", program)]);
    let other = hash(b"another file");
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &other,
    );
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_checksum");
    assert_eq!(installed(&home, "weavr"), b"old");
    assert_eq!(files_in(&home.place.folder), 2);
    let state = home.store.load();
    assert_eq!(state.problem.as_deref(), Some("update_checksum"));
    assert_eq!(state.installed, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_does_not_run_here_installs_nothing() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr-core", program), ("weavr", b"no program".to_vec())]);
    let sha = hash(&archive);
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_broken", "{failed}");
    assert_eq!(installed(&home, "weavr-core"), b"old core");
    assert_eq!(installed(&home, "weavr"), b"old");
}

/// Something released on its own has a list and a state of its own.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_is_updated_by_itself() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    std::fs::write(home.place.folder.join(exe("weavr-app")), "old app").unwrap();
    let source = Source::new(&base, TARGET).unwrap().part("app");
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr-app", program.clone())]);
    let sha = hash(&archive);
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );
    let app = format!("weavr-app-{}", BUILD.strip_prefix("weavr-").unwrap());
    let at_github = format!("/github/weavr-dev/weavr-app/releases/download/app-0.1.0/{app}.sha256");
    {
        let files = &mut files.lock().unwrap().files;
        let list = files.remove("/latest.json").unwrap();
        files.insert("/app/latest.json".into(), list);
        files.remove(AT_GITHUB);
        // The app's workflow writes it with the other sign that `sha256sum` knows.
        files.insert(at_github, format!("{sha} *{app}\n").into_bytes());
    }
    let store = Store::beside(&home.dir.path().join("state"), "app");
    let place = Place {
        programs: vec!["weavr-app".into()],
        ..home.place.clone()
    };
    let done = update(&source, &store, &place).await.unwrap();
    assert!(matches!(done, Outcome::Updated(_)));
    assert_eq!(installed(&home, "weavr-app"), program);
    assert_eq!(installed(&home, "weavr"), b"old");
    assert_eq!(home.store.load().installed, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn half_a_release_installs_nothing() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let archive = pack(&[("weavr", std::fs::read(working_program()).unwrap())]);
    let sha = hash(&archive);
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_broken", "{failed}");
    assert_eq!(installed(&home, "weavr"), b"old");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_answer_everything_stays_and_the_reason_is_kept() {
    let (base, _files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert_eq!(failed.code(), "update_unreachable");
    let kept = home.store.load().problem;
    assert_eq!(kept.as_deref(), Some("update_unreachable"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_built_by_hand_is_left_alone() {
    let (base, _files) = serve().await;
    let home = home("0.1.0");
    let source = Source::new(&base, TARGET).unwrap();
    let failed = update(&source, &home.store, &home.place).await.unwrap_err();
    assert!(matches!(failed, UpdateError::NotARelease));
    assert!(!home.dir.path().join("state").exists());
}

#[test]
fn turning_updates_off_is_kept() {
    let home = home("0.1.0+aaaaaaa");
    assert!(!home.store.load().off, "on unless turned off");
    std::fs::create_dir(home.dir.path().join("state")).unwrap();
    home.store.set_off(true).unwrap();
    assert!(home.store.load().off);
}

/// A program that runs is replaced and goes on.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_running_program_is_replaced_and_goes_on() {
    let (base, files) = serve().await;
    let home = home("0.1.0+aaaaaaa");
    let source = Source::new(&base, TARGET).unwrap();
    let place = home.place.folder.join(exe("weavr"));
    let ping = PathBuf::from(std::env::var("SystemRoot").unwrap()).join(r"System32\ping.exe");
    std::fs::copy(ping, &place).unwrap();
    let mut running = Command::new(&place)
        .args(["-n", "30", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let program = std::fs::read(working_program()).unwrap();
    let archive = pack(&[("weavr-core", program.clone()), ("weavr", program.clone())]);
    let sha = hash(&archive);
    offer(
        &files,
        &base,
        "bbbbbbb",
        "2026-12-23T10:00:00Z",
        archive,
        &sha,
    );
    let done = update(&source, &home.store, &home.place).await;
    let alive = running.try_wait().unwrap().is_none();
    running.kill().unwrap();
    running.wait().unwrap();
    done.unwrap();
    assert!(alive, "it was ended by the update");
    assert_eq!(installed(&home, "weavr"), program);
}
