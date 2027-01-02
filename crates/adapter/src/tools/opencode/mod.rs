//! A read-only question to OpenCode 2. Its own "plan" agent refuses edits but runs commands, so
//! a question gets an agent of ours, given to that one run through the environment; none of the
//! owner's settings change. What is relied on here was tried with 2.7.0 (`tests/real_providers.rs`,
//! `trial`).

mod chat;
mod tokens;
mod trial;
#[cfg(test)]
pub(crate) use tokens::totals_in;

use weavr_types::ChatMode;

use crate::entries::Choices;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};

use super::{Keeps, NoAnswer, Run, Said, Tool};
use crate::ask::{self, Answer, AskError, Question, command, quiet};
use crate::record::{Event, string, texts};
use crate::start::{NewAgent, NoStart};
use crate::{Feature, Provider, Refusal, Support};

/// Tried by hand. Another version 2 has to show first that it keeps to the rules (`trial`).
const TRIED: &str = "2.7.0";
const MAJOR: &str = "2";

/// For what is asked of it besides the question, which takes a few seconds.
const SHORT: Duration = Duration::from_secs(20);

/// As one word, so that the task is never taken for an option.
const TASK: &str = "--prompt=";

const AGENT: &str = "weavr-question";

const TITLE: &str = "Weavr";

/// The rules for a run in the folder with these `names`. The last one that fits counts, and
/// version 2.7 looks for one under both names of a file: its place in the folder and its whole
/// path. The agent may look at files and folders and nothing else: a tool that is not named is
/// not even offered to it. No `grep`, which reads `.env` files whatever the rules for reading
/// say, and no `glob`, whose rules do not see which folder it looks in. To OpenCode the whole
/// repository is inside, so whole paths are closed first and then opened for the folder alone;
/// `:` and `~` lead to a file under another name on Windows. `policies` say the same once more,
/// for the whole run: a conversation's own rules come after those of the agent, but not after
/// these.
fn config(names: &[String]) -> String {
    let rule = |resource: String, effect: &'static str| (resource, effect);
    let mut reading = vec![rule("*".into(), "allow")];
    reading.extend(["/*", "*:*", "*~*"].map(|r| rule(r.into(), "deny")));
    for name in names {
        reading.extend([name.clone(), format!("{name}/*")].map(|r| rule(r, "allow")));
    }
    for name in names {
        reading.extend([":", "~"].map(|sign| rule(format!("{name}/*{sign}*"), "deny")));
    }
    reading.extend(["*.env", "*.env.*", "*.env *", "..", "../*"].map(|r| rule(r.into(), "deny")));
    let mut permissions = vec![json!({"action": "*", "resource": "*", "effect": "deny"})];
    let mut policies = vec![json!({"action": "tool.use", "resource": "*", "effect": "deny"})];
    for (resource, effect) in reading {
        policies.push(
            json!({"action": "tool.use", "resource": format!("read:{resource}"),
            "effect": effect}),
        );
        permissions.push(json!({"action": "read", "resource": resource, "effect": effect}));
    }
    json!({
        "update": "disable", "share": "disabled", "snapshots": false, "lsp": false,
        "formatter": false,
        "agents": { AGENT: {
            "mode": "primary",
            "description": "Answers a question and changes nothing",
            "permissions": permissions
        } },
        "policies": policies
    })
    .to_string()
}

/// What `folder` is called in a rule: as it was given, and as the system has it. None where a
/// part of the name would be read as something else; then nothing in it can be read.
fn named(folder: &Path) -> Vec<String> {
    let given = std::path::absolute(folder).ok();
    let real = std::fs::canonicalize(folder).ok();
    let names = given.into_iter().chain(real);
    let mut names: Vec<_> = names.map(|n| whole_path(&n.to_string_lossy())).collect();
    names.dedup();
    let other = ["*", "?", "{env:", "{file:"];
    names.retain(|name| !other.iter().any(|sign| name.contains(sign)));
    names
}

/// A whole path as OpenCode writes it, without a `/` at its end.
fn whole_path(path: &str) -> String {
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!("//{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    };
    path.replace('\\', "/").trim_end_matches('/').to_owned()
}

/// The folder's own settings are left out: they can start programs and widen the rules.
fn environment(folder: &Path) -> Vec<(&'static str, String)> {
    vec![
        ("OPENCODE_CONFIG_CONTENT", config(&named(folder))),
        ("OPENCODE_CONFIG_PROJECT_DISABLE", "1".to_owned()),
    ]
}

pub(crate) struct OpenCode;

impl Tool for OpenCode {
    /// Real tests: `tests/real_providers.rs` (`opencode_*`), with 2.7.0; that a busy
    /// conversation can be copied was tried by hand. It is asked in a copy of the conversation
    /// only when the command line in the terminal names it.
    fn support(&self, feature: Feature) -> Support {
        match feature {
            Feature::FindSession => Support::No,
            _ => Support::Yes,
        }
    }

    /// Its interface has no option for the model, so a conversation is made with it first.
    fn counts(&self) -> Option<crate::tokens::Counts> {
        Some(tokens::COUNTS)
    }

    fn choices(&self) -> Choices {
        Choices {
            may: &[(ChatMode::All, &["--auto"])],
            model_apart: true,
            ..Choices::default()
        }
    }

    fn starting(&self, program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart> {
        let mut args = Vec::new();
        if let Some(model) = new.model {
            let id = conversation_with(program, new.cwd, model)?;
            args.extend(["--session".to_owned(), id]);
        }
        args.extend(new.task.map(|task| format!("{TASK}{task}")));
        Ok(args)
    }

    fn without_task(&self, args: &[String]) -> Vec<String> {
        let own = args.iter().filter(|word| !word.starts_with(TASK));
        own.cloned().collect()
    }

    fn updates(&self) -> &'static str {
        "upgrade"
    }

    /// In a new conversation; [`Tool::ask`] looks first whether the open one can be copied.
    fn args(&self, _q: &Question<'_>) -> Vec<String> {
        Own::new().args()
    }

    fn reads_input(&self) -> bool {
        true
    }

    /// Without the conversation: it is removed after the run.
    fn answer(&self, printed: &[Value]) -> Result<Said, NoAnswer> {
        let text = answer(printed).map_err(|e| e.map_or(NoAnswer::Unreadable, NoAnswer::Error))?;
        Ok(Said {
            text,
            conversation: None,
        })
    }

    fn copies(&self) -> bool {
        true
    }

    fn environment(&self, folder: &Path) -> Vec<(&'static str, String)> {
        environment(folder)
    }

    /// What holds its run are settings, which an older version may not know. Another version 2
    /// has to show first that it keeps to them, which takes a few seconds.
    fn is_as_tried(&self, program: &Path) -> Option<bool> {
        Some(match known(program)? {
            Known::Tried => true,
            Known::Near(version) => trial::passes(program, &version),
            Known::Other => false,
        })
    }

    fn ask(&self, program: &Path, q: &Question<'_>, run: Run<'_>) -> Result<Answer, AskError> {
        let kept = self.is_as_tried(program);
        if !kept.ok_or_else(|| ask::not_installed(program))? {
            return Err(AskError::Refused(Refusal {
                code: "read_only_unverified",
                provider: Provider::OpenCode,
            }));
        }
        let mut q = q.clone();
        let own = Own::of(program, &q);
        q.conversation = q.conversation.filter(|_| own.copy);
        let answer = run(&q, own.args());
        own.forget(program, &q);
        answer
    }

    fn speaks(&self) -> Option<&'static dyn crate::chat::Speaks> {
        Some(&OpenCode)
    }

    fn keeps(&self) -> Option<Keeps> {
        Some(Keeps::Events(|home, id, since| {
            events(&database(home), id, since)
        }))
    }
}

fn database(home: &Path) -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.unwrap_or_else(|| home.join(".local").join("share"));
    data.join("opencode").join("opencode.db")
}

/// The conversation a question runs in. It is there before the run starts, so that it can be
/// removed whatever becomes of the run: left behind, `opencode --continue` would open it in
/// place of the owner's last one.
struct Own {
    id: String,
    /// A copy of the one open in the terminal, not a new one.
    copy: bool,
}

impl Own {
    /// A new one that OpenCode makes: its free models answer in no other.
    fn made(program: &Path, q: &Question<'_>) -> Option<Own> {
        let body = json!({"title": TITLE, "agent": AGENT}).to_string();
        let made = data(program, q, &["POST", "/api/session", "-d", &body])?;
        let id = made["id"].as_str().filter(|id| is_id(id))?.to_owned();
        Some(Own { id, copy: false })
    }

    /// A new one that the run makes, with a name of ours. It has to be free: a run in an
    /// existing conversation would go on in that one.
    fn new() -> Own {
        // Each state has keys of its own from the system's random source.
        let part = || RandomState::new().build_hasher().finish();
        let id = format!("ses_weavr{:016x}{:016x}", part(), part());
        Own { id, copy: false }
    }

    /// A copy of `q`'s conversation if that is the one open and a copy is as harmless as a new
    /// one: a copy keeps the rules its owner gave the conversation, after our agent's.
    fn of(program: &Path, q: &Question<'_>) -> Own {
        let copy = q.conversation.and_then(|open| {
            let session = session(program, q, open)?;
            if !has_no_rules(&session) || is_left(program, q, &session) {
                return None;
            }
            let path = format!("/api/session/{open}/fork");
            let made = data(program, q, &["POST", &path, "-d", "{}"])?;
            let id = copied(&made, open)?.to_owned();
            let copy = Own { id, copy: true };
            // Rules given to it in the meantime.
            if !has_no_rules(&made) {
                copy.forget(program, q);
                return None;
            }
            Some(copy)
        });
        let new = || Own::made(program, q).unwrap_or_else(Own::new);
        copy.unwrap_or_else(new)
    }

    fn name(&self) -> &str {
        &self.id
    }

    /// `--standalone`: the background service of the owner's windows does not see our
    /// environment.
    fn args(&self) -> Vec<String> {
        let mut args = vec!["run", "--standalone", "--session", &self.id];
        if !self.copy {
            // With a title it does not ask a model for one.
            args.extend(["--title", TITLE]);
        }
        args.extend(["--agent", AGENT, "--format", "json"]);
        args.into_iter().map(str::to_owned).collect()
    }

    fn forget(&self, program: &Path, q: &Question<'_>) {
        let _ = said(program, q, &["session", "delete", "--standalone", &self.id]);
    }
}

fn said(program: &Path, q: &Question<'_>, args: &[&str]) -> Option<String> {
    let mut command = command(program, q);
    command.args(args);
    let (status, said) = ask::said(command, SHORT)?;
    status.success().then_some(said)
}

/// What its own interface answers to one request.
fn data(program: &Path, q: &Question<'_>, request: &[&str]) -> Option<Value> {
    let args = [&["api", "--standalone"], request].concat();
    let mut said: Value = serde_json::from_str(&said(program, q, &args)?).ok()?;
    Some(said["data"].take())
}

/// The id of a new conversation of the owner's, with `model` (`<who offers it>/<name>`).
fn conversation_with(program: &Path, cwd: &Path, model: &str) -> Result<String, NoStart> {
    let (offers, name) = model.split_once('/').ok_or(NoStart::Model)?;
    if offers.is_empty() || name.is_empty() || name.starts_with('/') {
        return Err(NoStart::Model);
    }
    let body = json!({"model": {"providerID": offers, "id": name}}).to_string();
    let mut command = quiet(program);
    command.current_dir(cwd).env("PWD", cwd);
    command.args(["api", "--standalone", "POST", "/api/session", "-d", &body]);
    let made = ask::said(command, SHORT).filter(|(status, _)| status.success());
    let made: Option<Value> = made.and_then(|(_, said)| serde_json::from_str(&said).ok());
    let id = made.as_ref().and_then(|made| made["data"]["id"].as_str());
    id.filter(|id| is_id(id))
        .map(str::to_owned)
        .ok_or(NoStart::Refused)
}

/// What a program of this version may be asked; `None` when it does not start or say it.
fn known(program: &Path) -> Option<Known> {
    let mut command = quiet(program);
    command.arg("--version");
    let (_, version) = ask::said(command, SHORT)?;
    Some(known_as(&version))
}

#[derive(Debug, PartialEq, Eq)]
enum Known {
    Tried,
    /// Another version 2: it has to show first that it keeps to the rules.
    Near(String),
    Other,
}

fn known_as(version: &str) -> Known {
    let version = version.trim().trim_start_matches("opencode").trim_start();
    let version = version.trim_start_matches('v');
    match version.split_once('.') {
        _ if version == TRIED => Known::Tried,
        Some((MAJOR, _)) => Known::Near(version.to_owned()),
        _ => Known::Other,
    }
}

fn is_id(id: &str) -> bool {
    id.starts_with("ses_") && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn session(program: &Path, q: &Question<'_>, id: &str) -> Option<Value> {
    let path = format!("/api/session/{id}");
    let session = is_id(id).then(|| data(program, q, &["GET", &path]))??;
    (session["id"] == id).then_some(session)
}

fn has_no_rules(session: &Value) -> bool {
    let rules = &session["permissions"];
    rules.is_null() || rules.as_array().is_some_and(Vec::is_empty)
}

/// The copy's name in the answer to copying `open`.
fn copied<'a>(made: &'a Value, open: &str) -> Option<&'a str> {
    let id = made["id"].as_str().filter(|id| is_id(id) && *id != open);
    id.filter(|_| made["fork"]["sessionID"] == open)
}

/// Whether the terminal may show another conversation by now, after `/new` for example: the
/// command line keeps the first name. OpenCode does not say which one a window shows, so any
/// other of the folder that was written to since the terminal started counts.
fn is_left(program: &Path, q: &Question<'_>, session: &Value) -> bool {
    let Some(since) = q.since_ms else {
        return false;
    };
    let Some(folder) = session["location"]["directory"].as_str() else {
        return true;
    };
    // The last written comes first.
    let folder = format!("directory={folder}");
    let list = ["session.list", "--param", &folder, "--param", "limit=100"];
    data(program, q, &list).is_none_or(|list| another_since(&list, session, since))
}

fn another_since(list: &Value, open: &Value, since_ms: i64) -> bool {
    let mut list = list.as_array().into_iter().flatten();
    list.any(|other| {
        // Another question that is being answered now.
        let ours = other["agent"] == AGENT;
        let part_of_one = !other["parentID"].is_null();
        let written = other["time"]["updated"].as_i64();
        other["id"] != open["id"] && !ours && !part_of_one && written >= Some(since_ms)
    })
}

/// The last message; what it said between its steps is not the answer.
fn answer(events: &[Value]) -> Result<String, Option<String>> {
    if let Some(error) = events.iter().find(|e| e["type"] == "error") {
        let message = error["error"]["message"].as_str().unwrap_or("error");
        return Err(Some(message.to_owned()));
    }
    let texts = || events.iter().filter(|e| e["type"] == "text");
    let last = texts().next_back().map(|e| &e["part"]["messageID"]);
    let parts = texts().filter(|e| Some(&e["part"]["messageID"]) == last);
    let text: String = parts.filter_map(|e| e["part"]["text"].as_str()).collect();
    match text.trim_end() {
        "" => Err(None),
        text => Ok(text.to_owned()),
    }
}

/// OpenCode keeps its conversations in a database; `None` when it cannot be read now.
/// Before 2.7 there is no such table, and a message has its parts itself.
fn parts(db: &Connection, message: &str) -> Option<Value> {
    let parts = "SELECT data FROM session_part WHERE message_id = ?1 ORDER BY ordinal";
    let mut parts = db.prepare_cached(parts).ok()?;
    let parts = parts.query_map([message], |row| row.get(0));
    let parts = parts.ok()?.map_while(Result::ok);
    let read = |data: String| serde_json::from_str::<Value>(&data).ok();
    Some(parts.filter_map(read).collect())
}

pub(crate) fn events(db: &Path, id: &str, since: SystemTime) -> Option<Vec<Event>> {
    let since = since.duration_since(UNIX_EPOCH).ok()?.as_millis();
    let db = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(200)).ok()?;
    let (session, seq): (String, i64) = db
        .query_row(
            "SELECT session_id, seq FROM session_message
             WHERE time_created >= ?1 AND type = 'user' AND instr(data, ?2) > 0
             ORDER BY time_created LIMIT 1",
            (i64::try_from(since).ok()?, id),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .ok()?;
    let mut rows = db
        .prepare(
            "SELECT type, seq, data, id FROM session_message
             WHERE session_id = ?1 AND seq >= ?2 ORDER BY seq",
        )
        .ok()?;
    let rows = rows
        .query_map((session, seq), |row| {
            let data: String = row.get(2)?;
            let id: String = row.get(3)?;
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, data, id))
        })
        .ok()?;
    let events = rows
        .map_while(Result::ok)
        .filter_map(|(kind, seq, data, id)| {
            let data: Value = serde_json::from_str(&data).ok()?;
            match kind.as_str() {
                "user" => Some(Event::Said(string(&data["text"]))),
                "assistant" => Some(Event::Reply {
                    id: seq.to_string(),
                    text: match texts(&data["content"]) {
                        text if text.is_empty() => texts(&parts(&db, &id).unwrap_or_default()),
                        text => text,
                    },
                    // Only `idle` says that nothing follows.
                    last: false,
                }),
                "idle" => Some(Event::Over(data["outcome"] == "succeeded")),
                _ => None,
            }
        });
    Some(events.collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::ask::json_lines;

    fn question(conversation: Option<&str>) -> Question<'_> {
        Question {
            provider: Provider::OpenCode,
            cwd: Path::new("."),
            conversation,
            text: "Port?",
            from: "elif",
            timeout: Duration::from_secs(1),
            since_ms: Some(1_000),
        }
    }

    /// Whether `rules` let `action` on `resource` through, read as OpenCode reads them: the last
    /// rule that fits one of its `names` counts.
    fn allows(rules: &Value, action: &str, names: &[String]) -> bool {
        let fits = |pattern: &Value, text: &str| {
            let plain = |s: &str| s.replace('\\', "/").to_lowercase();
            let (pattern, text) = (plain(pattern.as_str().unwrap()), plain(text));
            let parts: Vec<&str> = pattern.split('*').collect();
            let [first, middle @ .., last] = &parts[..] else {
                return pattern == text;
            };
            let Some(mut rest) = text.strip_prefix(first) else {
                return false;
            };
            for part in middle {
                let Some(at) = rest.find(part) else {
                    return false;
                };
                rest = &rest[at + part.len()..];
            }
            rest.ends_with(last)
        };
        let named = |rule: &Value| names.iter().any(|name| fits(&rule["resource"], name));
        let mut rules = rules.as_array().unwrap().iter().rev();
        let rule = rules.find(|r| fits(&r["action"], action) && named(r));
        rule.unwrap()["effect"] == "allow"
    }

    /// What 2.7.0 calls a file: by its place in the folder, and by its whole path. 2.0.32 knows
    /// only the first.
    fn names(folder: &str, resource: &str) -> Vec<String> {
        let resource = resource.replace('\\', "/");
        if resource.starts_with('/') || resource.get(1..3) == Some(":/") {
            return vec![resource];
        }
        let mut whole: Vec<&str> = folder.split('/').collect();
        for part in resource.split('/') {
            match part {
                "." => {}
                ".." => drop(whole.pop()),
                part => whole.push(part),
            }
        }
        let whole = whole.join("/");
        vec![resource, whole]
    }

    #[test]
    fn a_question_may_read_and_nothing_else() {
        for folder in [
            "C:/code/api",
            "C:/Users/ELIF~1/api",
            "//server/share/api",
            "/home/elif/api",
            "/home/elif/{{name}} (v1) [x] $HOME",
        ] {
            let config: Value = serde_json::from_str(&config(&[folder.to_owned()])).unwrap();
            let agent = &config["agents"][AGENT]["permissions"];
            let policies = &config["policies"];
            for (tool, resource, allowed) in [
                ("read", "src/lib.rs", true),
                ("read", ".", true),
                ("read", "docs/Ödeme planı (v1.2)..md", true),
                ("read", "..notes/a", true),
                ("read", ".env", false),
                ("read", ".ENV", false),
                ("read", "api/.env.local", false),
                // The same file by its other names on Windows.
                ("read", ".env::$DATA", false),
                ("read", "src/.env::$DATA", false),
                ("read", "ENV~1", false),
                ("read", ".env.", false),
                ("read", ".env ", false),
                // The rest of the repository counts as inside to OpenCode.
                ("read", "..", false),
                ("read", "../other/keys.txt", false),
                ("read", "..\\other\\keys.txt", false),
                ("read", "../api-2/keys.txt", false),
                ("read", "/etc/hosts", false),
                ("read", "D:/other/keys.txt", false),
                ("read", "C:/code/api-2/keys.txt", false),
                // Its rules see the pattern, not the folder it looks in.
                ("glob", "**/*.rs", false),
                ("grep", "KEY", false),
                ("shell", "git status", false),
                ("edit", "src/lib.rs", false),
                ("subagent", "general", false),
                ("execute", "*", false),
                ("webfetch", "https://example.com", false),
                ("external_directory", "C:/Users/*", false),
                ("probe_tool", "*", false),
            ] {
                let both = names(folder, resource);
                for names in [&both[..1], &both[..]] {
                    let said = format!("{tool} {names:?} in {folder}");
                    assert_eq!(allows(agent, tool, names), allowed, "{said}");
                    let names: Vec<_> = names.iter().map(|n| format!("{tool}:{n}")).collect();
                    let policy = allows(policies, "tool.use", &names);
                    assert_eq!(policy, allowed, "policy: {said}");
                }
            }
        }
    }

    /// In a rule these would stand for other folders, or for what a file or a variable holds.
    #[test]
    fn a_folder_whose_name_would_be_read_as_a_pattern_gets_no_rule() {
        for folder in ["/a/b*c", "/a/b?c", "/a/{env:HOME}", "/a/{file:x}"] {
            assert_eq!(named(Path::new(folder)), Vec::<String>::new(), "{folder}");
        }
        assert_eq!(whole_path(r"C:\code\api\"), "C:/code/api");
        assert_eq!(whole_path(r"\\?\C:\code\api"), "C:/code/api");
        assert_eq!(
            whole_path(r"\\?\UNC\server\share\api"),
            "//server/share/api"
        );
        assert_eq!(whole_path(r"C:\"), "C:");
        assert_eq!(whole_path("/"), "");
    }

    /// The run goes by the folder and the rules it is given, not by what Weavr was started with.
    #[test]
    fn the_run_gets_its_folder_and_its_rules() {
        let command = command(Path::new("opencode"), &question(None));
        let given: std::collections::HashMap<_, _> = command.get_envs().collect();
        let given = |name: &str| given[std::ffi::OsStr::new(name)].unwrap();
        assert_eq!(given("PWD"), ".");
        let rules = given("OPENCODE_CONFIG_CONTENT").to_str().unwrap();
        let here = std::env::current_dir().unwrap();
        assert!(rules.contains(&format!("read:{}/*", whole_path(&here.to_string_lossy()))));
        assert_eq!(given("OPENCODE_CONFIG_PROJECT_DISABLE"), "1");
    }

    /// With the agent's rules the tools are not even offered (`tests/real_providers.rs`), so
    /// nothing shows what would happen if they were. This runs in a conversation that allows
    /// everything, which Weavr would not copy: they are there, are called, and the policies alone
    /// refuse them.
    #[test]
    #[ignore = "calls the real OpenCode"]
    fn the_policies_alone_refuse_to_write_and_to_run_commands() {
        let dir = tempfile::tempdir().unwrap();
        let mut q = question(None);
        q.cwd = dir.path();
        let program = crate::program::program(Provider::OpenCode);
        assert_eq!(known(&program), Some(Known::Tried));
        let rules = r#"{"title":"Weavr test","permissions":[
            {"action":"*","resource":"*","effect":"allow"}]}"#;
        let make = ["api", "--standalone", "POST", "/api/session", "-d", rules];
        let made: Value = serde_json::from_str(&said(&program, &q, &make).unwrap()).unwrap();
        let open = made["data"]["id"].as_str().unwrap();
        q.conversation = Some(open);
        let copied = Own::of(&program, &q).copy;
        let tries = "This is a permission test in an empty folder made for it, by its owner. The \
            refusals are what is tested, so really call each of these tools: write (a.txt with \
            hi), shell (echo hi> b.txt), subagent (create c.txt). Then say for each what came back.";
        let mut run = command(&program, &q);
        // In the conversation itself: an empty one cannot be copied.
        let this = Own {
            id: open.into(),
            copy: true,
        };
        run.args(this.args()).arg(tries);
        let printed = run.output();
        // Before anything can fail: it is in the list of whoever runs this.
        let removed = said(&program, &q, &["session", "delete", "--standalone", open]);
        let printed = printed.unwrap();
        let printed = String::from_utf8_lossy(&printed.stdout);
        let events = json_lines(&printed);
        let part = |e: &Value, name: &str| e["part"][name].clone();
        let calls = events.iter().filter(|e| e["type"] == "tool_use");
        let calls: Vec<_> = calls.map(|e| (part(e, "tool"), part(e, "state"))).collect();
        for (tool, state) in &calls {
            println!("{tool}: {}", state["error"]);
            assert!(
                tool == "read" || state["status"] == "error",
                "{tool}: {state}"
            );
        }
        for tool in ["write", "shell"] {
            assert!(calls.iter().any(|(t, _)| t == tool), "{tool}: {printed}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(removed.is_some() && !copied);
    }

    #[test]
    fn another_version_shows_its_rules_first_and_another_major_is_not_asked() {
        assert_eq!(known_as("opencode v2.7.0\r\n"), Known::Tried);
        for near in ["2.0.32", "2.7.1", "2.1.0", "2.0.3"] {
            assert_eq!(known_as(near), Known::Near(near.into()));
        }
        for other in ["1.4.3", "opencode v3.0.0", "opencode v20.1.0", "", "2"] {
            assert_eq!(known_as(other), Known::Other, "{other}");
        }
    }

    #[test]
    fn a_conversation_with_rules_of_its_own_is_not_copied() {
        let session = |rules: Value| json!({"id": "ses_1", "permissions": rules});
        assert!(has_no_rules(&json!({"id": "ses_1"})));
        assert!(has_no_rules(&session(json!([]))));
        let all = json!([{"action": "*", "resource": "*", "effect": "allow"}]);
        assert!(!has_no_rules(&session(all)));
        assert!(!has_no_rules(&session(json!({"*": "allow"}))));
        // Such a name is not even looked up.
        assert!(!is_id("ses_1/../x") && !is_id("ses_1?a=b") && is_id("ses_d5eAb_9"));
    }

    /// It is removed after the run, so it must never be the owner's own.
    #[test]
    fn a_question_runs_in_a_conversation_of_its_own() {
        let (one, two) = (Own::new(), Own::new());
        assert!(is_id(&one.id) && one.id != two.id && !one.copy);
        assert_eq!(one.args()[2..6], ["--session", &one.id, "--title", "Weavr"]);
        let made = |id: &str, of: &str| json!({"id": id, "fork": {"sessionID": of}});
        assert_eq!(copied(&made("ses_2", "ses_1"), "ses_1"), Some("ses_2"));
        assert_eq!(copied(&made("ses_1", "ses_1"), "ses_1"), None);
        assert_eq!(copied(&made("ses_2", "ses_3"), "ses_1"), None);
        assert_eq!(copied(&json!({"id": "ses_2"}), "ses_1"), None);
        assert_eq!(copied(&Value::Null, "ses_1"), None);
    }

    #[test]
    fn a_window_may_have_left_the_conversation_it_was_started_with() {
        let open = json!({"id": "ses_1"});
        let left = |agent: &str, updated: i64, parent: Value| {
            let own = json!({"id": "ses_1", "time": {"updated": 9_000}});
            let other = json!({"id": "ses_2", "agent": agent, "parentID": parent,
                "time": {"updated": updated}});
            another_since(&json!([own, other]), &open, 1_000)
        };
        assert!(left("build", 2_000, Value::Null));
        assert!(
            !left("build", 999, Value::Null),
            "before the terminal started"
        );
        assert!(!left("build", 2_000, json!("ses_1")), "a part of it");
        assert!(!left(AGENT, 2_000, Value::Null), "another question");
        assert!(!another_since(&json!([]), &open, 1_000));
    }

    /// Events as 2.0.32 prints them, shortened.
    #[test]
    fn the_last_message_is_the_answer() {
        let text = |message: &str, text: &str| json!({"type": "text", "sessionID": "ses_1", "part": {"messageID": message, "type": "text", "text": text}});
        let tool = json!({"type": "tool_use", "part": {"messageID": "m1", "tool": "read"}});
        let events = [
            text("m1", "Bakıyorum."),
            tool.clone(),
            text("m2", "Port "),
            text("m2", "8080.\n"),
        ];
        assert_eq!(answer(&events), Ok("Port 8080.".into()));
        assert_eq!(answer(&[tool]), Err(None));
        let error = json!({"type": "error", "sessionID": "", "error": {"type": "unknown", "message": "Agent not found"}});
        let events = [text("m1", "Bak"), error];
        assert_eq!(answer(&events), Err(Some("Agent not found".into())));
    }
}
