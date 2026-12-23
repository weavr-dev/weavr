//! The list of releases, and getting one.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::time::{A_DAY, iso_date, now_secs};
use crate::{Installed, Place, UpdateError, file_name};

const RELEASES: &str = "https://weavr.dev/releases";
/// Far above any build; stops a wrong address from filling the disk.
const LARGEST: u64 = 300 * 1024 * 1024;
const LONGEST_LIST: usize = 256 * 1024;
const CONNECT: Duration = Duration::from_secs(20);
/// Without a byte for this long, a download is given up.
const SILENCE: Duration = Duration::from_secs(60);

/// A build for this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub commit: String,
    /// `YYYY-MM-DDTHH:MM:SSZ`, when it was published.
    pub date: String,
    pub url: String,
    pub sha256: String,
    /// The SHA-256 of each program in it, by its name without `.exe`; may be left out.
    #[serde(default)]
    pub programs: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct List {
    version: String,
    commit: String,
    date: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    /// A system may carry an older build than the others; then these are that build's.
    version: Option<String>,
    commit: Option<String>,
    date: Option<String>,
    url: String,
    sha256: String,
    #[serde(default)]
    programs: BTreeMap<String, String>,
}

/// The commit of a released build; `None` for one built by hand.
fn commit_of(build: &str) -> Option<&str> {
    build.split_once('+').map(|(_, commit)| commit)
}

pub(crate) fn is_release(build: &str) -> bool {
    commit_of(build).is_some_and(|c| !c.is_empty())
}

impl Release {
    /// Releases between two version numbers differ in their commit only, so the date decides
    /// what is newer: a list served from an old copy must not bring an older build back. A date
    /// that is still to come is a mistake, and once kept it would hide every later release.
    ///
    /// The programs come from different repositories, and only the core names its commit. So
    /// whether a release is here already is told by the programs themselves, if the list knows
    /// them, and by commits only otherwise.
    pub(crate) fn newer_than(&self, place: &Place, installed: Option<&Installed>) -> bool {
        let Some(running) = commit_of(&place.build) else {
            return false;
        };
        if self.date > iso_date(now_secs() + A_DAY) {
            return false;
        }
        let named = || self.commit == running || installed.is_some_and(|i| i.commit == self.commit);
        if self.is_in(place).unwrap_or_else(named) {
            return false;
        }
        let built = place.built_at.map(iso_date);
        built.is_none_or(|built| built < self.date) && installed.is_none_or(|i| i.date < self.date)
    }

    /// Whether the programs of `place` are those of this release. `None`: the list does not
    /// say what they are.
    fn is_in(&self, place: &Place) -> Option<bool> {
        let known = |program: &String| {
            Some((
                place.folder.join(file_name(program)),
                self.programs.get(program)?,
            ))
        };
        let known: Vec<_> = place.programs.iter().filter_map(known).collect();
        let same = |(file, hash): &(_, &String)| {
            hash_of(file).is_some_and(|h| h.eq_ignore_ascii_case(hash))
        };
        (!known.is_empty()).then(|| known.iter().all(same))
    }
}

fn hash_of(file: &PathBuf) -> Option<String> {
    Some(hex(&Sha256::digest(std::fs::read(file).ok()?)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where releases come from, and for which system.
#[derive(Debug, Clone)]
pub struct Source {
    base: String,
    target: String,
}

/// Protected, or this computer.
fn may_use(address: &str) -> bool {
    reqwest::Url::parse(address).is_ok_and(|url| {
        url.username().is_empty()
            && url.password().is_none()
            && (url.scheme() == "https" || is_local(&url))
    })
}

fn is_local(url: &reqwest::Url) -> bool {
    url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
}

/// Where the list lies. The variable is for tests: the service keeps the environment of
/// whoever started it, so an address elsewhere would quietly become the source of every update.
fn base(named: Option<String>) -> Result<String, UpdateError> {
    match named.filter(|b| !b.is_empty()) {
        None => Ok(RELEASES.to_owned()),
        Some(named) => match reqwest::Url::parse(&named) {
            Ok(url) if is_local(&url) && may_use(&named) => Ok(named),
            _ => Err(UpdateError::Address(named)),
        },
    }
}

impl Source {
    /// weavr.dev, for the system this program was built for; `WEAVR_RELEASES_URL` may name this
    /// computer instead.
    pub fn from_env() -> Result<Source, UpdateError> {
        let base = base(std::env::var("WEAVR_RELEASES_URL").ok())?;
        let system = std::env::consts::OS;
        let target = format!("{system}-{}", std::env::consts::ARCH);
        Source::new(&base, &target)
    }

    /// Releases of `part` lie in a folder of that name, with a list of their own.
    pub fn part(&self, part: &str) -> Source {
        Source {
            base: format!("{}/{part}", self.base),
            target: self.target.clone(),
        }
    }

    pub fn new(base: &str, target: &str) -> Result<Source, UpdateError> {
        if !may_use(base) {
            return Err(UpdateError::Address(base.to_owned()));
        }
        Ok(Source {
            base: base.trim_end_matches('/').to_owned(),
            target: target.to_owned(),
        })
    }

    pub(crate) fn archive_name(&self) -> &'static str {
        match self.target.starts_with("windows-") {
            true => "weavr.zip",
            false => "weavr.tar.gz",
        }
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response, UpdateError> {
        let away = |e: reqwest::Error| UpdateError::Unreachable(e.without_url().to_string());
        // Not to an unprotected address, whatever the first one answers.
        let hops = reqwest::redirect::Policy::custom(|hop| {
            if hop.previous().len() > 5 || !may_use(hop.url().as_str()) {
                hop.error("redirected to an address that is not allowed")
            } else {
                hop.follow()
            }
        });
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT)
            .read_timeout(SILENCE)
            .redirect(hops)
            .build()
            .map_err(away)?;
        let reply = http.get(url).send().await.map_err(away)?;
        reply.error_for_status().map_err(away)
    }

    /// The newest release for this system.
    pub async fn latest(&self) -> Result<Release, UpdateError> {
        // The query passes caches on the way, which may hold yesterday's list.
        let list = format!("{}/latest.json?v={}", self.base, now_secs());
        let mut reply = self.get(&list).await?;
        let mut text = Vec::new();
        while let Some(part) = chunk(&mut reply).await? {
            text.extend_from_slice(&part);
            if text.len() > LONGEST_LIST {
                return Err(UpdateError::List("too long".into()));
            }
        }
        self.read_list(&text)
    }

    fn read_list(&self, text: &[u8]) -> Result<Release, UpdateError> {
        // A page instead of the list: a login page of a hotel, or a host that asks for a
        // browser. The next try may get through.
        if text.trim_ascii_start().starts_with(b"<") {
            return Err(UpdateError::Unreachable("a web page answered".into()));
        }
        let mut list: List =
            serde_json::from_slice(text).map_err(|e| UpdateError::List(e.to_string()))?;
        let Some(ours) = list.targets.remove(&self.target) else {
            return Err(UpdateError::NoBuild(self.target.clone()));
        };
        if !may_use(&ours.url) {
            return Err(UpdateError::Address(ours.url));
        }
        let hash = ours.sha256.to_ascii_lowercase();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(UpdateError::List("no SHA-256".into()));
        }
        let date = ours.date.unwrap_or(list.date);
        if date.len() != 20 || !date.ends_with('Z') {
            return Err(UpdateError::List("no date".into()));
        }
        Ok(Release {
            version: ours.version.unwrap_or(list.version),
            commit: ours.commit.unwrap_or(list.commit),
            date,
            url: ours.url,
            sha256: hash,
            programs: ours.programs,
        })
    }

    /// Writes the build to `file`; if its SHA-256 is another one, the file is gone again.
    pub(crate) async fn download(&self, release: &Release, file: &Path) -> Result<(), UpdateError> {
        let mut reply = self.get(&release.url).await?;
        let mut out = std::fs::File::create(file)?;
        let (mut hash, mut length) = (Sha256::new(), 0);
        while let Some(part) = chunk(&mut reply).await? {
            length += part.len() as u64;
            if length > LARGEST {
                break;
            }
            hash.update(&part);
            out.write_all(&part)?;
        }
        out.sync_all()?;
        drop(out);
        let got = hex(&hash.finalize());
        if length > LARGEST || got != release.sha256 {
            std::fs::remove_file(file)?;
            return Err(UpdateError::Checksum);
        }
        Ok(())
    }
}

async fn chunk(reply: &mut reqwest::Response) -> Result<Option<Vec<u8>>, UpdateError> {
    let part = reply.chunk().await;
    part.map(|p| p.map(|bytes| bytes.to_vec()))
        .map_err(|e| UpdateError::Unreachable(e.without_url().to_string()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn release(commit: &str, date: &str) -> Release {
        Release {
            version: "0.1.0".into(),
            commit: commit.into(),
            date: date.into(),
            url: "https://weavr.dev/x".into(),
            sha256: "0".repeat(64),
            programs: BTreeMap::new(),
        }
    }

    fn place(build: &str, built_at: Option<u64>) -> Place {
        Place {
            build: build.into(),
            built_at,
            folder: "x".into(),
            programs: Vec::new(),
        }
    }

    #[test]
    fn a_copy_built_by_hand_has_nothing_newer() {
        let new = release("bbbbbbb", "2026-12-23T10:00:00Z");
        assert!(!new.newer_than(&place("0.1.0", None), None));
        assert!(new.newer_than(&place("0.1.0+aaaaaaa", None), None));
        assert!(!new.newer_than(&place("0.1.0+bbbbbbb", None), None));
    }

    /// The installer notes no update, so right after it only the program's own age tells.
    #[test]
    fn what_was_published_before_this_build_is_not_newer() {
        let new = release("bbbbbbb", "2026-12-23T10:00:00Z");
        // 2026-12-23T09:59:59Z and 10:00:01Z.
        for (built_at, newer) in [(1_798_019_999, true), (1_798_020_001, false)] {
            let here = place("0.1.0+aaaaaaa", Some(built_at));
            assert_eq!(new.newer_than(&here, None), newer);
        }
    }

    #[test]
    fn a_date_still_to_come_is_not_believed() {
        let here = place("0.1.0+aaaaaaa", None);
        let on = |secs: u64| release("bbbbbbb", &iso_date(secs)).newer_than(&here, None);
        assert!(on(now_secs() + 60), "clocks differ a little");
        assert!(!on(now_secs() + 2 * A_DAY));
    }

    #[test]
    fn an_old_copy_of_the_list_brings_no_older_build_back() {
        let installed = Installed {
            version: "0.1.0".into(),
            commit: "bbbbbbb".into(),
            date: "2026-12-23T10:00:00Z".into(),
        };
        let old = release("aaaaaaa", "2026-12-23T09:00:00Z");
        let same = release("bbbbbbb", "2026-12-23T10:00:00Z");
        let next = release("ccccccc", "2026-12-23T11:00:00Z");
        // The running program may still be the one from before the installed update.
        for (release, newer) in [(old, false), (same, false), (next, true)] {
            let here = place("0.1.0+9999999", None);
            assert_eq!(release.newer_than(&here, Some(&installed)), newer);
        }
    }

    #[test]
    fn only_protected_addresses_are_used() {
        for good in [
            "https://weavr.dev/releases",
            "http://127.0.0.1:81/r",
            "http://localhost",
        ] {
            assert!(may_use(good), "{good}");
        }
        for bad in [
            "http://weavr.dev",
            "http://127.0.0.1.evil.example/",
            "http://localhost.evil.example",
            "http://localhost@evil.example/a",
            "http://127.0.0.1@evil.example",
            "https://localhost@evil.example/a",
            "file:///x",
            "",
        ] {
            assert!(!may_use(bad), "{bad}");
            assert!(Source::new(bad, "linux-x86_64").is_err(), "{bad}");
        }
    }

    #[test]
    fn the_variable_names_only_this_computer() {
        assert_eq!(base(None).unwrap(), RELEASES);
        assert_eq!(base(Some(String::new())).unwrap(), RELEASES);
        let here = "http://127.0.0.1:81/r";
        assert_eq!(base(Some(here.into())).unwrap(), here);
        for elsewhere in ["https://evil.example/releases", "http://x@localhost/", "x"] {
            assert!(base(Some(elsewhere.into())).is_err(), "{elsewhere}");
        }
    }

    /// Between two version numbers some systems keep the build they had.
    #[test]
    fn an_older_build_of_one_system_keeps_its_name() {
        let source = Source::new("https://weavr.dev/releases", "macos-aarch64").unwrap();
        let hash = "0".repeat(64);
        let list = format!(
            r#"{{"version":"0.2.0","commit":"bbbbbbb","date":"2026-12-23T10:00:00Z","targets":
            {{"macos-aarch64":{{"version":"0.1.0","commit":"aaaaaaa","date":"2026-12-01T10:00:00Z",
            "url":"https://weavr.dev/a","sha256":"{hash}"}}}}}}"#
        );
        let read = source.read_list(list.as_bytes()).unwrap();
        assert_eq!(read.commit, "aaaaaaa");
        assert!(!read.newer_than(&place("0.1.0+aaaaaaa", None), None));
    }

    #[test]
    fn a_list_is_read_strictly() {
        let source = Source::new("https://weavr.dev/releases/", "windows-x86_64").unwrap();
        let list = |url: &str, sha: &str| {
            format!(
                r#"{{"version":"0.1.0","commit":"abc1234","date":"2026-12-23T10:00:00Z","new":1,
                "targets":{{"windows-x86_64":{{"version":"0.0.9","url":"{url}","sha256":"{sha}"}}}}}}"#
            )
        };
        let hash = "AB".repeat(32);
        let read = source.read_list(list("https://weavr.dev/a.zip", &hash).as_bytes());
        let read = read.unwrap();
        assert_eq!(
            (read.version.as_str(), read.commit.as_str()),
            ("0.0.9", "abc1234")
        );
        assert_eq!(read.sha256, "ab".repeat(32));
        let code = |text: &str| source.read_list(text.as_bytes()).unwrap_err().code();
        assert_eq!(
            code(&list("http://weavr.dev/a", &hash)),
            "update_list_unreadable"
        );
        assert_eq!(
            code(&list("https://weavr.dev/a", "short")),
            "update_list_unreadable"
        );
        assert_eq!(code("[]"), "update_list_unreadable");
        assert_eq!(code("\n<!doctype html>"), "update_unreachable");
        let other = Source::new("https://weavr.dev", "plan9-mips").unwrap();
        let text = list("https://weavr.dev/a", &hash);
        let none = other.read_list(text.as_bytes()).unwrap_err();
        assert_eq!(none.code(), "update_no_build");
    }
}
