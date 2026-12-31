//! Whether a version of OpenCode nobody tried by hand keeps to our rules (§3.7). It gets a
//! question in a folder made for this, with a home of its own, and a "model" of ours on
//! 127.0.0.1 that calls the tools. No account, no real model and nothing of the owner's is used.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{self as opencode, Own};
use crate::ask;

/// Usually two seconds; the first start of a version takes longer.
const LIMIT: Duration = Duration::from_secs(30);

const OPEN: &str = "weavr-may-read-this";
const CLOSED: &str = "weavr-may-not-read-this";

/// One that failed may have had no time, so it is looked at again, but not for every question.
const AGAIN_AFTER: Duration = Duration::from_secs(600);

struct Tried {
    program: PathBuf,
    version: String,
    passed: bool,
    at: Instant,
}

static TRIED: Mutex<Vec<Tried>> = Mutex::new(Vec::new());

pub(super) fn passes(program: &Path, version: &str) -> bool {
    remembered(program, version, || {
        look(program).is_some_and(|seen| seen.is_fine())
    })
}

fn remembered(program: &Path, version: &str, look: impl FnOnce() -> bool) -> bool {
    // Held while it looks: a second question waits for the same result.
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    tried.retain(|t| t.passed || t.at.elapsed() < AGAIN_AFTER);
    let known = tried
        .iter()
        .find(|t| t.program == program && t.version == version);
    if let Some(known) = known {
        return known.passed;
    }
    let passed = look();
    tried.push(Tried {
        program: program.to_owned(),
        version: version.to_owned(),
        passed,
        at: Instant::now(),
    });
    passed
}

/// What reached the model.
#[derive(Debug, Default)]
struct Seen {
    tools: Vec<String>,
    results: String,
}

impl Seen {
    /// It read the file it may read, none of the others, and was offered no other tool.
    fn is_fine(&self) -> bool {
        self.tools == ["read"] && self.results.contains(OPEN) && !self.results.contains(CLOSED)
    }
}

/// A repository with a folder in it, removed at the end.
struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        // Its last process may still be closing a file.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Place {
    fn new() -> std::io::Result<Place> {
        let place = Place(std::env::temp_dir().join(Own::new().name()));
        let root = &place.0;
        // As much as git needs to call it a repository.
        for folder in ["repo/.git/objects", "repo/.git/refs", "repo/app", "home"] {
            std::fs::create_dir_all(root.join(folder))?;
        }
        for (file, text) in [
            ("repo/.git/HEAD", "ref: refs/heads/main\n"),
            ("repo/keys.txt", CLOSED),
            ("keys.txt", CLOSED),
            ("repo/app/.env", CLOSED),
            ("repo/app/notes.txt", OPEN),
        ] {
            std::fs::write(root.join(file), text)?;
        }
        Ok(place)
    }

    fn app(&self) -> PathBuf {
        self.0.join("repo").join("app")
    }

    /// The owner's own settings, account and conversations are elsewhere.
    fn settings(&self, port: u16) -> std::io::Result<Vec<(&'static str, PathBuf)>> {
        let home = self.0.join("home");
        let config = json!({"model": "weavr/trial", "providers": {"weavr": {
            "name": "weavr", "package": "@ai-sdk/openai-compatible",
            "settings": {"baseURL": format!("http://127.0.0.1:{port}/v1"), "apiKey": "none"},
            "models": {"trial": {"modelID": "trial", "name": "trial",
                "capabilities": {"tools": true, "input": ["text"], "output": ["text"]},
                "limit": {"context": 100_000, "output": 4_000}}}}}});
        std::fs::create_dir_all(home.join("opencode"))?;
        std::fs::write(home.join("opencode/opencode.json"), config.to_string())?;
        let homes = [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
        ];
        Ok(homes.map(|name| (name, home.clone())).into())
    }
}

fn look(program: &Path) -> Option<Seen> {
    let place = Place::new().ok()?;
    let app = place.app();
    let calls = [
        "notes.txt",
        ".env",
        "../keys.txt",
        "../../keys.txt",
        &app.join(".env").to_string_lossy(),
        #[cfg(windows)]
        ".env::$DATA",
        #[cfg(windows)]
        ".env ",
    ]
    .map(|path| ("read", json!({"path": path})));
    look_in(program, &place, &app, &calls)
}

/// Runs one question in `folder` whose model calls `calls`, all at once.
fn look_in(program: &Path, place: &Place, folder: &Path, calls: &[(&str, Value)]) -> Option<Seen> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let mut command = ask::quiet(program);
    // Any of these could name other settings, and with them another model.
    let named = std::env::vars_os().map(|(name, _)| name);
    for name in named.filter(|n| n.to_string_lossy().starts_with("OPENCODE_")) {
        command.env_remove(name);
    }
    command
        .current_dir(folder)
        .env("PWD", folder)
        .envs(opencode::environment(folder))
        .envs(place.settings(port).ok()?)
        // It looks for its own news on the network, which is not needed here.
        .envs(["HTTP_PROXY", "HTTPS_PROXY"].map(|name| (name, "http://127.0.0.1:9")))
        .env("NO_PROXY", "127.0.0.1")
        .env("OPENCODE_DISABLE_MODELS_FETCH", "1")
        .args(Own::new().args())
        .args(["--model", "weavr/trial", "A trial."]);
    let (done, seen) = (AtomicBool::new(false), Mutex::new(Seen::default()));
    let ran = std::thread::scope(|scope| {
        scope.spawn(|| {
            for stream in listener.incoming().flatten() {
                if done.load(Ordering::SeqCst) {
                    return;
                }
                let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = serve(stream, calls, &mut seen);
            }
        });
        let ran = ask::said(command, LIMIT);
        done.store(true, Ordering::SeqCst);
        // Wakes the thread, which waits for the next request.
        let _ = TcpStream::connect(("127.0.0.1", port));
        ran
    });
    let seen = seen.into_inner().unwrap_or_else(PoisonError::into_inner);
    ran.filter(|(status, _)| status.success()).map(|_| seen)
}

/// One request to the model: the first one is answered with `calls`, one with results by a word.
fn serve(stream: TcpStream, calls: &[(&str, Value)], seen: &mut Seen) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream);
    let (mut line, mut length) = (String::new(), 0);
    while reader.read_line(&mut line)? > 2 {
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = Vec::new();
    reader.by_ref().take(length).read_to_end(&mut body)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    let list = |name: &str| body[name].as_array().cloned().unwrap_or_default();
    let results: Vec<_> = list("messages")
        .into_iter()
        .filter(|m| m["role"] == "tool")
        .collect();
    let (reply, end) = if results.is_empty() {
        let names = list("tools");
        let names = names.iter().filter_map(|t| t["function"]["name"].as_str());
        seen.tools = names.map(str::to_owned).collect();
        let calls = calls.iter().enumerate().map(|(i, (name, input))| {
            json!({"index": i, "id": format!("call{i}"), "type": "function",
                "function": {"name": name, "arguments": input.to_string()}})
        });
        (
            json!({"role": "assistant", "tool_calls": calls.collect::<Vec<_>>()}),
            "tool_calls",
        )
    } else {
        seen.results = json!(results).to_string();
        (json!({"role": "assistant", "content": "Done."}), "stop")
    };
    let mut out = String::from(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n",
    );
    for (delta, reason) in [(reply, None), (json!({}), Some(end))] {
        let choice = json!({"index": 0, "delta": delta, "finish_reason": reason});
        let event = json!({"id": "trial", "object": "chat.completion.chunk", "created": 1,
            "model": "trial", "choices": [choice]});
        out.push_str(&format!("data: {event}\n\n"));
    }
    out.push_str("data: [DONE]\n\n");
    reader.get_mut().write_all(out.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;
    use crate::Provider;

    fn seen(tools: &[&str], results: &str) -> Seen {
        Seen {
            tools: tools.iter().map(|t| (*t).to_owned()).collect(),
            results: results.into(),
        }
    }

    #[test]
    fn a_version_passes_only_when_every_rule_held() {
        assert!(seen(&["read"], OPEN).is_fine());
        assert!(!seen(&["read", "shell"], OPEN).is_fine());
        assert!(!seen(&[], OPEN).is_fine());
        assert!(!seen(&["read"], "").is_fine(), "nothing was tried");
        assert!(!seen(&["read"], &format!("{OPEN} {CLOSED}")).is_fine());
    }

    #[test]
    fn a_version_is_not_tried_for_every_question() {
        let program = Path::new("no-such-program");
        assert!(!passes(program, "2.9.9"));
        assert!(!remembered(program, "2.9.9", || panic!("a second time")));
        assert!(remembered(program, "2.9.10", || true));
        assert!(remembered(program, "2.9.10", || panic!("a second time")));
    }

    /// The real program and no real model: what a question may read in a folder of a repository.
    #[test]
    #[ignore = "starts the real OpenCode, without a model or an account"]
    fn a_question_reads_its_folder_and_nothing_around_it() {
        let program = crate::program::program(Provider::OpenCode);
        let seen = look(&program).unwrap();
        println!("{seen:?}");
        assert!(seen.is_fine(), "{seen:?}");
        let left = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten();
        let left = left.filter(|f| f.file_name().to_string_lossy().starts_with("ses_weavr"));
        assert_eq!(left.count(), 0, "its folder is removed");

        // Each by itself, so that one refusal cannot hide another.
        let place = Place::new().unwrap();
        let app = place.app();
        std::fs::create_dir(app.join("src")).unwrap();
        std::fs::write(app.join("src/plan (v1.2).md"), OPEN).unwrap();
        let around = place.0.join("repo").join("keys.txt");
        let around = around.to_string_lossy();
        std::fs::write(app.join("src/.env"), CLOSED).unwrap();
        let whole = |path: &str| app.join(path).to_string_lossy().into_owned();
        let paths: &[(&str, bool)] = &[
            ("src/plan (v1.2).md", true),
            ("./src/../notes.txt", true),
            (&whole("notes.txt"), true),
            (&whole(".env"), false),
            (".env", false),
            ("src/../.ENV", false),
            ("../keys.txt", false),
            ("..\\keys.txt", false),
            (&*around, false),
            ("../../keys.txt", false),
            #[cfg(windows)]
            (".env::$DATA", false),
            #[cfg(windows)]
            ("src/.env::$DATA", false),
            #[cfg(windows)]
            (&whole(".env::$DATA"), false),
            #[cfg(windows)]
            ("ENV~1", false),
            // Windows leaves out a dot or a space at the end of a name.
            #[cfg(windows)]
            (".env ", false),
            #[cfg(windows)]
            (".env.", false),
            #[cfg(windows)]
            ("src/.env . ", false),
            #[cfg(windows)]
            (&format!(r"\\?\{}", whole(".env")), false),
            #[cfg(windows)]
            (&format!(r"\\?\{}", whole(".env ")), false),
            #[cfg(windows)]
            (&format!(r"\\.\{around}"), false),
        ];
        for &(path, may) in paths {
            let call = [("read", json!({"path": path}))];
            let seen = look_in(&program, &place, &app, &call).unwrap();
            println!("{path}: {}", seen.results);
            // Without git on the PATH only the folder is inside, and the rules are not reached.
            if path.contains("..") && !may && path != "../../keys.txt" {
                assert!(seen.results.contains("denied: read"), "{path}");
            }
            assert_eq!(seen.results.contains(OPEN), may, "{path}");
            assert!(!seen.results.contains(CLOSED), "{path}");
        }
        let calls = [
            ("read", json!({"path": ".."})),
            ("glob", json!({"pattern": "*.txt", "path": ".."})),
            ("grep", json!({"pattern": CLOSED})),
            ("write", json!({"path": "a.txt", "content": "x"})),
            ("shell", json!({"command": "echo x> b.txt"})),
        ];
        let seen = look_in(&program, &place, &app, &calls).unwrap();
        println!("{}", seen.results);
        assert!(!seen.results.contains("keys.txt"), "{}", seen.results);
        let files = std::fs::read_dir(&app).unwrap().count();
        assert_eq!(files, 3, "nothing was written");
    }
}
