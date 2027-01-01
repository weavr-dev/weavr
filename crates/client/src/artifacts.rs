//! What agents published and Weavr keeps a copy of, as surfaces see it (`session-19`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// What its person decided (3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSettings {
    /// Whether copies are kept. `None`: nobody was asked yet.
    #[serde(default)]
    pub on: Option<bool>,
    /// For how long; `None` until they are deleted.
    #[serde(default)]
    pub days: Option<u32>,
    /// How much room they may take together; `None` for no limit.
    #[serde(default)]
    pub most_mb: Option<u32>,
    /// The stable names of the tools whose work is left out.
    #[serde(default)]
    pub off: Vec<String>,
}

impl Default for ArtifactSettings {
    fn default() -> ArtifactSettings {
        ArtifactSettings {
            on: None,
            days: Some(30),
            most_mb: Some(500),
            off: Vec::new(),
        }
    }
}

/// One thing that was published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactView {
    pub id: String,
    pub title: String,
    /// The tool's stable name, and the one for people.
    pub tool: String,
    pub name: String,
    /// What its terminal was called then.
    pub alias: String,
    pub at_ms: i64,
    /// Where it stands, behind the tool's own login.
    #[serde(default)]
    pub url: Option<String>,
    /// The copy; `None` where there is none.
    #[serde(default)]
    pub file: Option<PathBuf>,
    /// The page with which a browser shows the copy of a web page.
    #[serde(default)]
    pub page: Option<PathBuf>,
    /// How much room the copy takes.
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub pinned: bool,
}
