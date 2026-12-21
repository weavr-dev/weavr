//! Where the local service keeps its state. `WEAVR_HOME` overrides the default (tests use it).

use std::io;
use std::path::{Path, PathBuf};

/// Files of one state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePaths {
    pub root: PathBuf,
    pub db: PathBuf,
    pub daemon_file: PathBuf,
    pub lock: PathBuf,
    pub log: PathBuf,
}

impl StatePaths {
    /// `WEAVR_HOME` if set, otherwise the user's local data directory (`…\AppData\Local\weavr` on Windows).
    pub fn resolve() -> io::Result<StatePaths> {
        if let Some(home) = std::env::var_os("WEAVR_HOME") {
            return Ok(StatePaths::at(Path::new(&home)));
        }
        let dirs = directories::ProjectDirs::from("dev", "weavr", "weavr")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
        Ok(StatePaths::at(dirs.data_local_dir()))
    }

    pub fn at(root: &Path) -> StatePaths {
        StatePaths {
            root: root.to_path_buf(),
            db: root.join("weavr.db"),
            daemon_file: root.join("daemon.json"),
            lock: root.join("daemon.lock"),
            log: root.join("daemon.log"),
        }
    }

    /// Creates the state directory, readable only by the current user on Unix (K-1).
    pub fn ensure_root(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.root, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}
