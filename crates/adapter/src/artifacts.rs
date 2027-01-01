//! What an agent published, as its tool's own record says it (`session-19`).

use std::path::{Path, PathBuf};

/// One time that something was published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub title: String,
    /// Where it stands, behind the tool's own login.
    pub url: Option<String>,
    /// Its files: the name under which each was published, and where it was then. The first one is
    /// what is opened.
    pub files: Vec<(String, PathBuf)>,
}

/// Reads on in the record of one process of a tool.
pub trait Publishes: Send {
    /// What was published since the last look. The first look only notes how far the record is.
    fn read(&mut self, home: &Path, pid: u32) -> Vec<Published>;
}

/// For the tool with this stable name; `None` where nothing is known of it.
pub fn publishes(tool: &str) -> Option<Box<dyn Publishes>> {
    crate::tools::by_id(tool)?.publishes()
}
