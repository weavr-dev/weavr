//! New releases (ADR-0017): looks at weavr.dev, has GitHub confirm what is newer (ADR-0023),
//! checks what it downloads, and puts the new programs in place of the old ones. Programs that
//! run go on as they are; nothing here ends or restarts one.
//!
//! The check asks for public files and sends nothing about the person or the computer beyond
//! what every download does.

mod archive;
mod install;
mod release;
mod store;
mod time;

use std::path::{Path, PathBuf};
use std::time::Duration;

pub use release::{Release, Source, on_this_computer};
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
    #[error("GitHub gives no word on the release: {0}")]
    GithubUnreachable(String),
    #[error("GitHub holds no {0} yet")]
    NotAtGithub(String),
    #[error("weavr.dev and GitHub name different files for {0}")]
    SourcesDiffer(String),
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
            UpdateError::GithubUnreachable(_) => "update_github_unreachable",
            UpdateError::NotAtGithub(_) => "update_not_at_github",
            UpdateError::SourcesDiffer(_) => store::SOURCES_DIFFER,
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
    /// When that build was made, in seconds after the Unix epoch, if it says.
    pub built_at: Option<u64>,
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
        // A package manager may start the programs through links in another folder.
        let real = self.programs.iter().filter_map(|program| {
            let program = self.folder.join(file_name(program)).canonicalize().ok()?;
            program.parent().map(Path::to_path_buf)
        });
        let managed = real.chain([self.folder.clone()]).any(|folder| {
            let folder = folder.to_string_lossy().replace('\\', "/");
            let folder = format!("{}/", folder.to_ascii_lowercase());
            MANAGED.iter().any(|part| folder.contains(part))
        });
        match managed {
            true => Err(UpdateError::Managed),
            false => Ok(()),
        }
    }
}

/// Folders package managers keep programs in; what they do not know of they would undo.
const MANAGED: [&str; 6] = [
    "/winget/packages/",
    "/winget/links/",
    "/scoop/apps/",
    "/chocolatey/lib/",
    "/cellar/",
    "/nix/store/",
];

/// How long the new program may take to say its version.
const TRIAL: Duration = Duration::from_secs(30);

/// Whether there is something newer than `place` has, without installing it. Only what GitHub
/// confirmed counts, so nothing gets past that on its way to being installed.
pub async fn look(
    source: &Source,
    store: &Store,
    place: &Place,
) -> Result<Option<Release>, UpdateError> {
    let found = confirmed(source, store, place).await;
    let kept = store.looked(&found);
    let found = found?;
    kept?;
    Ok(found)
}

async fn confirmed(
    source: &Source,
    store: &Store,
    place: &Place,
) -> Result<Option<Release>, UpdateError> {
    let release = source.latest().await?;
    if !release.newer_than(place, store.load().installed.as_ref()) {
        return Ok(None);
    }
    source.confirm(&release).await?;
    Ok(Some(release))
}

/// Looks, and installs what is newer. Everything is checked before the first program is
/// touched, and a failure half way puts the old programs back.
pub async fn update(source: &Source, store: &Store, place: &Place) -> Result<Outcome, UpdateError> {
    place.updates_itself()?;
    let lock = install::lock(&place.folder).map_err(UpdateError::Replace)?;
    let Some(_held) = lock else {
        return Err(UpdateError::Busy);
    };
    install::remove_leftovers(&place.folder);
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
        .prefix(install::WORK)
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

/// The build that `program` in `folder` names when asked for its version. `None`: it is not
/// there, or does not say.
pub async fn build_of(folder: &Path, program: &str) -> Option<String> {
    let file = folder.join(file_name(program));
    if !file.is_file() {
        return None;
    }
    let mut command = quiet(&file);
    command.arg("--version").kill_on_drop(true);
    let said = tokio::time::timeout(TRIAL, command.output()).await.ok()?;
    let said = String::from_utf8(said.ok()?.stdout).ok()?;
    let build = said.trim().strip_prefix(program)?.trim();
    (!build.is_empty()).then(|| build.to_owned())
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
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_copy_of_a_package_manager_is_left_alone() {
        let code = |build: &str, folder: &str| {
            let place = Place {
                build: build.into(),
                built_at: None,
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
            (
                r"C:\Users\elif\AppData\Local\Microsoft\WinGet\Links",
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

    #[cfg(unix)]
    #[test]
    fn a_link_into_a_package_managers_folder_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("Cellar/weavr/0.1.0/bin");
        let links = dir.path().join("bin");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir(&links).unwrap();
        std::fs::write(real.join("weavr-core"), "").unwrap();
        std::os::unix::fs::symlink(real.join("weavr-core"), links.join("weavr-core")).unwrap();
        let place = Place {
            build: "0.1.0+abc1234".into(),
            built_at: None,
            folder: links,
            programs: vec!["weavr-core".into()],
        };
        assert!(matches!(place.updates_itself(), Err(UpdateError::Managed)));
    }
}
