//! New releases (ADR-0017): looks at weavr.dev, checks what it downloads, and puts the new
//! programs in place of the old ones. Programs that run go on as they are; nothing here ends
//! or restarts one.
//!
//! The check asks for one public file and sends nothing about the person or the computer
//! beyond what every download does.

mod archive;
mod install;
mod release;
mod store;

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use release::{Release, Source};
pub use store::{Installed, State, Store};

/// Why there is no new version now. The surfaces word it by [`UpdateError::code`].
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("this copy was built by hand and does not update itself")]
    NotARelease,
    #[error("a package manager installed this copy and updates it")]
    Managed,
    #[error("another update is running")]
    Busy,
    #[error("a release address is not allowed: {0}")]
    Address(String),
    #[error("cannot reach the releases: {0}")]
    Unreachable(String),
    #[error("the release list cannot be read: {0}")]
    List(String),
    #[error("there is no build for {0}")]
    NoBuild(String),
    #[error("the download is damaged or was changed")]
    Checksum,
    #[error("the download cannot be unpacked: {0}")]
    Archive(String),
    #[error("the new program does not run here: {0}")]
    DoesNotRun(String),
    #[error("the programs cannot be replaced: {0}")]
    Replace(std::io::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl UpdateError {
    /// Stable, for surfaces and scripts (WR-CODE-17).
    pub fn code(&self) -> &'static str {
        match self {
            UpdateError::NotARelease => "update_not_a_release",
            UpdateError::Managed => "update_managed",
            UpdateError::Busy => "update_busy",
            UpdateError::Address(_) | UpdateError::List(_) => "update_list_unreadable",
            UpdateError::Unreachable(_) => "update_unreachable",
            UpdateError::NoBuild(_) => "update_no_build",
            UpdateError::Checksum => "update_checksum",
            UpdateError::Archive(_) | UpdateError::DoesNotRun(_) => "update_broken",
            UpdateError::Replace(_) | UpdateError::Io(_) => "update_not_writable",
        }
    }
}

/// One installed copy of Weavr.
#[derive(Debug, Clone)]
pub struct Place {
    /// `<version>+<commit>` of the running program; without a commit it was built by hand.
    pub build: String,
    /// Where its programs lie.
    pub folder: PathBuf,
    /// Their names without `.exe`, in the order they are replaced: the core comes first, so
    /// that a surface never meets a core older than itself after an interrupted update.
    pub programs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    Updated(Release),
}

impl Place {
    /// Whether this copy may change itself: a released build that no package manager keeps.
    pub fn updates_itself(&self) -> Result<(), UpdateError> {
        if !release::is_release(&self.build) {
            return Err(UpdateError::NotARelease);
        }
        let folder = self.folder.to_string_lossy().replace('\\', "/");
        let folder = format!("{}/", folder.to_ascii_lowercase());
        match MANAGED.iter().any(|part| folder.contains(part)) {
            true => Err(UpdateError::Managed),
            false => Ok(()),
        }
    }
}

/// Folders package managers keep programs in; what they do not know of they would undo.
const MANAGED: [&str; 5] = [
    "/winget/packages/",
    "/scoop/apps/",
    "/chocolatey/lib/",
    "/cellar/",
    "/nix/store/",
];

/// How long the new program may take to say its version.
const TRIAL: Duration = Duration::from_secs(30);

/// Whether there is something newer than `place` has, without changing anything.
pub async fn look(
    source: &Source,
    store: &Store,
    place: &Place,
) -> Result<Option<Release>, UpdateError> {
    let release = source.latest().await?;
    let state = store.load();
    Ok(release
        .newer_than(&place.build, state.installed.as_ref())
        .then_some(release))
}

/// Looks, and installs what is newer. Everything is checked before the first program is
/// touched, and a failure half way puts the old programs back.
pub async fn update(source: &Source, store: &Store, place: &Place) -> Result<Outcome, UpdateError> {
    place.updates_itself()?;
    let _lock = store.lock()?;
    let done = run(source, store, place).await;
    store.note(&done)?;
    done
}

async fn run(source: &Source, store: &Store, place: &Place) -> Result<Outcome, UpdateError> {
    let Some(release) = look(source, store, place).await? else {
        return Ok(Outcome::UpToDate);
    };
    // Beside the programs: a move within one disk either happens or does not.
    let work = tempfile::Builder::new()
        .prefix(".weavr-update-")
        .tempdir_in(&place.folder)
        .map_err(UpdateError::Replace)?;
    let packed = work.path().join(source.archive_name());
    source.download(&release, &packed).await?;
    let unpacked = work.path().join("new");
    archive::unpack(&packed, &unpacked).await?;
    let programs = archive::programs(&unpacked, &place.programs)?;
    for program in &programs {
        try_out(&unpacked.join(program)).await?;
    }
    install::replace(&unpacked, &programs, &place.folder).map_err(UpdateError::Replace)?;
    Ok(Outcome::Updated(release))
}

/// A build for another system, or one a virus scanner stops, is noticed before it replaces a
/// working program.
async fn try_out(program: &Path) -> Result<(), UpdateError> {
    let failed = |why: String| UpdateError::DoesNotRun(why);
    let mut command = quiet(program);
    command.arg("--version").kill_on_drop(true);
    let said = tokio::time::timeout(TRIAL, command.output())
        .await
        .map_err(|_| failed("no answer".into()))?
        .map_err(|e| failed(e.to_string()))?;
    if said.status.success() {
        Ok(())
    } else {
        Err(failed(said.status.to_string()))
    }
}

/// A command that opens no window and reads no input.
fn quiet(program: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    command.stdin(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn file_name(program: &str) -> String {
    format!("{program}{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_of_a_package_manager_is_left_alone() {
        let code = |build: &str, folder: &str| {
            let place = Place {
                build: build.into(),
                folder: folder.into(),
                programs: Vec::new(),
            };
            place.updates_itself().err().map(|e| e.code())
        };
        let managed = Some("update_managed");
        let released = "0.1.0+abc1234";
        for (folder, expected) in [
            (
                r"C:\Users\elif\AppData\Local\Microsoft\WinGet\Packages\Weavr",
                managed,
            ),
            (r"C:\Users\elif\scoop\apps\weavr\current", managed),
            ("/opt/homebrew/Cellar/weavr/0.1.0/bin", managed),
            (r"C:\Users\elif\AppData\Local\Programs\weavr", None),
            ("/home/nix/.local/bin", None),
        ] {
            assert_eq!(code(released, folder), expected, "{folder}");
        }
        assert_eq!(
            code("0.1.0", "/home/elif/bin"),
            Some("update_not_a_release")
        );
    }
}
