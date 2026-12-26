//! The three forms of a message (`count-1`, 3.2). A value that is not allowed cannot be put into
//! one, so nothing else can be sent.

use serde::{Deserialize, Serialize};

use crate::CountError;

/// The longest names GitHub gives, for an owner and for a repository.
const LONGEST_OWNER: usize = 39;
const LONGEST_REPOSITORY: usize = 100;

/// Three numbers with dots, as a release is called.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(String);

impl TryFrom<String> for Version {
    type Error = CountError;

    fn try_from(text: String) -> Result<Version, CountError> {
        let plain = |part: &str| {
            let digits = part.bytes().all(|b| b.is_ascii_digit());
            digits && part.parse().is_ok_and(|n: u32| n.to_string() == part)
        };
        match text.split('.').count() == 3 && text.split('.').all(plain) {
            true => Ok(Version(text)),
            false => Err(CountError::Invalid),
        }
    }
}

impl From<Version> for String {
    fn from(version: Version) -> String {
        version.0
    }
}

/// `owner/repository` on GitHub, in lower case.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ModName(String);

impl TryFrom<String> for ModName {
    type Error = CountError;

    fn try_from(text: String) -> Result<ModName, CountError> {
        let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        let part = |part: &str, longest: usize| {
            let length = (1..=longest).contains(&part.len());
            length && part.bytes().all(allowed) && !matches!(part, "." | "..")
        };
        match text.split_once('/') {
            Some((owner, repository))
                if part(owner, LONGEST_OWNER) && part(repository, LONGEST_REPOSITORY) =>
            {
                Ok(ModName(text.to_ascii_lowercase()))
            }
            _ => Err(CountError::Invalid),
        }
    }
}

impl From<ModName> for String {
    fn from(name: ModName) -> String {
        name.0
    }
}

/// The systems Weavr is released for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    Windows,
    Macos,
    Linux,
}

impl System {
    /// By its name in `std::env::consts::OS`.
    pub(crate) fn named(name: &str) -> Option<System> {
        [System::Windows, System::Macos, System::Linux]
            .into_iter()
            .find(|system| system.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            System::Windows => "windows",
            System::Macos => "macos",
            System::Linux => "linux",
        }
    }
}

/// One message. A mod goes alone (M-5): there is no form that names two, or a mod and a version.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "lowercase")]
pub enum Message {
    Weavr { version: Version, system: System },
    App { version: Version, system: System },
    Mod { r#mod: ModName },
}

impl Message {
    /// Exactly what is sent, and what surfaces show (AC-13). The values hold nothing that JSON
    /// would have to escape.
    pub fn text(&self) -> String {
        match self {
            Message::Weavr { version, system } => program("weavr", version, *system),
            Message::App { version, system } => program("app", version, *system),
            Message::Mod { r#mod } => format!(r#"{{"format":1,"of":"mod","mod":"{}"}}"#, r#mod.0),
        }
    }

    /// Whether both are the same message of a day, though the version may differ.
    pub(crate) fn same_kind(&self, other: &Message) -> bool {
        match (self, other) {
            (Message::Weavr { .. }, Message::Weavr { .. }) => true,
            (Message::App { .. }, Message::App { .. }) => true,
            (Message::Mod { r#mod: one }, Message::Mod { r#mod: two }) => one == two,
            _ => false,
        }
    }
}

fn program(of: &str, version: &Version, system: System) -> String {
    let (version, system) = (&version.0, system.name());
    format!(r#"{{"format":1,"of":"{of}","version":"{version}","system":"{system}"}}"#)
}
