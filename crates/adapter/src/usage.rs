//! How much of an account is used (`adapter-16`). The tool's own program is asked: Weavr reads no
//! login and calls no address of a provider (U-1).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use weavr_types::UsageLimit;

use crate::Provider;
use crate::ask::{quiet, said};
use crate::program::{is_there, to_start};
use crate::tools::of;

/// How a tool is asked, and how what it prints is read.
pub(crate) struct Usage {
    pub args: &'static [&'static str],
    /// The first version that knows the question. One from before could take it for a task.
    pub since: Option<[u32; 3]>,
    /// The line it is told first; empty for a tool that is told nothing.
    pub first: &'static str,
    pub read: fn(&Value) -> Reply,
}

/// What one line of a tool's output means.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Nothing,
    /// It is told this next.
    Say(&'static str),
    /// `None`: it answered, but not with its limits.
    Limits(Option<Vec<UsageLimit>>),
    /// It says that it cannot, mostly because nobody is logged in.
    Refused,
}

/// Why there are no limits. The names are a contract with the surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoUsage {
    NotInstalled,
    TooOld,
    TimedOut,
    Refused,
    Unreadable,
}

impl NoUsage {
    pub fn code(self) -> &'static str {
        match self {
            NoUsage::NotInstalled => "not_installed",
            NoUsage::TooOld => "too_old",
            NoUsage::TimedOut => "timed_out",
            NoUsage::Refused => "refused",
            NoUsage::Unreadable => "unreadable",
        }
    }
}

/// Whether the tool can be asked for its limits at all.
pub fn says_usage(provider: Provider) -> bool {
    of(provider).usage().is_some()
}

/// Whether its program is on this computer.
pub fn is_installed(provider: Provider) -> bool {
    is_there(provider.id(), provider.program())
}

/// More than this no answer has.
const MOST: u64 = 1 << 20;

/// How long a tool that has answered may take to end by itself.
const LEAVES_WITHIN: Duration = Duration::from_secs(1);

/// Asks the tool, which runs in `cwd`, for at most `timeout`. `started` hears its process id to
/// mark it as a run of Weavr's; without that mark it does not go on.
pub fn usage(
    provider: Provider,
    cwd: &Path,
    timeout: Duration,
    started: impl FnOnce(u32) -> bool,
) -> Result<Vec<UsageLimit>, NoUsage> {
    let how = of(provider).usage().ok_or(NoUsage::Unreadable)?;
    if !is_installed(provider) {
        return Err(NoUsage::NotInstalled);
    }
    let (program, before) = to_start(provider.id(), provider.program());
    let command = || {
        let mut command = quiet(&program);
        command.args(&before).current_dir(cwd);
        command
    };
    let until = Instant::now() + timeout;
    if let Some(since) = how.since {
        let mut asked = command();
        asked.arg("--version");
        let (_, words) = said(asked, timeout).ok_or(NoUsage::TimedOut)?;
        if version(&words).ok_or(NoUsage::Unreadable)? < since {
            return Err(NoUsage::TooOld);
        }
    }
    let mut command = command();
    command.args(how.args);
    exchange(command, &how, until, started)
}

fn exchange(
    mut command: Command,
    how: &Usage,
    until: Instant,
    started: impl FnOnce(u32) -> bool,
) -> Result<Vec<UsageLimit>, NoUsage> {
    if !how.first.is_empty() {
        command.stdin(Stdio::piped());
    }
    // What it complains about may name its person.
    command.stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| NoUsage::NotInstalled)?;
    let answer = match started(child.id()) {
        true => talk(&mut child, how, until),
        false => Err(NoUsage::Unreadable),
    };
    // A program that another one started ends when nobody speaks to it any more.
    drop(child.stdin.take());
    let ends = Instant::now() + LEAVES_WITHIN;
    while answer.is_ok() && Instant::now() < ends && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    answer
}

fn talk(child: &mut Child, how: &Usage, until: Instant) -> Result<Vec<UsageLimit>, NoUsage> {
    let out = child.stdout.take().ok_or(NoUsage::Unreadable)?;
    let (tell, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let lines = BufReader::new(out.take(MOST)).split(b'\n');
        for line in lines.map_while(Result::ok) {
            if tell.send(line).is_err() {
                return;
            }
        }
    });
    let mut stdin = child.stdin.take();
    let mut say = |words: &str| match &mut stdin {
        Some(pipe) if !words.is_empty() => {
            writeln!(pipe, "{words}").map_err(|_| NoUsage::Unreadable)
        }
        _ => Ok(()),
    };
    say(how.first)?;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let line = lines.recv_timeout(left).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => NoUsage::TimedOut,
            // It ended without an answer, or in the middle of one.
            mpsc::RecvTimeoutError::Disconnected => NoUsage::Unreadable,
        })?;
        let Ok(line) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        match (how.read)(&line) {
            Reply::Nothing => {}
            Reply::Say(words) => say(words)?,
            Reply::Limits(limits) => return limits.ok_or(NoUsage::Unreadable),
            Reply::Refused => return Err(NoUsage::Refused),
        }
    }
}

/// The first `1.2.3` in what a program says of itself.
fn version(said: &str) -> Option<[u32; 3]> {
    said.split(|c: char| !c.is_ascii_digit() && c != '.')
        .find_map(|word| {
            let numbers = word.split('.').map(|n| n.parse().ok());
            numbers.collect::<Option<Vec<u32>>>()?.try_into().ok()
        })
}

/// A share as a whole number: a tool may say more than all, or less than nothing.
pub(crate) fn percent(used: f64) -> u8 {
    (0..=100u8)
        .rev()
        .find(|whole| used + 0.5 >= f64::from(*whole))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn read(provider: Provider, line: &str) -> Reply {
        let line = serde_json::from_str(line).unwrap();
        (of(provider).usage().unwrap().read)(&line)
    }

    fn limit(mins: u32, used_percent: u8, renews_at_ms: i64) -> UsageLimit {
        UsageLimit {
            window_mins: Some(mins),
            about: None,
            used_percent,
            renews_at_ms: Some(renews_at_ms),
        }
    }

    /// AC-1. As codex-cli 0.180 said it on 2026-12-31, shortened.
    #[test]
    fn what_codex_says_is_read() {
        let limits = r#"{"limitId":"codex","limitName":null,"primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":1798740276},"secondary":{"usedPercent":32,"windowDurationMins":10080,"resetsAt":1799308050},"credits":{"balance":"0"},"planType":"plus"}"#;
        let line = format!(
            r#"{{"id":2,"result":{{"rateLimits":{limits},"rateLimitsByLimitId":{{"codex":{limits}}}}}}}"#
        );
        let both = vec![
            limit(300, 100, 1_798_740_276_000),
            limit(10_080, 32, 1_799_308_050_000),
        ];
        assert_eq!(read(Provider::Codex, &line), Reply::Limits(Some(both)));
        // A second limit is told by its name.
        let other = r#"{"limitName":"Küçük\u001b model","primary":{"usedPercent":12.6,"windowDurationMins":300,"resetsAt":null},"secondary":null}"#;
        let line = format!(
            r#"{{"id":2,"result":{{"rateLimits":{limits},"rateLimitsByLimitId":{{"codex":{limits},"mini":{other}}}}}}}"#
        );
        let Reply::Limits(Some(all)) = read(Provider::Codex, &line) else {
            panic!()
        };
        assert_eq!(all.len(), 3);
        assert_eq!(all[2].about.as_deref(), Some("Küçük model"));
        assert_eq!((all[2].used_percent, all[2].renews_at_ms), (13, None));
    }

    /// AC-1: of another version, or without a login.
    #[test]
    fn what_codex_says_otherwise_is_no_limit() {
        let codex = |line| read(Provider::Codex, line);
        assert!(matches!(
            codex(r#"{"id":1,"result":{"userAgent":"x"}}"#),
            Reply::Say(_)
        ));
        assert_eq!(
            codex(r#"{"id":2,"error":{"code":-32600,"message":"log in"}}"#),
            Reply::Refused
        );
        assert_eq!(
            codex(r#"{"id":2,"result":{"limits":[]}}"#),
            Reply::Limits(None)
        );
        assert_eq!(
            codex(r#"{"id":2,"result":{"rateLimits":{"primary":null,"secondary":null}}}"#),
            Reply::Limits(None)
        );
        assert_eq!(
            codex(r#"{"method":"account/updated","params":{}}"#),
            Reply::Nothing
        );
    }

    /// AC-1. As agy said it on 2026-12-31, shortened.
    #[test]
    fn what_antigravity_says_is_read() {
        let bucket = |window: &str, name: &str, left: &str, at: &str| {
            format!(
                r#"{{"id":"g","name":"{name}","window":"{window}","remaining_fraction":{left},"reset_time":"{at}"}}"#
            )
        };
        let week = bucket(
            "weekly",
            "Weekly Limit",
            "0.9247357",
            "2027-01-04T20:21:54Z",
        );
        let hours = bucket("5h", "Five Hour Limit", "1", "2026-12-31T19:16:26Z");
        let all = |groups: &str| {
            format!(
                r#"{{"status":"SUCCESS","response":"…","command":{{"name":"usage","data":{{"groups":[{groups}]}}}}}}"#
            )
        };
        let gemini = format!(r#"{{"name":"Gemini Models","buckets":[{week},{hours}]}}"#);
        let two = vec![
            limit(300, 0, 1_798_744_586_000),
            limit(10_080, 8, 1_799_094_114_000),
        ];
        assert_eq!(
            read(Provider::Antigravity, &all(&gemini)),
            Reply::Limits(Some(two)),
            "the short one first"
        );
        let strange = bucket("moon", "Ay sınırı", "-0.5", "soon");
        let others = format!(r#"{{"name":"Diğer","buckets":[{hours},{strange}]}}"#);
        let line = all(&format!("{gemini},{others}"));
        let Reply::Limits(Some(found)) = read(Provider::Antigravity, &line) else {
            panic!()
        };
        let about: Vec<_> = found.iter().map(|l| l.about.as_deref().unwrap()).collect();
        assert_eq!(
            about,
            [
                "Gemini Models",
                "Gemini Models",
                "Diğer",
                "Diğer: Ay sınırı"
            ]
        );
        let last = &found[3];
        assert_eq!(
            (last.window_mins, last.used_percent, last.renews_at_ms),
            (None, 100, None)
        );
    }

    #[test]
    fn what_antigravity_says_otherwise_is_no_limit() {
        let agy = |line| read(Provider::Antigravity, line);
        assert_eq!(
            agy(r#"{"status":"ERROR","response":"log in"}"#),
            Reply::Refused
        );
        assert_eq!(
            agy(r#"{"status":"SUCCESS","response":"I am a model"}"#),
            Reply::Limits(None)
        );
        assert_eq!(agy(r#"{"progress":1}"#), Reply::Nothing);
    }

    #[test]
    fn a_version_is_found_in_what_a_program_says() {
        assert_eq!(version("agy 1.5.30 (abc)\n"), Some([1, 5, 30]));
        assert_eq!(version("1.10.2"), Some([1, 10, 2]));
        assert_eq!(version("v1.2.3-beta"), Some([1, 2, 3]));
        assert_eq!(version("unknown"), None);
    }

    fn slow() -> Command {
        let (program, args): (_, &[&str]) = match cfg!(windows) {
            true => ("ping", &["-n", "30", "127.0.0.1"]),
            false => ("sleep", &["30"]),
        };
        let mut command = quiet(Path::new(program));
        command.args(args);
        command
    }

    /// AC-2.
    #[test]
    fn a_tool_that_hangs_is_ended() {
        let how = of(Provider::Codex).usage().unwrap();
        let began = Instant::now();
        let until = began + Duration::from_millis(400);
        assert_eq!(
            exchange(slow(), &how, until, |_| true),
            Err(NoUsage::TimedOut)
        );
        assert!(began.elapsed() < Duration::from_secs(5));
        let until = Instant::now() + Duration::from_secs(20);
        assert_eq!(
            exchange(slow(), &how, until, |_| false),
            Err(NoUsage::Unreadable),
            "without its mark"
        );
        assert!(began.elapsed() < Duration::from_secs(5));
        let nothing = quiet(Path::new("weavr-no-such-program"));
        assert_eq!(
            exchange(nothing, &how, until, |_| true),
            Err(NoUsage::NotInstalled)
        );
    }
}
