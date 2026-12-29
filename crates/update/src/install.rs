//! Putting new programs in place of old ones that may be running.

use std::io;
use std::path::{Path, PathBuf};

use crate::time::{now_ms, stamp};

/// The mark of an old program that could not be deleted yet, as in the Windows installer.
const OLD: &str = ".old-";
/// How the folders start that updates are unpacked in.
pub(crate) const WORK: &str = ".weavr-update-";

/// Held while the programs in `folder` are replaced; nobody else gets one meanwhile. The system
/// takes it back however this process ends. It belongs to the programs and not to the state:
/// two services with states of their own may share one installation.
pub(crate) struct Lock {
    _held: std::fs::File,
}

#[cfg(windows)]
pub(crate) fn lock(folder: &Path) -> io::Result<Option<Lock>> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(folder.join(".weavr-update.lock"));
    match file {
        Ok(held) => Ok(Some(Lock { _held: held })),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The folder itself is what is locked: no file is left beside the programs.
#[cfg(unix)]
pub(crate) fn lock(folder: &Path) -> io::Result<Option<Lock>> {
    let held = std::fs::File::open(folder)?;
    match held.try_lock() {
        Ok(()) => Ok(Some(Lock { _held: held })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Removes what an update that was cut off left. Only under the lock: a running one uses it.
pub(crate) fn remove_leftovers(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(WORK);
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A rename may reach the disk before the contents do. Without this, a power cut soon after an
/// update could leave empty programs and no old ones.
fn write_through(program: &Path) -> io::Result<()> {
    // Windows wants to be allowed to write for this.
    let file = std::fs::OpenOptions::new().write(true).open(program)?;
    file.sync_all()
}

fn write_through_names(folder: &Path) -> io::Result<()> {
    if cfg!(unix) {
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Moves `programs` from `new` to `folder`. A program that runs cannot be deleted on Windows
/// but can be renamed, and goes on from there. If one move fails, the earlier ones are undone.
pub(crate) fn replace(new: &Path, programs: &[String], folder: &Path) -> io::Result<()> {
    for program in programs {
        write_through(&new.join(program))?;
    }
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    for program in programs {
        let moved = swap(&new.join(program), &folder.join(program));
        match moved {
            Ok(old) => done.push((folder.join(program), old)),
            Err(e) => {
                for (place, old) in done.into_iter().rev() {
                    put_back(&place, old.as_deref());
                }
                return Err(e);
            }
        }
    }
    // Until here the old programs are all there is to go back to.
    write_through_names(folder)?;
    sweep(folder, programs);
    Ok(())
}

/// Puts `new` at `place`; the program that was there is returned under its new name.
fn swap(new: &Path, place: &Path) -> io::Result<Option<PathBuf>> {
    let old = match place.symlink_metadata() {
        Ok(_) => {
            let old = old_name(place);
            set_aside(place, &old)?;
            Some(old)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Err(e) = std::fs::rename(new, place) {
        put_back(place, old.as_deref());
        return Err(e);
    }
    Ok(old)
}

/// Keeps the program at `place` as `old`. Where the system can, `place` is never empty: the new
/// program is then moved over the old one.
fn set_aside(place: &Path, old: &Path) -> io::Result<()> {
    if cfg!(unix) && std::fs::hard_link(place, old).is_ok() {
        return Ok(());
    }
    std::fs::rename(place, old)
}

/// As good as it gets: the reason for coming here is reported in any case.
fn put_back(place: &Path, old: Option<&Path>) {
    // Where nothing was, a new program is better than none.
    if let Some(old) = old {
        // Out of the way first: Windows does not rename onto a program that runs.
        if cfg!(windows) {
            let _ = std::fs::rename(place, old_name(place));
        }
        let _ = std::fs::rename(old, place);
    }
}

fn old_name(place: &Path) -> PathBuf {
    let stem = place.file_stem().unwrap_or_default().to_string_lossy();
    let end = std::env::consts::EXE_SUFFIX;
    let mut now = now_ms();
    loop {
        // The installers take the last one by name, so all of them write the time alike.
        let old = place.with_file_name(format!("{stem}{OLD}{}{end}", stamp(now)));
        if old.symlink_metadata().is_err() {
            return old;
        }
        now += 1;
    }
}

/// Deletes old programs that nothing runs any more.
fn sweep(folder: &Path, programs: &[String]) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = programs.iter().any(|p| {
            let stem = p.strip_suffix(std::env::consts::EXE_SUFFIX).unwrap_or(p);
            let rest = name.strip_prefix(stem).and_then(|r| r.strip_prefix(OLD));
            rest.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        });
        if ours {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    fn read(dir: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn names(dir: &tempfile::TempDir) -> Vec<String> {
        let entries = std::fs::read_dir(dir.path()).unwrap().flatten();
        let mut names: Vec<_> = entries
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn programs_are_replaced_and_other_files_stay() {
        let programs = [crate::file_name("weavr-core"), crate::file_name("weavr")];
        // An archive holds the licences too (ci/notices.py). They are not installed.
        let new = folder(&[
            (&programs[0], "new core"),
            (&programs[1], "new"),
            ("LICENSE", "theirs"),
        ]);
        let left = format!("weavr{OLD}2026{}", std::env::consts::EXE_SUFFIX);
        let place = folder(&[
            (&programs[1], "old"),
            (&left, "older"),
            ("weavr.old-notes.txt", "mine"),
            ("other", "x"),
        ]);
        replace(new.path(), &programs, place.path()).unwrap();
        assert_eq!(read(&place, &programs[0]), "new core");
        assert_eq!(read(&place, &programs[1]), "new");
        let mut wanted = vec![
            "other".to_owned(),
            "weavr.old-notes.txt".to_owned(),
            programs[0].clone(),
            programs[1].clone(),
        ];
        wanted.sort();
        assert_eq!(names(&place), wanted);
    }

    #[test]
    fn a_name_is_never_used_twice() {
        let place = folder(&[("weavr", "old")]);
        let program = place.path().join("weavr");
        let first = old_name(&program);
        // As many as fit into the time this takes, and then some.
        for _ in 0..50 {
            let next = old_name(&program);
            std::fs::write(&next, "").unwrap();
        }
        assert_eq!(names(&place).len(), 51);
        assert!(first.to_string_lossy().contains(".old-20"));
    }

    #[test]
    fn undoing_never_leaves_an_empty_place() {
        let programs = [crate::file_name("weavr-core"), crate::file_name("weavr")];
        let new = folder(&[(&programs[0], "new core"), (&programs[1], "new")]);
        let place = folder(&[]);
        let done = swap(
            &new.path().join(&programs[0]),
            &place.path().join(&programs[0]),
        );
        put_back(&place.path().join(&programs[0]), done.unwrap().as_deref());
        assert_eq!(read(&place, &programs[0]), "new core");
    }

    #[test]
    fn one_update_at_a_time_and_no_file_stays() {
        let place = folder(&[("weavr", "x")]);
        let held = lock(place.path()).unwrap();
        assert!(held.is_some());
        assert!(lock(place.path()).unwrap().is_none());
        drop(held);
        assert_eq!(names(&place), ["weavr"]);
        assert!(lock(place.path()).unwrap().is_some());
    }

    #[test]
    fn what_a_cut_off_update_left_goes() {
        let place = folder(&[("weavr", "x"), (".weavr-update-notes", "mine")]);
        let left = place.path().join(format!("{WORK}abc"));
        std::fs::create_dir_all(left.join("new")).unwrap();
        std::fs::write(left.join("new/weavr"), "half").unwrap();
        remove_leftovers(place.path());
        assert_eq!(names(&place), [".weavr-update-notes", "weavr"]);
    }

    #[test]
    fn a_failure_half_way_puts_the_old_programs_back() {
        let programs = [crate::file_name("weavr-core"), crate::file_name("weavr")];
        // The second new program is missing.
        let new = folder(&[(&programs[0], "new core")]);
        let place = folder(&[(&programs[0], "old core"), (&programs[1], "old")]);
        assert!(replace(new.path(), &programs, place.path()).is_err());
        assert_eq!(read(&place, &programs[0]), "old core");
        assert_eq!(read(&place, &programs[1]), "old");
    }
}
