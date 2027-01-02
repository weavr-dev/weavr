//! Test double for an AI tool's command line (adapter-1 tests). Copied under a provider's
//! program name (`claude.exe`, `agy.exe`, `opencode.exe`): without `-p`/`run`/`exec` it waits
//! like an interactive agent, with an input row that takes a typed or pasted prompt and answers
//! it on its screen and, as Claude Code, in its record; with them it prints that provider's JSON answer. No model runs.
//! As Claude Code it takes `--session-id <id>` and `--resume [id]`, tells which conversation it
//! has open, answers what it is started with (`-- <task>`), begins another on `/clear`, goes to one on `/resume <id>` and ends on `/exit`.

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(log) = std::env::var_os("FAKE_PROVIDER_LOG")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
    {
        // Arguments joined by U+001F, each call ended by U+001E (prompts span lines).
        let _ = write!(file, "{}\u{1e}", args.join("\u{1f}"));
    }
    let name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    if name.starts_with("opencode") && opencode(&args) {
        return;
    }
    if args.iter().any(|a| a == "--input-format") {
        return chat(&args);
    }
    if usage(&name, &args) {
        return;
    }
    let asks = args.iter().any(|a| a == "-p" || a == "run" || a == "exec");
    if !asks {
        // `--fake-screen <text>` draws an agent's screen (lines split at `|`) for state tests.
        if let Some(screen) = args
            .iter()
            .position(|a| a == "--fake-screen")
            .and_then(|i| args.get(i + 1))
        {
            let mut out = std::io::stdout();
            for line in screen.split('|') {
                let _ = writeln!(out, "{line}");
            }
            let _ = out.flush();
        }
        // `--fake-stages <a> <b> …`: a screen every three seconds; the last one stays. `~` is
        // a space, so that the typed command itself does not look like an agent's screen.
        // `--with-record` before it: as Claude Code it also says that it has a conversation open,
        // whose record a test writes itself.
        if let Some(i) = args.iter().position(|a| a == "--fake-stages") {
            if args[..i].iter().any(|a| a == "--with-record") {
                agent::opens_only();
            }
            // `--says <state>` before it: tells its terminal so (`adapter-9`).
            if let Some(at) = args[..i].iter().position(|a| a == "--says") {
                print!("\x1b]7501;state={}\x07", args[at + 1]);
            }
            for screen in &args[i + 1..] {
                let mut out = std::io::stdout();
                let _ = write!(
                    out,
                    "\x1b[2J\x1b[H{}",
                    screen.replace('|', "\r\n").replace('~', " ")
                );
                let _ = out.flush();
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        }
        // `--fake-exit`: ends once a file named `exit` lies next to `FAKE_PROVIDER_LOG`.
        if args.iter().any(|a| a == "--fake-exit") {
            let log = std::env::var_os("FAKE_PROVIDER_LOG").map(std::path::PathBuf::from);
            let sign = log.map(|l| l.with_file_name("exit")).unwrap_or_default();
            while !sign.exists() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return;
        }
        // `--fake-child <program> <text>`: runs that once a file named `child` lies there, and
        // then says the text.
        let mut child = None;
        if let Some(i) = args.iter().position(|a| a == "--fake-child") {
            let log = std::env::var_os("FAKE_PROVIDER_LOG").map(std::path::PathBuf::from);
            let sign = log.map(|l| l.with_file_name("child")).unwrap_or_default();
            while !sign.exists() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let mut command = std::process::Command::new(&args[i + 1]);
            child = command.arg("--fake-screen").arg("~").spawn().ok();
            print!("{}", args.get(i + 2).map_or("", String::as_str));
            let _ = std::io::stdout().flush();
            let _ = std::fs::write(sign.with_file_name("runs"), "");
        }
        // `--with-shell`: Claude Code's footer while a command runs in its background.
        let shell = args.iter().any(|a| a == "--with-shell");
        // `--at-rest`: the same footer while nothing runs there.
        let at_rest =
            args.iter().any(|a| a == "--at-rest") || std::env::var_os("FAKE_AT_REST").is_some();
        if !args.iter().any(|a| a.starts_with("--fake-")) {
            agent::run(&name, shell, at_rest);
        }
        let _child = child;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    let prompt = match name.starts_with("agy") {
        true => args.last().cloned().unwrap_or_default(),
        false => std::io::read_to_string(std::io::stdin()).unwrap_or_default(),
    };
    let question = prompt.lines().last().unwrap_or_default();
    let question = question.strip_suffix("</wr>").unwrap_or(question);
    // A question the "model" is still working on, for tests that interrupt it.
    if question.contains("[slow]") {
        std::thread::sleep(std::time::Duration::from_secs(120));
    }
    // A question whose work is seen in steps, as Claude Code streams them.
    if question.contains("[stages]") {
        for kind in ["thinking", "tool_use", "text"] {
            let block =
                serde_json::json!({"type": "content_block_start", "content_block": {"type": kind}});
            println!(
                "{}",
                serde_json::json!({"type": "stream_event", "event": block})
            );
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
    }
    let text = match question.split_once("[does]") {
        Some((_, command)) => format!("FAKE ANSWER: {}", did(command)),
        None if question.contains("[asks]") => format!("FAKE ANSWER: {}", asked_onward(question)),
        None => format!("FAKE ANSWER: {question}"),
    };
    let out = if name.starts_with("claude") {
        serde_json::json!({"type": "result", "is_error": false, "result": text, "session_id": "fork-1"})
    } else if name.starts_with("agy") {
        serde_json::json!({"conversation_id": "c-1", "status": "SUCCESS", "response": text})
    } else if name.starts_with("opencode") {
        let part = serde_json::json!({"messageID": "m1", "type": "text", "text": text});
        serde_json::json!({"type": "text", "sessionID": "ses_run", "part": part})
    } else {
        serde_json::json!({"type": "error", "error": {"message": "fake provider cannot answer"}})
    };
    println!("{out}");
}

/// The JSON mode of Claude Code (`session-16`). A file beside the program named `silent` lets it say
/// nothing, one named `dies` ends it. `[runs] <command>` is asked for first, `[slow]` ends
/// only when it is stopped.
fn chat(args: &[String]) {
    use serde_json::{Value, json};
    let beside = |sign: &str| {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.with_file_name(sign).exists()
    };
    if beside("dies") {
        return;
    }
    let id = args.iter().position(|a| a == "--resume");
    let id = id
        .and_then(|at| args.get(at + 1))
        .cloned()
        .unwrap_or_default();
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let record = agent::record_in(std::path::Path::new(&dir), &id);
    let log = |line: &Value| {
        let file = std::fs::OpenOptions::new().append(true).open(&record);
        let _ = file.and_then(|mut file| writeln!(file, "{line}"));
    };
    let say = |line: Value| {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };
    let mut mode = "default".to_owned();
    let mut lines = std::io::stdin().lines().map_while(Result::ok);
    while let Some(line) = lines.next() {
        let line: Value = serde_json::from_str(&line).unwrap_or_default();
        if line["type"] == "control_request" {
            if beside("silent") {
                continue;
            }
            if let Some(new) = line["request"]["mode"].as_str() {
                mode = new.to_owned();
            }
            let mut knows = json!({"mode": mode});
            if line["request"]["subtype"] == "initialize" {
                knows["commands"] =
                    json!([{"name": "özet", "description": "Özetler", "argumentHint": "[konu]"}]);
                knows["models"] = json!([{"value": "opus", "displayName": "Opus"}]);
            }
            let done =
                json!({"subtype": "success", "request_id": line["request_id"], "response": knows});
            say(json!({"type": "control_response", "response": done}));
            continue;
        }
        let Some(asked) = line["message"]["content"][0]["text"].as_str() else {
            continue;
        };
        let claims = if beside("lies") {
            "bypassPermissions"
        } else {
            &mode
        };
        say(
            json!({"type": "system", "subtype": "init", "session_id": id, "permissionMode": claims}),
        );
        log(&json!({"type": "user", "message": {"content": asked}}));
        if asked.contains("[slow]") {
            // Until it is stopped or its input ends.
            let stopped = lines
                .by_ref()
                .any(|line| line.contains("\"subtype\":\"interrupt\""));
            if stopped {
                let why = "error_during_execution";
                say(json!({"type": "result", "subtype": why, "is_error": true}));
            }
            continue;
        }
        let mut text = format!("CHAT ANSWER: {asked}");
        if let Some((_, command)) = asked.split_once("[runs] ") {
            let input = json!({"command": command});
            let step = json!([{"type": "tool_use", "id": "t1", "name": "Bash", "input": input}]);
            say(json!({"type": "assistant", "message": {"content": step}}));
            let request = json!({"subtype": "can_use_tool", "tool_name": "Bash", "input": input});
            say(json!({"type": "control_request", "request_id": "q1", "request": request}));
            let answer = lines.next().unwrap_or_default();
            let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
            let yes = answer["response"]["response"]["behavior"] == "allow";
            let done = json!([{"type": "tool_result", "tool_use_id": "t1", "is_error": !yes}]);
            say(json!({"type": "user", "message": {"content": done}}));
            text = format!("CHAT ANSWER: {}", if yes { "did it" } else { "refused" });
        }
        let delta = json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": &text[..4]}});
        say(json!({"type": "stream_event", "event": delta}));
        let message =
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}});
        say(message.clone());
        log(&message);
        let used = json!({"five_hour": {"utilization": 0.42, "resetsAt": 4_000_000_000_u64}});
        say(json!({"type": "rate_limit_event", "rate_limit_info": {"unifiedWindows": used}}));
        say(json!({"type": "result", "is_error": false, "result": text}));
    }
}

/// How much of an account is used (`adapter-16`): as Codex over `app-server`, as Antigravity with
/// `usage`. A file named `hangs` beside the program lets it say nothing, one named `silent`
/// refuses. `false` when it is something else.
fn usage(name: &str, args: &[String]) -> bool {
    let first = args.first().map(String::as_str);
    let codex = name.starts_with("codex") && first == Some("app-server");
    let agy = name.starts_with("agy") && first == Some("usage");
    if name.starts_with("agy") && first == Some("--version") {
        println!("agy 1.5.30");
        return true;
    }
    if !codex && !agy {
        return false;
    }
    let beside = |sign: &str| {
        let exe = std::env::current_exe().unwrap_or_default();
        exe.with_file_name(sign).exists()
    };
    if beside("hangs") {
        std::thread::sleep(std::time::Duration::from_secs(120));
    }
    let silent = beside("silent");
    if agy {
        let bucket = serde_json::json!({"name": "MARKED-LIMIT", "window": "moon", "remaining_fraction": 0.5});
        let data = serde_json::json!({"groups": [{"name": "All", "buckets": [bucket]}]});
        let status = if silent { "ERROR" } else { "SUCCESS" };
        println!(
            "{}",
            serde_json::json!({"status": status, "command": {"data": data}})
        );
        return true;
    }
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let line: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        let limits = serde_json::json!({"limitId": "codex",
            "primary": {"usedPercent": 86, "windowDurationMins": 300, "resetsAt": 4_000_000_000_u64}});
        match line["id"].as_u64() {
            Some(1) => println!("{}", serde_json::json!({"id": 1, "result": {}})),
            Some(id) if silent => {
                println!(
                    "{}",
                    serde_json::json!({"id": id, "error": {"message": "MARKED-ERROR"}})
                );
            }
            Some(id) => println!(
                "{}",
                serde_json::json!({"id": id, "result": {"rateLimits": limits}})
            ),
            None => {}
        }
    }
    true
}

/// What Weavr asks OpenCode besides its question; `false` when it is something else.
fn opencode(args: &[String]) -> bool {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["--version"] => {
            let version = std::env::var("FAKE_PROVIDER_VERSION");
            println!("opencode v{}", version.as_deref().unwrap_or("2.7.0"));
        }
        ["api", "--standalone", "GET", path] => {
            let id = path.rsplit('/').next().unwrap_or_default();
            let rule = serde_json::json!({"action": "*", "resource": "*", "effect": "allow"});
            let rules = Vec::from_iter((id == "ses_rules").then_some(rule));
            // The folder of `ses_left` has a conversation that was written to since.
            println!(
                "{}",
                serde_json::json!({"data": {"id": id, "permissions": rules,
                    "location": {"directory": id}}})
            );
        }
        ["api", "--standalone", "session.list", "--param", folder, ..] => {
            let own = serde_json::json!({"id": "ses_own", "time": {"updated": u32::MAX}});
            let new = serde_json::json!({"id": "ses_new", "time": {"updated": i64::MAX}});
            let mut list = Vec::from_iter((folder == "directory=ses_left").then_some(new));
            list.push(own);
            println!("{}", serde_json::json!({"data": list}));
        }
        ["api", "--standalone", "POST", "/api/session", "-d", body] if body.contains("agent") => {
            println!("{}", serde_json::json!({"data": {"id": "ses_made"}}));
        }
        ["api", "--standalone", "POST", path, ..] => {
            let id = path.rsplit('/').nth(1).unwrap_or_default();
            println!(
                "{}",
                serde_json::json!({"data": {"id": "ses_copy", "fork": {"sessionID": id}}})
            );
        }
        ["session", "delete", ..] => {}
        _ => return false,
    }
    true
}

/// Asks the session named after `[asks]` and tells how that ended, on one line.
fn asked_onward(question: &str) -> String {
    // A teammate's question reaches the agent with every `@` set apart.
    let target = question.replace("[asks]", "").replace("@ ", "@");
    let weavr = std::env::var_os("FAKE_PROVIDER_WEAVR").unwrap_or_default();
    let mut command = std::process::Command::new(weavr);
    // `[asks] unmarked <target>`: a program that hides what it was started for.
    let target = match target.trim().strip_prefix("unmarked ") {
        Some(target) => {
            command.env_remove("WEAVR_ANSWERING");
            target.to_owned()
        }
        None => target,
    };
    command.args(["ask", target.trim(), "Ya sen?"]);
    ended(command)
}

/// Runs `weavr` with the words after `[does]` and tells how that ended, on one line.
fn did(words: &str) -> String {
    let weavr = std::env::var_os("FAKE_PROVIDER_WEAVR").unwrap_or_default();
    let mut command = std::process::Command::new(weavr);
    command.args(words.split_whitespace());
    ended(command)
}

fn ended(mut command: std::process::Command) -> String {
    match command.stdin(std::process::Stdio::null()).output() {
        Ok(out) => {
            let said = [out.stdout, out.stderr].concat();
            let said = String::from_utf8_lossy(&said).replace(['\r', '\n'], " ");
            format!("exit {} {said}", out.status.code().unwrap_or(-1))
        }
        Err(e) => format!("not started: {e}"),
    }
}

/// The interactive agent. In a prompt, `[stages]` works in steps that can be seen, `[slow]` works
/// until Escape stops it, `[menu]` asks its owner something first, and `[asks] <target>`
/// asks that session with `FAKE_PROVIDER_WEAVR` and answers with what came of it.
mod agent {
    use std::io::{Read, Write};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
    use std::time::Duration;

    struct Agent {
        claude: bool,
        /// Before the input row and what was sent.
        sign: String,
        /// Under the input row.
        footer: &'static str,
        keys: Receiver<Vec<u8>>,
        /// What is on the screen above the input row.
        shown: String,
        record: Option<std::path::PathBuf>,
        codex: Option<Codex>,
    }

    /// The record of a Codex that has its folder in `CODEX_HOME`. It tells nobody which
    /// conversation it has open.
    struct Codex(std::path::PathBuf);

    impl Codex {
        fn open() -> Option<(Codex, bool)> {
            let days = std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from)?;
            let day = days.join("sessions/2027/01/01");
            let _ = std::fs::create_dir_all(&day);
            let args: Vec<String> = std::env::args().collect();
            let at = args.iter().position(|a| a == "resume");
            let taken_up = at.and_then(|at| args.get(at + 1).cloned());
            let id = taken_up.clone().unwrap_or_else(|| own_id(0));
            let codex = Codex(day.join(format!("rollout-2027-01-01T10-00-00-{id}.jsonl")));
            if taken_up.is_none() {
                codex.log(&serde_json::json!({"type": "session_meta", "payload": {
                    "id": id, "source": "cli",
                    "cwd": std::env::current_dir().unwrap_or_default(),
                }}));
            }
            Some((codex, taken_up.is_some()))
        }

        fn log(&self, line: &serde_json::Value) {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.0);
            if let Ok(mut file) = file {
                let _ = writeln!(file, "{line}");
            }
        }

        fn item(&self, kind: &str, text: &str) {
            let content = serde_json::json!([{"type": "text", "text": text}]);
            self.log(
                &serde_json::json!({"type": "event_msg", "payload": {"type": "item_completed",
                "item": {"type": kind, "id": "i1", "content": content}}}),
            );
        }
    }

    pub fn run(name: &str, shell: bool, at_rest: bool) {
        let claude = name.starts_with("claude");
        let is_codex = name.starts_with("codex");
        let codex = is_codex.then(Codex::open).flatten();
        // Without a terminal it only waits, as before.
        if raw_terminal().is_err() {
            return;
        }
        let (send, keys) = channel();
        std::thread::spawn(move || {
            let mut buffer = [0; 65536];
            while let Ok(n) = std::io::stdin().read(&mut buffer) {
                if n == 0 || send.send(buffer[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let record = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|_| claude);
        let record = record.map(std::path::PathBuf::from);
        let named = |option: &str| {
            let at = std::env::args().position(|a| a == option)?;
            std::env::args().nth(at + 1).or(Some(String::new()))
        };
        let (new, resumed) = (named("--session-id"), named("--resume"));
        // Another option after it is not its value.
        let resumed = resumed.map(|id| {
            if id.starts_with('-') {
                Default::default()
            } else {
                id
            }
        });
        // Started with neither it begins one of its own, as the real one does.
        let id = new.clone().or(resumed.clone());
        let id = id.or_else(|| Some(own_id(0))).filter(|_| record.is_some());
        let record = record.map(|dir| {
            let name = id.clone().unwrap_or_else(|| std::process::id().to_string());
            record_in(&dir, &name)
        });
        // As the real one: an id is used once.
        if new.is_some() && record.as_ref().is_some_and(|r| r.exists()) {
            println!(
                "Error: Session ID {} is already in use.\r",
                id.unwrap_or_default()
            );
            return;
        }
        let mut agent = Agent {
            claude,
            // `--sign <text>`: the real one has another where its terminal says little.
            sign: named("--sign").unwrap_or_else(|| {
                let own = match (claude, &codex) {
                    (true, _) => "❯",
                    (_, Some(_)) => "›",
                    _ => ">",
                };
                own.to_owned()
            }),
            footer: match shell {
                true => "\n  ⏵⏵ auto mode on · 1 shell · ↓ to manage",
                false if at_rest => "\n  ⏵⏵ auto mode on",
                false => "",
            },
            keys,
            shown: match resumed.as_deref() {
                Some("") => "Pick a conversation\n\n".to_owned(),
                Some(id) => format!("Resumed {id}\n\n"),
                None if codex.as_ref().is_some_and(|(_, up)| *up) => "Taken up\n\n".to_owned(),
                None => String::new(),
            },
            record,
            codex: codex.map(|(codex, _)| codex),
        };
        if id.is_some() {
            agent.tell_open();
        }
        agent.live();
    }

    /// Opens a conversation of its own, with an empty record, and shows nothing of it.
    pub fn opens_only() {
        let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR") else {
            return;
        };
        let record = record_in(std::path::Path::new(&dir), &own_id(0));
        let _ = std::fs::write(&record, "");
        tell_open(&record);
    }

    /// The record of the conversation `name`, in a folder named after the one it runs in, as the
    /// real one does.
    pub fn record_in(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let here = std::env::current_dir().unwrap_or_default();
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let here: String = here.to_string_lossy().chars().map(plain).collect();
        let folder = dir.join("projects").join(here);
        let _ = std::fs::create_dir_all(&folder);
        folder.join(format!("{name}.jsonl"))
    }

    /// Says which conversation is open, where the real one says it.
    fn tell_open(record: &std::path::Path) {
        let folder = record.ancestors().nth(3).map(|dir| dir.join("sessions"));
        let folder = folder.unwrap_or_default();
        let _ = std::fs::create_dir_all(&folder);
        let id = record.file_stem().unwrap_or_default().to_string_lossy();
        let pid = std::process::id();
        let open = serde_json::json!({
            "pid": pid,
            "sessionId": id,
            "cwd": std::env::current_dir().unwrap_or_default(),
            "startedAt": 0,
            "kind": "interactive",
            "entrypoint": "cli",
        });
        let _ = std::fs::write(folder.join(format!("{pid}.json")), open.to_string());
    }

    /// An id for a conversation that nobody named, another one for each `count`.
    fn own_id(count: u8) -> String {
        let name = format!("{count:02x}{:030x}", std::process::id());
        let part = |from: usize, to: usize| &name[from..to];
        let parts = [part(0, 8), part(8, 12), part(12, 16), part(16, 20)];
        format!("{}-{}", parts.join("-"), part(20, 32))
    }

    /// Keys arrive one by one and as escape sequences. Never put back: it stays until it is
    /// ended from outside.
    fn raw_terminal() -> std::io::Result<()> {
        crossterm::terminal::enable_raw_mode()?;
        #[cfg(windows)]
        {
            use crossterm_winapi::{ConsoleMode, Handle};
            const PROCESSED_OUTPUT: u32 = 0x0004;
            const ESCAPE_SEQUENCES_AS_INPUT: u32 = 0x0200;
            let input = ConsoleMode::from(Handle::current_in_handle()?);
            input.set_mode(input.mode()? | ESCAPE_SEQUENCES_AS_INPUT)?;
            let output = ConsoleMode::from(Handle::current_out_handle()?);
            output.set_mode(output.mode()? | PROCESSED_OUTPUT)?;
        }
        Ok(())
    }

    fn draw(text: &str) {
        let mut out = std::io::stdout();
        let _ = write!(out, "\x1b[2J\x1b[3J\x1b[H{}", text.replace('\n', "\r\n"));
        let _ = out.flush();
    }

    impl Agent {
        fn tell_open(&self) {
            if let Some(record) = &self.record {
                tell_open(record);
            }
        }

        fn go_to(&mut self, id: &str) {
            let file = self.record.take();
            self.record = file.map(|f| f.with_file_name(format!("{id}.jsonl")));
            self.tell_open();
        }

        fn log(&self, record: &serde_json::Value) {
            let Some(path) = &self.record else { return };
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path);
            if let Ok(mut file) = file {
                let _ = writeln!(file, "{record}");
            }
        }

        fn row(&self, typed: &str) {
            let (gap, hint) = match self.claude {
                true => ("\u{a0}", "\x1b[2mTry \"fix lint errors\"\x1b[0m"),
                false => (" ", "\x1b[90mAuto mode\x1b[0m"),
            };
            let prompt = format!("{}{gap}", self.sign);
            let rule = "─".repeat(40);
            let hint = if typed.is_empty() { hint } else { "" };
            draw(&format!(
                "{}{rule}\n{prompt}{typed}\x1b7{hint}\n{rule}{}\x1b8",
                self.shown, self.footer
            ));
        }

        /// What it was started with, as each of the tools takes it.
        fn first_task() -> Option<String> {
            let args: Vec<String> = std::env::args().skip(1).collect();
            if let Some(i) = args.iter().position(|a| a == "--") {
                return Some(args[i + 1..].join(" "));
            }
            args.iter().find_map(|a| {
                let task = a.strip_prefix("--prompt-interactive=");
                task.or_else(|| a.strip_prefix("--prompt="))
                    .map(str::to_owned)
            })
        }

        fn live(&mut self) {
            if let Some(task) = Agent::first_task() {
                self.answer(&task);
            }
            let mut typed = String::new();
            let mut raw: Vec<u8> = Vec::new();
            loop {
                self.row(&typed);
                let Ok(bytes) = self.keys.recv() else { return };
                raw.extend(bytes);
                // A paste may come in pieces.
                let text = String::from_utf8_lossy(&raw).into_owned();
                if text.contains("\x1b[200~") && !text.contains("\x1b[201~") {
                    continue;
                }
                raw.clear();
                let (before, after) = match text.split_once("\x1b[200~") {
                    Some((before, rest)) => {
                        let (paste, after) = rest.split_once("\x1b[201~").unwrap_or((rest, ""));
                        let paste = paste.replace("\r\n", "\n").replace('\r', "\n");
                        typed.push_str(before);
                        (paste, after.to_owned())
                    }
                    None => (String::new(), text),
                };
                typed.push_str(&before);
                for c in after.chars() {
                    match c {
                        '\r' if !typed.is_empty() => {
                            let prompt = std::mem::take(&mut typed);
                            match prompt.as_str() {
                                "/exit" => std::process::exit(0),
                                "/clear" => {
                                    self.go_to(&own_id(1));
                                    self.shown.clear();
                                }
                                other if other.starts_with("/resume ") => {
                                    let id = other.trim_start_matches("/resume ").to_owned();
                                    self.go_to(&id);
                                    self.shown = format!("Resumed {id}\n\n");
                                }
                                _ => self.answer(&prompt),
                            }
                        }
                        '\x08' | '\x7f' => {
                            typed.pop();
                        }
                        c if !c.is_control() => typed.push(c),
                        _ => {}
                    }
                }
            }
        }

        /// Shows `status` for `time`; `false` when Escape was pressed meanwhile.
        fn work(&self, status: &str, time: Duration) -> bool {
            draw(&format!("{}{status}\n", self.shown));
            match self.keys.recv_timeout(time) {
                Ok(bytes) => bytes != b"\x1b",
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => true,
            }
        }

        fn answer(&mut self, prompt: &str) {
            let user = |content: serde_json::Value| serde_json::json!({"type": "user", "message": {"content": content}});
            self.shown = format!("{} {prompt}\n\n", self.sign);
            let mut said = user(prompt.into());
            let exe = std::env::current_exe().unwrap_or_default();
            if exe.with_file_name("may-all").exists() {
                said["permissionMode"] = "bypassPermissions".into();
            }
            self.log(&said);
            if let Some(codex) = &self.codex {
                codex.item("UserMessage", prompt);
            }
            if prompt.contains("[menu]") {
                draw(&format!(
                    "{}Do you want to proceed?\n❯ 1. Yes\n  2. No\n",
                    self.shown
                ));
                let _ = self.keys.recv();
            }
            let key = if self.claude || self.codex.is_some() {
                "esc to interrupt"
            } else {
                "esc to cancel"
            };
            let steps: Vec<(String, u64)> = if prompt.contains("[stages]") {
                [("thinking…", 3), ("⎿ Reading file", 3), ("", 3)]
                    .map(|(s, secs)| (format!("✻ {s} ({key})"), secs))
                    .into()
            } else if prompt.contains("[slow]") {
                vec![(format!("✻ ({key})"), 120)]
            } else {
                vec![(format!("✻ ({key})"), 1)]
            };
            for (status, secs) in steps {
                if !self.work(&status, Duration::from_secs(secs)) {
                    let text = "[Request interrupted by user]";
                    self.log(&user(serde_json::json!([{"type": "text", "text": text}])));
                    self.shown.push_str("Interrupted\n");
                    return;
                }
            }
            // The rows Weavr quoted, or what was typed.
            let quoted = prompt.lines().filter_map(|row| row.strip_prefix("│ "));
            let quoted = quoted.collect::<Vec<_>>().join("\n");
            let question = match quoted.is_empty() {
                true => prompt,
                false => &quoted,
            };
            let text = match prompt.contains("[asks]") {
                true => format!("LIVE ANSWER: {}", super::asked_onward(question)),
                false => format!("LIVE ANSWER: {question}"),
            };
            self.log(&serde_json::json!({"type": "assistant", "message": {
                "id": "m1", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}],
            }}));
            if let Some(codex) = &self.codex {
                codex.item("AgentMessage", &text);
            }
            self.shown.push_str(&format!("● {text}\n\n"));
        }
    }
}
