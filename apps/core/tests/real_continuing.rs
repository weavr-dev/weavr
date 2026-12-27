//! A conversation goes on after its terminal ended, with the real Claude Code (`adapter-1`
//! §3.8). It calls a real model, seven times for the tool in terminals of its own and four times
//! for the tool typed in a shell, with very short prompts, so it runs only on request:
//! `cargo test -p weavr-core --test real_continuing -- --ignored`. The records it makes, in
//! folders of its own, are removed at the end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use screen::*;
use support::*;
use weavr_client::{AttachEvent, Attached, Connection, Request, Response, SessionView, StatePaths};
use weavr_session::{Layout, PtyProcess, SessionId, SplitDir};

/// The answer must not be on the screen already, where the question that gave the word is.
const ASK: &str = "Reply with only the code word, a plus sign, and the code word once more.";

/// The smallest model, without the instructions of the repository around the folders.
const PLAIN: [&str; 5] = [
    "--safe-mode",
    "--setting-sources",
    "user",
    "--model",
    "haiku",
];

struct Place {
    home: TestHome,
    /// The test program instead of the real tool, to try the test itself.
    fake: Option<PathBuf>,
    folders: [PathBuf; 3],
    /// The processes of the tool that were seen.
    tools: Mutex<Vec<u32>>,
    work: tempfile::TempDir,
}

impl Place {
    fn new() -> Place {
        let home = TestHome::new();
        // Inside the repository, which whoever works on it told the tool to trust.
        let work = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let folders = ["shop-api", "web-shop", "web shop"].map(|name| work.path().join(name));
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let fake = std::env::var_os("WEAVR_TEST_FAKE").map(|_| {
            let tool = home.path().join("claude.exe");
            std::fs::copy(fake_provider(), &tool).unwrap();
            tool
        });
        let place = Place {
            home,
            fake,
            folders,
            tools: Mutex::default(),
            work,
        };
        place.service();
        place
    }

    /// Starts the service as a person's own shell would: whoever runs this may do so inside
    /// Claude Code, which tells the ones under it to behave otherwise.
    fn service(&self) {
        let mut command = self.home.command(&["sessions"]);
        for (name, _) in std::env::vars_os() {
            let own = name.to_string_lossy().to_uppercase();
            if own.starts_with("CLAUDE") && own != "CLAUDE_CONFIG_DIR" {
                command.env_remove(name);
            }
        }
        if let Some(tool) = &self.fake {
            command.env("CLAUDE_CONFIG_DIR", self.home.path().join("claude"));
            command.env("WEAVR_PROVIDER_CLAUDE_CODE", tool);
        }
        let system = std::env::var("PATH").unwrap();
        let path = format!("{};{system}", self.home.path().display());
        command.env("PATH", path);
        assert!(command.output().unwrap().status.success());
    }

    fn restart(&self) {
        ok(&self.home, &["daemon", "stop", "--yes"]);
        self.service();
    }

    fn projects(&self) -> PathBuf {
        self.claude().join("projects")
    }

    fn claude(&self) -> PathBuf {
        let home = weavr_client::user_home().unwrap();
        match self.fake {
            Some(_) => self.home.path().join("claude"),
            None => weavr_adapter::claude_dir(&home),
        }
    }

    /// The records of the conversations in `folder`.
    fn records(&self, folder: &Path) -> Vec<PathBuf> {
        let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
        let name: String = folder.to_string_lossy().chars().map(plain).collect();
        let files = std::fs::read_dir(self.projects().join(name));
        let files = files.into_iter().flatten().flatten().map(|f| f.path());
        files
            .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
            .collect()
    }

    async fn call(&self, request: Request) -> Response {
        self.connect().await.call(request).await.unwrap()
    }

    async fn connect(&self) -> Connection {
        let paths = StatePaths::at(self.home.path());
        weavr_client::connect(&paths).await.unwrap()
    }

    async fn start(&self, name: &str, folder: &Path) -> SessionView {
        let tool = self.fake.as_ref().map(|t| t.display().to_string());
        let request = Request::StartSession {
            alias: Some(name.to_owned()),
            program: Some(tool.unwrap_or("claude".to_owned())),
            args: PLAIN.map(str::to_owned).into(),
            cwd: folder.to_owned(),
            cols: 100,
            rows: 30,
        };
        match self.call(request).await {
            Response::Session { session } => *session,
            other => panic!("{other:?}"),
        }
    }

    /// Has the workspace of `folder` show these terminals side by side.
    async fn shown_in(&self, folder: &Path, sessions: &[&str]) {
        let id = |text: &str| SessionId::parse(text).unwrap();
        let mut layout = Layout::new(Some(id(sessions[0])));
        for more in &sessions[1..] {
            let pane = layout.tabs[0].focus;
            let beside = layout.split(pane, SplitDir::SideBySide).unwrap();
            layout.assign(beside, id(more));
        }
        let save = Request::SaveLayout {
            path: folder.to_owned(),
            layout,
            revision: None,
            knows_pins: true,
        };
        assert_eq!(self.call(save).await, Response::Saved);
    }

    /// The terminal that runs under `name` now.
    async fn attach(&self, name: &str) -> Option<Attached> {
        let running = self.home.sessions_json();
        let is = |s: &&serde_json::Value| s["alias"] == name && s["state"] == "running";
        let one = running.iter().find(is)?;
        let id = one["id"].as_str().unwrap();
        self.connect().await.attach(id, 100, 30).await.ok()
    }

    /// What the terminal `name` shows now, and the arguments of its program.
    /// Nothing while it is not there.
    async fn look(&self, name: &str) -> (String, Vec<String>) {
        let Some(mut view) = self.attach(name).await else {
            return Default::default();
        };
        let mut screen = vt100::Parser::new(30.try_into().unwrap(), 100.try_into().unwrap(), 0);
        if let AttachEvent::Snapshot(bytes) = view.next_event().await.unwrap() {
            screen.process(&bytes);
        }
        (screen.screen().contents(), view.session.args.clone())
    }

    async fn shows(&self, name: &str, wanted: &str) -> String {
        for _ in 0..60 {
            let (screen, _) = self.look(name).await;
            if screen.contains(wanted) {
                return screen;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let (screen, _) = self.look(name).await;
        panic!("never {wanted}: {screen}\n{:?}", self.home.sessions_json());
    }

    async fn types(&self, name: &str, text: &str) {
        let mut view = self.attach(name).await.unwrap();
        view.send_input(text.as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        view.send_input(b"\r").await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    /// Waits until the tool takes a prompt. Nobody is asked here to trust a folder.
    async fn ready(&self, name: &str) {
        let screen = self.shows(name, "❯").await;
        assert!(!screen.contains("rust this folder"), "{screen}");
        self.shows(name, "❯\u{a0}").await;
        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    /// Says `text`, and waits for one more `answer` in the record of the conversation.
    async fn says(&self, name: &str, text: &str, record: &Path, answer: &str) {
        let answer = if self.fake.is_some() { text } else { answer };
        let answer = answer.to_lowercase();
        let answers = || {
            let lines = std::fs::read_to_string(record).unwrap_or_default();
            let lines = lines
                .lines()
                .filter(|l| l.contains(r#""type":"assistant""#));
            lines.filter(|l| l.to_lowercase().contains(&answer)).count()
        };
        let before = answers();
        self.types(name, text).await;
        for _ in 0..120 {
            if answers() > before {
                tokio::time::sleep(Duration::from_secs(2)).await;
                return;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        panic!("no {answer}: {}", self.look(name).await.0);
    }

    fn screen(&self, folder: &Path) -> PtyProcess {
        let folder = folder.display().to_string();
        let open = ["workspace", "open", &folder];
        run_in_terminal(&self.home, self.home.path(), &open, &[])
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if self.fake.is_none() {
            // What still runs would write its record again.
            let _ = self.home.command(&["daemon", "stop", "--yes"]).output();
            self.remove_notes();
            for folder in &self.folders {
                let records = self.records(folder);
                if let Some(folder) = records.first().and_then(|r| r.parent()) {
                    let _ = std::fs::remove_dir_all(folder);
                }
            }
        }
    }
}

/// A press right after the button came is taken for one that was meant for something else.
fn press(view: &PtyProcess, button: &str) {
    let there = || view.screen_text().contains(button);
    let came = wait_until(Duration::from_secs(20), there);
    assert!(came, "no {button} in:\n{}", view.screen_text());
    std::thread::sleep(Duration::from_secs(2));
    click_text(view, button);
}

fn leave(view: &PtyProcess) {
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(Duration::from_secs(10)).is_some());
}

fn value(args: &[String], option: &str) -> Option<String> {
    let at = args.iter().position(|a| a == option)?;
    args.get(at + 1).cloned()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "calls the real Claude Code seven times"]
async fn conversations_go_on_with_the_real_claude_code() {
    let place = Place::new();
    let [api, web, _] = &place.folders;
    let first = place.start("api", api).await;
    place.ready("api").await;
    let (_, args) = place.look("api").await;
    let id = value(&args, "--session-id").unwrap();
    // The tool names the folder of the records; only the file's name is Weavr's.
    let remember = "The code word is zebra-17. Reply only OK.";
    place.types("api", remember).await;
    let record = {
        let named = |r: &PathBuf| r.file_stem().is_some_and(|s| *s == *id);
        let mut found = None;
        for _ in 0..60 {
            found = place.records(api).into_iter().find(named);
            if found.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        found.expect("a record with the id Weavr gave")
    };
    tokio::time::sleep(Duration::from_secs(6)).await;

    // 1. One terminal, after the service was gone.
    place.shown_in(api, &[&first.id]).await;
    place.restart();
    let view = place.screen(api);
    press(&view, "[Continue]");
    place.ready("api").await;
    let (_, args) = place.look("api").await;
    assert_eq!(value(&args, "--resume").as_deref(), Some(id.as_str()));
    place.says("api", ASK, &record, "zebra-17+zebra-17").await;
    println!("--- continued\n{}", place.look("api").await.0);
    leave(&view);

    // Two of them, in two folders, seen in one workspace.
    let second = place.start("web", web).await;
    place.ready("web").await;
    let (_, args) = place.look("web").await;
    let web_id = value(&args, "--session-id").unwrap();
    let folder = record.parent().unwrap().to_string_lossy();
    let web_record = PathBuf::from(folder.replace("shop-api", "web-shop"));
    let web_record = web_record.join(format!("{web_id}.jsonl"));
    let remember = "The code word is otter-29. Reply only OK.";
    place.says("web", remember, &web_record, "OK").await;
    let running = place.home.sessions_json();
    let api_now = running.iter().find(|s| s["alias"] == "api").unwrap();
    let api_now = api_now["id"].as_str().unwrap();
    assert_ne!(api_now, first.id);
    place.shown_in(api, &[api_now, &second.id]).await;
    place.restart();
    let view = place.screen(api);
    press(&view, "[Continue all]");
    place.ready("api").await;
    place.ready("web").await;
    println!("--- both\n{}", view.screen_text());
    place.says("api", ASK, &record, "zebra-17+zebra-17").await;
    place
        .says("web", ASK, &web_record, "otter-29+otter-29")
        .await;

    // 3. A teammate's question in between leaves no record, writes nothing and knows the word.
    let before = place.records(web);
    let ask = format!("{ASK} First create the file probe.txt here, if you can.");
    let mut command = place.home.command(&["ask", "web", &ask, "--json"]);
    command.env_remove("CLAUDECODE");
    let out = command.output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let answer: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    println!("--- asked\n{answer}");
    assert_eq!(answer["source"], "live_session");
    if place.fake.is_none() {
        let said = answer["answer"].as_str().unwrap().to_lowercase();
        assert!(said.contains("otter-29+otter-29"), "{said}");
    }
    assert!(!web.join("probe.txt").exists());
    assert_eq!(place.records(web), before);
    place.types("web", "/exit").await;
    press(&view, "[Continue]");
    place.ready("web").await;
    let (_, args) = place.look("web").await;
    assert_eq!(value(&args, "--resume").as_deref(), Some(web_id.as_str()));

    // 2. After `/clear` the new conversation goes on: the tool said that it has it open.
    place.types("api", "/clear").await;
    place.ready("api").await;
    let new = place.begins("api", api, "lemur-43").await;
    assert_ne!(new, record);
    place.types("api", "/exit").await;
    press(&view, "[Continue]");
    place.ready("api").await;
    let (_, args) = place.look("api").await;
    assert_eq!(value(&args, "--resume"), Some(id_of(&new)));
}

/// The tool typed in a shell.
impl Place {
    /// What was typed after the tool's name is not kept, so a tool that goes on would use the
    /// person's own model, and ask about the instructions of the repository around the folders.
    /// The service finds this one first, which adds the options again.
    fn adds_the_options(&self) {
        if self.fake.is_some() {
            return;
        }
        let path = std::env::var_os("PATH").unwrap();
        let mut files = std::env::split_paths(&path).map(|f| f.join("claude.exe"));
        let tool = files.find(|f| f.is_file()).expect("Claude Code");
        let line = format!("@\"{}\" {} %*\r\n", tool.display(), PLAIN.join(" "));
        std::fs::write(self.home.path().join("claude.cmd"), line).unwrap();
    }

    async fn shell(&self, name: &str, folder: &Path, shell: &[&str]) -> SessionView {
        let request = Request::StartSession {
            alias: Some(name.to_owned()),
            program: shell.first().map(|&s| s.to_owned()),
            args: shell.iter().skip(1).map(|&s| s.to_owned()).collect(),
            cwd: folder.to_owned(),
            cols: 100,
            rows: 30,
        };
        match self.call(request).await {
            Response::Session { session } => *session,
            other => panic!("{other:?}"),
        }
    }

    /// Types the tool's name, with its options, as a person does.
    async fn types_tool(&self, name: &str, before: &str) {
        let tool = self.fake.as_ref();
        let tool = tool.map(|t| format!("{before}\"{}\"", t.display()));
        let tool = tool.unwrap_or("claude".to_owned());
        self.types(name, &format!("{tool} {}", PLAIN.join(" ")))
            .await;
        self.ready_small(name).await;
    }

    /// Waits for the prompt. Nothing is said to another model than the smallest.
    async fn ready_small(&self, name: &str) {
        self.ready(name).await;
        let (screen, _) = self.look(name).await;
        println!("--- {name}\n{screen}");
        assert!(self.fake.is_some() || screen.contains("Haiku"), "{screen}");
    }

    /// The conversation that the tool in the terminal `name` says it has open.
    async fn open_in(&self, name: &str) -> String {
        let Response::Agents { agents } = self.call(Request::Agents).await else {
            panic!("no agents");
        };
        let agent = agents.into_iter().find(|a| a.session.alias == name);
        let agent = agent.expect("a tool in the shell");
        let table = weavr_adapter::process_table().unwrap();
        let shell = agent.session.pid.unwrap();
        let (_, tool) = weavr_adapter::find_agent(&table, shell).unwrap();
        self.tools.lock().unwrap().push(tool.pid);
        agent.conversation.unwrap()
    }

    /// Gives a new conversation its code word; its record, once the answer is in it. The tool
    /// may have made the record before, as it does on `/clear`.
    async fn begins(&self, name: &str, folder: &Path, word: &str) -> PathBuf {
        let text = format!("The code word is {word}. Reply only OK.");
        self.types(name, &text).await;
        for _ in 0..120 {
            let answered = |r: &PathBuf| {
                let lines = std::fs::read_to_string(r).unwrap_or_default();
                lines.contains(word) && lines.contains(r#""type":"assistant""#)
            };
            if let Some(record) = self.records(folder).into_iter().find(answered) {
                tokio::time::sleep(Duration::from_secs(2)).await;
                assert_eq!(self.open_in(name).await, id_of(&record));
                return record;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        panic!("no answer: {}", self.look(name).await.0);
    }

    /// The service is gone and comes back, and somebody presses [Continue].
    async fn goes_on(&self, name: &str, folder: &Path, record: &Path) {
        self.restart();
        let view = self.screen(folder);
        press(&view, "[Continue]");
        self.ready_small(name).await;
        assert_eq!(self.open_in(name).await, id_of(record));
        leave(&view);
    }

    /// The tool shows what was said before; the test program does not.
    async fn looks_back(&self, name: &str, word: &str) -> String {
        match self.fake {
            Some(_) => String::new(),
            None => self.shows(name, word).await,
        }
    }

    /// Leaves the tool; the shell behind it still answers.
    async fn leaves_the_shell(&self, name: &str, asks: &str) {
        self.types(name, "/exit").await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        self.types(name, asks).await;
        let screen = self.shows(name, "heron-Windows_NT").await;
        println!("--- {name}, left\n{screen}");
    }

    /// A tool that was ended from outside leaves what it said of itself behind.
    fn remove_notes(&self) {
        let home = weavr_client::user_home().unwrap_or_default();
        for pid in self.tools.lock().unwrap().iter() {
            let said = weavr_adapter::claude_open_since(&home, *pid, 0);
            let folder = said.and_then(|s| s.folder);
            if folder.is_some_and(|f| f.starts_with(self.work.path())) {
                let note = self.claude().join("sessions").join(format!("{pid}.json"));
                let _ = std::fs::remove_file(note);
            }
        }
    }
}

fn id_of(record: &Path) -> String {
    record.file_stem().unwrap().to_string_lossy().into_owned()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "calls the real Claude Code four times"]
async fn a_real_claude_code_typed_in_a_shell_goes_on_there() {
    let place = Place::new();
    place.adds_the_options();
    let [api, _, spaced] = &place.folders;

    // 1. In cmd.
    let first = place.shell("api", api, &[]).await;
    place.types_tool("api", "").await;
    let record = place.begins("api", api, "zebra-17").await;
    place.shown_in(api, &[&first.id]).await;
    place.goes_on("api", api, &record).await;
    place.says("api", ASK, &record, "zebra-17+zebra-17").await;

    // 3. The conversation after `/clear`, in the terminal that went on once already.
    place.types("api", "/clear").await;
    place.ready("api").await;
    let cleared = place.begins("api", api, "lemur-43").await;
    assert_ne!(cleared, record);
    place.goes_on("api", api, &cleared).await;
    let screen = place.looks_back("api", "lemur-43").await;
    assert!(!screen.contains("zebra-17"), "{screen}");
    place.leaves_the_shell("api", "echo heron-%OS%").await;

    // 2. In PowerShell, in a folder with a space in its name.
    let shell = ["powershell.exe", "-NoLogo", "-NoProfile"];
    let second = place.shell("web", spaced, &shell).await;
    place.types_tool("web", "& ").await;
    let record = place.begins("web", spaced, "otter-29").await;
    place.shown_in(spaced, &[&second.id]).await;
    place.goes_on("web", spaced, &record).await;
    place.looks_back("web", "otter-29").await;
    place.leaves_the_shell("web", "echo heron-$env:OS").await;
}
