//! A local service that a test plays: it answers `weavr` as it is told to and notes what it was
//! asked.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::net::windows::named_pipe::ServerOptions;
use weavr_client::{PROTOCOL, StatePaths, read_control, send_control};

use super::TestHome;

/// Every request so far.
pub type Asked = Arc<Mutex<Vec<Value>>>;

/// What the service of the released build d8def75 said to `request`; `None` for one it could not
/// read.
pub fn answer(request: &Value) -> Option<Value> {
    let session = || {
        json!({
            "id": "ses_0a1b2c3d", "alias": "api", "workspace": "C:\\shop-api",
            "state": "running", "started_at_ms": 0, "exit_code": null,
        })
    };
    Some(match request["type"].as_str()? {
        "Hello" => json!({"type": "Welcome", "daemon_version": "0.1.0+d8def75", "lost": []}),
        "ListSessions" => json!({"type": "Sessions", "sessions": [session()]}),
        "Resolve" | "Rename" => json!({"type": "Session", "session": session()}),
        "Terminate" => json!({"type": "Session", "session": session()}),
        "ListWorkspaces" => json!({"type": "Workspaces", "workspaces": []}),
        "LinkStatus" => json!({"type": "Link", "state": {"state": "local"}}),
        "AgentStages" | "OpenQuestions" | "Inbox" | "Conversations" => {
            json!({"type": "Json", "value": []})
        }
        "PersonCheck" | "MayAsk" | "Revoke" | "Grant" => json!({"type": "Json", "value": null}),
        _ => return None,
    })
}

/// Plays a service in `home` that says `answers`, or nothing it could read.
pub fn play(
    home: &TestHome,
    answers: impl Fn(&Value) -> Vec<Value> + Send + Sync + 'static,
) -> Asked {
    let answers = Arc::new(answers);
    let paths = StatePaths::at(home.path());
    paths.ensure_root().unwrap();
    let lock = std::fs::File::create(&paths.lock).unwrap();
    lock.try_lock().unwrap();
    let lock = Arc::new(Mutex::new(Some(lock)));
    let name = home.path().file_name().unwrap().to_string_lossy();
    let endpoint = format!(r"\\.\pipe\weavr-older-{name}");
    let mut next = ServerOptions::new().create(&endpoint).unwrap();
    let daemon = json!({
        "endpoint": endpoint, "cookie": "synthetic", "pid": std::process::id(),
        "daemon_version": "0.1.0+d8def75", "protocol": PROTOCOL, "instance": "older",
    });
    std::fs::write(&paths.daemon_file, daemon.to_string()).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&asked);
    tokio::spawn(async move {
        while next.connect().await.is_ok() {
            let another = ServerOptions::new().create(&endpoint).unwrap();
            let mut stream = std::mem::replace(&mut next, another);
            let (heard, lock) = (Arc::clone(&heard), Arc::clone(&lock));
            let answers = Arc::clone(&answers);
            tokio::spawn(async move {
                while let Ok(request) = read_control::<_, Value>(&mut stream).await {
                    if request["type"] == "Shutdown" {
                        let _ = send_control(&mut stream, &json!({"type": "Stopped"})).await;
                        // A free lock means that the service is gone.
                        lock.lock().unwrap().take();
                        return;
                    }
                    let mut replies = answers(&request);
                    heard.lock().unwrap().push(request);
                    if replies.is_empty() {
                        replies.push(json!({"type": "Error", "code": "invalid_request"}));
                    }
                    for reply in replies {
                        if send_control(&mut stream, &reply).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    asked
}

pub fn with_account(home: &TestHome) {
    std::fs::write(home.path().join("credential.test"), "synthetic").unwrap();
    let account = json!({
        "server": "http://127.0.0.1:9", "account_id": "acc_1", "login": "elif",
        "device_id": "dev_1", "device_name": "Masaustu", "team": null,
    });
    std::fs::write(home.path().join("account.json"), account.to_string()).unwrap();
}

/// Runs `weavr` while this test plays the service.
pub async fn run(home: &Arc<TestHome>, args: &[&str]) -> std::process::Output {
    let home = Arc::clone(home);
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let run = move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        home.weavr(&args)
    };
    tokio::task::spawn_blocking(run).await.unwrap()
}
