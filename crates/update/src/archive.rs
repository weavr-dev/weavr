//! Unpacking a checked download with the system's own `tar`, which reads zip files on Windows
//! (part of it since 2018) and tar.gz files elsewhere: no archive library to carry along.

use std::path::{Path, PathBuf};

use crate::{UpdateError, file_name, quiet};

/// Windows' own, never one that happens to come first on the PATH.
fn tar() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join(r"System32\tar.exe")
    } else {
        "tar".into()
    }
}

pub(crate) async fn unpack(archive: &Path, folder: &Path) -> Result<(), UpdateError> {
    std::fs::create_dir(folder)?;
    let said = quiet(&tar())
        // `o`: unpacked by root, the files belong to root and not to whoever packed them.
        .arg(if cfg!(windows) { "-xf" } else { "-xof" })
        .arg(archive)
        .arg("-C")
        .arg(folder)
        .output()
        .await
        .map_err(|e| UpdateError::Archive(e.to_string()))?;
    if said.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&said.stderr).trim().to_owned();
        Err(UpdateError::Archive(why))
    }
}

/// The file names of `wanted`, in that order. All of them have to be there: programs of two
/// releases do not belong together. Links do not count: what is installed is what was in the archive.
pub(crate) fn programs(folder: &Path, wanted: &[String]) -> Result<Vec<String>, UpdateError> {
    let there = |name: &String| {
        std::fs::symlink_metadata(folder.join(name)).is_ok_and(|kind| kind.is_file())
    };
    let programs: Vec<String> = wanted.iter().map(|p| file_name(p)).collect();
    if programs.is_empty() || !programs.iter().all(there) {
        return Err(UpdateError::Archive("a program is missing".into()));
    }
    Ok(programs)
}
