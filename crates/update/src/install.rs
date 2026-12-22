//! Putting new programs in place of old ones that may be running.

use std::io;
use std::path::{Path, PathBuf};

/// The mark of an old program that could not be deleted yet, as in the Windows installer.
const OLD: &str = ".old-";

/// Moves `programs` from `new` to `folder`. A program that runs cannot be deleted on Windows
/// but can be renamed, and goes on from there. If one move fails, the earlier ones are undone.
pub(crate) fn replace(new: &Path, programs: &[String], folder: &Path) -> io::Result<()> {
    sweep(folder, programs);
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
    sweep(folder, programs);
    Ok(())
}

/// Puts `new` at `place`; the program that was there is returned under its new name.
fn swap(new: &Path, place: &Path) -> io::Result<Option<PathBuf>> {
    let old = match place.symlink_metadata() {
        Ok(_) => {
            let old = old_name(place);
            std::fs::rename(place, &old)?;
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

/// As good as it gets: the reason for coming here is reported in any case.
fn put_back(place: &Path, old: Option<&Path>) {
    if let Some(old) = old {
        // Out of the way first: Windows does not rename onto a program that runs.
        let _ = std::fs::rename(place, old_name(place));
        let _ = std::fs::rename(old, place);
    } else {
        let _ = std::fs::remove_file(place);
    }
}

fn old_name(place: &Path) -> PathBuf {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = since.map_or(0, |d| d.as_nanos());
    let stem = place.file_stem().unwrap_or_default().to_string_lossy();
    let end = std::env::consts::EXE_SUFFIX;
    place.with_file_name(format!("{stem}{OLD}{now}{end}"))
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
        let new = folder(&[(&programs[0], "new core"), (&programs[1], "new")]);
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
