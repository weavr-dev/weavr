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
/// Confirms what weavr.dev lists (`update-3`). Every installed copy asks here for good: the
/// owner, the repositories and the names of tags and files do not change any more.
const GITHUB: &str = "https://github.com";
/// Far above any build; stops a wrong address from filling the disk.
const LARGEST: u64 = 300 * 1024 * 1024;
const LONGEST_LIST: usize = 256 * 1024;
const CONNECT: Duration = Duration::from_secs(20);
/// Without a byte for this long, a download is given up.
const SILENCE: Duration = Duration::from_secs(60);
/// For the whole answer of GitHub: one that drips would hold up every other update.
const ANSWER: Duration = Duration::from_secs(60);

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

/// A version as a number. Digits and two dots only: it becomes part of an address.
fn number(version: &str) -> Option<[u32; 3]> {
    let digits = |part: &str| {
        let plain = part.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| part.parse().ok()).flatten()
    };
    let parts: Option<Vec<u32>> = version.split('.').map(digits).collect();
    parts?.try_into().ok()
}

fn is_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A web page instead of a file: the login page of a hotel, a network that blocks the address, or
/// a host that asks for a browser. The next try may get through.
fn is_page(text: &[u8]) -> bool {
    text.trim_ascii_start().starts_with(b"<")
}

/// The SHA-256 of `file` in a list as `sha256sum` writes it: `<hash>  <file>` or `<hash> *<file>`.
fn listed(text: &str, file: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (hash, name) = line.split_once(' ')?;
        let name = name.strip_prefix([' ', '*'])?;
        (name == file && is_sha256(hash)).then(|| hash.to_ascii_lowercase())
    })
}

impl Release {
    /// Releases between two version numbers differ in their commit only, so the date decides
    /// what is newer: a list served from an old copy must not bring an older build back. A date
    /// that is still to come is a mistake, and once kept it would hide every later release.
    ///
    /// The programs come from different repositories, and only the core names its commit. So
    /// whether a release is here already is told by the programs themselves, if the list knows
    /// them, and by commits only otherwise.
    ///
    /// A lower number is never newer, whatever date the list gives it: GitHub keeps the old
    /// releases, so it would confirm one of them too (`update-3`).
    pub(crate) fn newer_than(&self, place: &Place, installed: Option<&Installed>) -> bool {
        let Some((version, running)) = place.build.split_once('+') else {
            return false;
        };
        if self.date > iso_date(now_secs() + A_DAY) {
            return false;
        }
        let here = number(version).max(installed.and_then(|i| number(&i.version)));
        if number(&self.version) < here {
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
    github: String,
    /// What is released on its own, if it is not Weavr itself.
    part: Option<String>,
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

/// The address on this computer that `WEAVR_RELEASES_URL` names, as in tests.
pub fn on_this_computer() -> Option<String> {
    let base = base(std::env::var("WEAVR_RELEASES_URL").ok()).ok()?;
    let local = reqwest::Url::parse(&base).is_ok_and(|url| is_local(&url));
    local.then(|| base.trim_end_matches('/').to_owned())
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
            part: Some(part.to_owned()),
            ..self.clone()
        }
    }

    /// GitHub's half lies on this computer only if the list does (tests): neither can be moved
    /// without the other, and nothing leaves the question out.
    pub fn new(base: &str, target: &str) -> Result<Source, UpdateError> {
        if !may_use(base) {
            return Err(UpdateError::Address(base.to_owned()));
        }
        let base = base.trim_end_matches('/').to_owned();
        let github = match reqwest::Url::parse(&base) {
            Ok(url) if is_local(&url) => format!("{base}/github"),
            _ => GITHUB.to_owned(),
        };
        Ok(Source {
            base,
            github,
            part: None,
            target: target.to_owned(),
        })
    }

    fn ending(&self) -> &'static str {
        match self.target.starts_with("windows-") {
            true => "zip",
            false => "tar.gz",
        }
    }

    pub(crate) fn archive_name(&self) -> String {
        format!("weavr.{}", self.ending())
    }

    /// Where GitHub names the SHA-256 of that version, and the name of this system's file there.
    fn at_github(&self, version: &str) -> (String, String) {
        let (target, ending) = (&self.target, self.ending());
        let releases =
            |repository: &str| format!("{}/weavr-dev/{repository}/releases/download", self.github);
        match &self.part {
            None => (
                format!("{}/v{version}/SHA256SUMS", releases("weavr")),
                format!("weavr-{version}-{target}.{ending}"),
            ),
            Some(part) => {
                let repository = format!("weavr-{part}");
                let file = format!("{repository}-{version}-{target}.{ending}");
                let releases = releases(&repository);
                (format!("{releases}/{part}-{version}/{file}.sha256"), file)
            }
        }
    }

    /// Whether GitHub names the same file for this version and system (`update-3`).
    pub(crate) async fn confirm(&self, release: &Release) -> Result<(), UpdateError> {
        self.confirm_within(ANSWER, release).await
    }

    async fn confirm_within(&self, limit: Duration, release: &Release) -> Result<(), UpdateError> {
        let (address, file) = self.at_github(&release.version);
        let silent = |why: &str| UpdateError::GithubUnreachable(why.to_owned());
        let answer = tokio::time::timeout(limit, self.text(&address)).await;
        let text = match answer.map_err(|_| silent("no answer in time"))? {
            Ok(None) => return Err(silent("too long")),
            Ok(Some(text)) if is_page(&text) => return Err(silent("a web page answered")),
            Ok(Some(text)) => text,
            Err(e) if e.status() == Some(reqwest::StatusCode::NOT_FOUND) => {
                return Err(UpdateError::NotAtGithub(file));
            }
            Err(e) => return Err(silent(&e.without_url().to_string())),
        };
        match listed(&String::from_utf8_lossy(&text), &file) {
            None => Err(UpdateError::NotAtGithub(file)),
            Some(hash) if hash == release.sha256 => Ok(()),
            Some(_) => Err(UpdateError::SourcesDiffer(file)),
        }
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response, reqwest::Error> {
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
            .build()?;
        http.get(url).send().await?.error_for_status()
    }

    /// A small file; `None` if it is not small.
    async fn text(&self, url: &str) -> Result<Option<Vec<u8>>, reqwest::Error> {
        let mut reply = self.get(url).await?;
        let mut text = Vec::new();
        while let Some(part) = reply.chunk().await? {
            text.extend_from_slice(&part);
            if text.len() > LONGEST_LIST {
                return Ok(None);
            }
        }
        Ok(Some(text))
    }

    /// The newest release for this system.
    pub async fn latest(&self) -> Result<Release, UpdateError> {
        // The query passes caches on the way, which may hold yesterday's list.
        let list = format!("{}/latest.json?v={}", self.base, now_secs());
        let text = self.text(&list).await.map_err(away)?;
        self.read_list(&text.ok_or_else(|| UpdateError::List("too long".into()))?)
    }

    fn read_list(&self, text: &[u8]) -> Result<Release, UpdateError> {
        if is_page(text) {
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
        if !is_sha256(&hash) {
            return Err(UpdateError::List("no SHA-256".into()));
        }
        let version = ours.version.unwrap_or(list.version);
        if number(&version).is_none() {
            return Err(UpdateError::List("no version number".into()));
        }
        let date = ours.date.unwrap_or(list.date);
        if date.len() != 20 || !date.ends_with('Z') {
            return Err(UpdateError::List("no date".into()));
        }
        Ok(Release {
            version,
            commit: ours.commit.unwrap_or(list.commit),
            date,
            url: ours.url,
            sha256: hash,
            programs: ours.programs,
        })
    }

    /// Writes the build to `file`; if its SHA-256 is another one, the file is gone again.
    pub(crate) async fn download(&self, release: &Release, file: &Path) -> Result<(), UpdateError> {
        let mut reply = self.get(&release.url).await.map_err(away)?;
        let mut out = std::fs::File::create(file)?;
        let (mut hash, mut length) = (Sha256::new(), 0);
        while let Some(part) = reply.chunk().await.map_err(away)? {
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

fn away(error: reqwest::Error) -> UpdateError {
    UpdateError::Unreachable(error.without_url().to_string())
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

    /// update-3 AC-5 and AC-8
    #[test]
    fn the_address_at_github_is_made_here() {
        let real = "https://weavr.dev/releases/";
        let sums = |base: &str, target: &str| {
            let source = Source::new(base, target).unwrap();
            (
                source.at_github("1.0.37"),
                source.part("app").at_github("1.0.10"),
            )
        };
        let (weavr, app) = sums(real, "windows-x86_64");
        let releases = "https://github.com/weavr-dev/weavr/releases/download";
        assert_eq!(weavr.0, format!("{releases}/v1.0.37/SHA256SUMS"));
        assert_eq!(weavr.1, "weavr-1.0.37-windows-x86_64.zip");
        let file = "weavr-app-1.0.10-windows-x86_64.zip";
        let releases = "https://github.com/weavr-dev/weavr-app/releases/download";
        assert_eq!(app.0, format!("{releases}/app-1.0.10/{file}.sha256"));
        assert_eq!(app.1, file);
        let (mac, _) = sums(real, "macos-aarch64");
        assert_eq!(mac.1, "weavr-1.0.37-macos-aarch64.tar.gz");
        // Only what lies on this computer has GitHub's half beside it.
        let (here, app) = sums("http://127.0.0.1:81/r", "linux-x86_64");
        let beside = "http://127.0.0.1:81/r/github/weavr-dev/";
        assert!(here.0.starts_with(beside) && app.0.starts_with(beside));
        let (elsewhere, _) = sums("https://127.0.0.1/r", "linux-x86_64");
        assert!(elsewhere.0.starts_with("https://github.com/weavr-dev/"));
    }

    #[test]
    fn only_digits_and_two_dots_are_a_number() {
        assert_eq!(number("1.0.37"), Some([1, 0, 37]));
        assert!(number("1.0.9") < number("1.0.10"));
        assert!(None < number("0.0.0"), "a build without a number is older");
        for wrong in [
            "",
            "1.0",
            "1.0.0.0",
            "1..0",
            "+1.0.0",
            "-1.0.0",
            "1.0.0-a",
            "1.0.0+a",
            " 1.0.0",
            "1.0.0/..",
            "1.0.99999999999",
            "1.0.\u{0661}",
        ] {
            assert_eq!(number(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_hash_is_taken_from_its_own_line_only() {
        let (ours, other) = ("AB".repeat(32), "0".repeat(64));
        let text = format!(
            "{other}  x-a.zip\n{ours}  a.zip\r\n{other} *b.zip\nshort  c.zip\n{other} d.zip\n"
        );
        assert_eq!(listed(&text, "a.zip"), Some("ab".repeat(32)));
        assert_eq!(listed(&text, "b.zip"), Some(other));
        for none in ["c.zip", "d.zip", "zip", ""] {
            assert_eq!(listed(&text, none), None, "{none}");
        }
    }

    /// update-3 Q-6: an answer that drips is given up as a whole, not only when it falls silent.
    #[tokio::test]
    async fn an_answer_that_drips_is_given_up() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            std::io::Read::read(&mut stream, &mut [0; 1024]).unwrap();
            let mut left = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9999\r\n\r\n");
            while left.is_ok() {
                std::thread::sleep(Duration::from_millis(10));
                left = stream.write_all(b"0");
            }
        });
        let source = Source::new(&base, "linux-x86_64").unwrap();
        let new = release("bbbbbbb", "2026-12-23T10:00:00Z");
        let late = source
            .confirm_within(Duration::from_millis(300), &new)
            .await;
        let late = late.unwrap_err();
        assert_eq!(late.code(), "update_github_unreachable");
        assert!(late.to_string().contains("in time"), "{late}");
    }

    /// update-3 AC-6: the program that runs may still be the one from before the last update.
    #[test]
    fn a_lower_number_is_never_newer() {
        let mut new = release("bbbbbbb", "2026-12-23T10:00:00Z");
        let last = Installed {
            version: "1.0.38".into(),
            commit: "ccccccc".into(),
            date: "2026-12-22T10:00:00Z".into(),
        };
        let here = place("1.0.36+aaaaaaa", None);
        for (version, alone, after) in [
            ("1.0.9", false, false),
            ("1.0.37", true, false),
            ("1.0.39", true, true),
        ] {
            new.version = version.into();
            assert_eq!(new.newer_than(&here, None), alone, "{version}");
            assert_eq!(new.newer_than(&here, Some(&last)), after, "{version}");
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
