//! Claude Code tells how much of its account is used only to its status line, after its first answer
//! (`adapter-16` U-3; tried with 2.1.358 on 2026-12-31). A terminal that Weavr starts it in gets one
//! that hands this on and shows nothing, unless its person has one.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde_json::Value;
use weavr_types::{UsageLimit, tool_in};

use super::resume::takes_more;
use crate::Provider;
use crate::template::plain_name;
use crate::usage::percent;

/// The file with the setting, in Weavr's own folder. A line that names it has it from Weavr.
pub const STATUS_LINE_FILE: &str = "claude-status-line.json";

/// What that file says, with `program` as what is run. `None` for a place that a shell would read
/// as something else.
pub fn status_line_settings(program: &Path, option: &str) -> Option<String> {
    let mut program = program.to_str()?.to_owned();
    if cfg!(windows) {
        // Claude Code runs it in a shell of Unix there, too.
        program = program.replace('\\', "/");
    }
    if program.contains(['"', '$', '`', '\\', '!', '\n']) {
        return None;
    }
    let command = format!("\"{program}\" {option}");
    let line = serde_json::json!({"statusLine": {"type": "command", "command": command}});
    Some(line.to_string())
}

/// The tool that tells its limits this way, and is not asked for them.
pub const TELLS_BY_ITSELF: Provider = Provider::ClaudeCode;

/// The folder with the person's own settings of a Claude Code that is started so. `None` for
/// everything else, which has no use for a status line of ours.
pub fn settings_folder(home: &Path, program: Option<&str>, args: &[String]) -> Option<PathBuf> {
    let (tool, _) = tool_in(program, args)?;
    (tool == TELLS_BY_ITSELF).then(|| crate::claude_dir_of(home, program, args))
}

/// Whether the person has a status line that ours would hide. A file that cannot be read may say so.
pub fn has_status_line(claude: &Path, folder: &Path) -> bool {
    let says = |file: PathBuf| match std::fs::read(file) {
        Ok(text) => serde_json::from_slice::<Value>(&text)
            .map_or(true, |settings| settings.get("statusLine").is_some()),
        Err(e) => !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    };
    let of_projects = folder.ancestors().map(|folder| folder.join(".claude"));
    let mut places = std::iter::once(claude.to_owned()).chain(of_projects);
    places.any(|place| {
        ["settings.json", "settings.local.json"]
            .iter()
            .any(|f| says(place.join(f)))
    })
}

/// The arguments with the settings in `file`, or without them. What the person says about settings
/// on the line itself stays as it is.
pub fn with_status_line(program: Option<&str>, args: &[String], file: Option<&str>) -> Vec<String> {
    let Some((TELLS_BY_ITSELF, before)) = tool_in(program, args) else {
        return args.to_vec();
    };
    let mut line = args.to_vec();
    let end = |line: &[String]| {
        let task = line[before..].iter().position(|word| word == "--");
        task.map_or(line.len(), |at| before + at)
    };
    // What an earlier start gave it: the place may be another now, or the person has a line.
    let ours = |pair: &[String]| {
        let name = pair[1].rsplit(['/', '\\']).next();
        pair[0] == SETTINGS && name == Some(STATUS_LINE_FILE)
    };
    let own = line[before..end(&line)].windows(2).position(ours);
    if let Some(at) = own {
        line.drain(before + at..before + at + 2);
    }
    let speaks = |word: &String| {
        let option = word.split('=').next();
        matches!(option, Some(SETTINGS | "--setting-sources" | "--safe-mode"))
    };
    let at = end(&line);
    if let Some(file) = file
        && takes_more(program, &line)
        && !line[before..at].iter().any(speaks)
    {
        line.splice(at..at, [SETTINGS.to_owned(), file.to_owned()]);
    }
    line
}

const SETTINGS: &str = "--settings";

/// The limits in what Claude Code tells its status line.
pub fn limits_told(told: &Value) -> Option<Vec<UsageLimit>> {
    let limits = told.get("rate_limits")?.as_object()?;
    let of = |(name, limit): (&String, &Value)| {
        let window_mins = match name.as_str() {
            "five_hour" => Some(5 * 60),
            "seven_day" => Some(7 * 24 * 60),
            _ => None,
        };
        let renews = limit.get("resets_at").and_then(Value::as_i64);
        Some(UsageLimit {
            window_mins,
            about: plain_name(name).filter(|_| window_mins.is_none()),
            used_percent: percent(limit.get("used_percentage")?.as_f64()?),
            renews_at_ms: renews.and_then(|secs| secs.checked_mul(1000)),
        })
    };
    let mut all: Vec<UsageLimit> = limits.iter().filter_map(of).collect();
    all.sort_by_key(|limit| limit.window_mins.unwrap_or(u32::MAX));
    (!all.is_empty()).then_some(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const FILE: &str = r"C:\Kişi\.weavr\claude-status-line.json";

    fn line(args: &str, file: Option<&str>) -> String {
        let args: Vec<String> = args.split_whitespace().map(str::to_owned).collect();
        with_status_line(Some("claude"), &args, file).join(" ")
    }

    /// As 2.1.358 said it on 2026-12-31.
    #[test]
    fn the_limits_are_read() {
        let told = r#"{"version":"2.1.358","rate_limits":{"seven_day":{"used_percentage":91,"resets_at":1798916400},"five_hour":{"used_percentage":20.4,"resets_at":1798732800}}}"#;
        let read = |text: &str| limits_told(&serde_json::from_str(text).unwrap());
        let limit = |mins, used_percent, at| UsageLimit {
            window_mins: Some(mins),
            about: None,
            used_percent,
            renews_at_ms: Some(at),
        };
        let both = vec![
            limit(300, 20, 1_798_732_800_000),
            limit(10_080, 91, 1_798_916_400_000),
        ];
        assert_eq!(read(told), Some(both));
        // Before its first answer, and with a key instead of a subscription.
        for nothing in [
            r#"{"version":"2.1.358"}"#,
            r#"{"rate_limits":null}"#,
            r#"{"rate_limits":{"five_hour":null}}"#,
            "[]",
        ] {
            assert_eq!(read(nothing), None, "{nothing}");
        }
        let new = read(r#"{"rate_limits":{"moon":{"used_percentage":3}}}"#).unwrap();
        assert_eq!(
            (new[0].window_mins, new[0].about.as_deref()),
            (None, Some("moon"))
        );
    }

    #[test]
    fn a_line_has_it_once_and_never_beside_what_the_person_says() {
        let ours = format!("--settings {FILE}");
        assert_eq!(line("", Some(FILE)), ours);
        assert_eq!(
            line("--model opus -- fix it", Some(FILE)),
            format!("--model opus {ours} -- fix it")
        );
        // Taken up again, from another place, or not wanted any more.
        assert_eq!(
            line(&format!("{ours} --resume x"), Some(FILE)),
            format!("--resume x {ours}")
        );
        assert_eq!(
            line(
                "--settings D:/old/claude-status-line.json --verbose",
                Some(FILE)
            ),
            format!("--verbose {ours}")
        );
        assert_eq!(line(&format!("{ours} --verbose"), None), "--verbose");
        for own in [
            "--settings mine.json",
            "--settings=mine.json",
            "--setting-sources user",
            "mcp list",
            "-p hello",
        ] {
            assert_eq!(line(own, Some(FILE)), own);
        }
        let shell = ["/d", "/k", "call", "C:\\bin\\claude.cmd", "--verbose"].map(str::to_owned);
        let told = with_status_line(Some("cmd.exe"), &shell, Some(FILE));
        assert_eq!(told[4..], ["--verbose", "--settings", FILE]);
        assert!(with_status_line(Some("codex"), &[], Some(FILE)).is_empty());
    }

    /// What Weavr knows of an option is enough; only where a word may be a command or an unknown
    /// option's value nothing is added.
    #[test]
    fn a_line_with_more_options_gets_it_too() {
        for given in [
            "--name api --model opus --remote-control api --resume 0f0e0d0c-0b0a-4908-8706-050403020100",
            "--add-dir ../a ../ışık",
            "--allowedTools Bash Edit --debug",
        ] {
            assert_eq!(
                line(given, Some("/w/f.json")),
                format!("{given} --settings /w/f.json")
            );
        }
        for given in [
            "mcp list",
            "--new-option x",
            "-p hello",
            "--remote-control -- fix",
        ] {
            let wanted = match given.split_once(" -- ") {
                Some((before, task)) => format!("{before} --settings /w/f.json -- {task}"),
                None => given.to_owned(),
            };
            assert_eq!(line(given, Some("/w/f.json")), wanted);
        }
    }

    #[test]
    fn the_persons_own_status_line_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let (claude, folder) = (dir.path().join("claude"), dir.path().join("iş/alt"));
        for at in [
            &claude,
            &folder.join(".claude"),
            &dir.path().join("iş/.claude"),
        ] {
            std::fs::create_dir_all(at).unwrap();
        }
        assert!(!has_status_line(&claude, &folder));
        let own = r#"{"statusLine":{"type":"command","command":"x"}}"#;
        for file in [
            claude.join("settings.json"),
            folder.join(".claude/settings.json"),
            folder.join(".claude/settings.local.json"),
            dir.path().join("iş/.claude/settings.json"),
        ] {
            for (text, has) in [("{}", false), (own, true), ("{ broken", true)] {
                std::fs::write(&file, text).unwrap();
                assert_eq!(
                    has_status_line(&claude, &folder),
                    has,
                    "{} {text}",
                    file.display()
                );
            }
            std::fs::remove_file(&file).unwrap();
        }
    }

    #[test]
    fn the_command_is_read_by_a_shell_as_it_is_meant() {
        let settings =
            status_line_settings(Path::new("/opt/we avr/weavr-core"), "--status-line").unwrap();
        let settings: Value = serde_json::from_str(&settings).unwrap();
        assert_eq!(settings["statusLine"]["type"], "command");
        assert_eq!(
            settings["statusLine"]["command"],
            "\"/opt/we avr/weavr-core\" --status-line"
        );
        for odd in [
            "/opt/$HOME/weavr-core",
            "/opt/`x`/weavr-core",
            "/opt/\"/weavr-core",
        ] {
            assert_eq!(status_line_settings(Path::new(odd), "--status-line"), None);
        }
        if cfg!(windows) {
            let settings = status_line_settings(Path::new(r"C:\Ağ\weavr-core.exe"), "-x").unwrap();
            assert!(settings.contains("C:/Ağ/weavr-core.exe"), "{settings}");
        }
    }
}
